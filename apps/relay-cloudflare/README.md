# @leftcar/relay-cloudflare

Leftcar 제어 평면 릴레이 — Cloudflare Workers(Hono) + 룸 Durable Object + D1.
뷰어가 NAT 밖에서도 호스트에 닿게 하는 "멍청한 파이프"다. E2E 암호화
(핸드셰이크·봉인 라인)는 양 끝에서 그대로 유지되므로 릴레이는 암호문만
운반한다. 미디어 평면(UHD FEC)은 릴레이 범위 밖 — 직접 연결을 그대로 쓴다.

## 회선 규약

```
[호스트 leftcar-hostd --relay wss://…]                [뷰어 apps/viewer-nsh]
        │  WSS GET /v1/host?key=<공개키 hex>                  │ WSS GET /v1/relay/<hostId>
        ▼                                                      ▼
              룸 DO  idFromName(공개키)  ←— D1: hosts(id, pubkey, name)
```

- 텍스트 프레임 = 릴레이 제어 JSON(`challenge`/`hello`/`ready`/`join`/`leave`/`ping`)
- 바이너리 프레임 = 호스트 쪽 `1바이트 슬롯 + 페이로드`, 뷰어 쪽 순수 페이로드
- 호스트 인증: 최초 접속에서 공개키로 호스트 ID를 D1에 등록하고, 매 연결마다
  챌린지-응답(Ed25519 서명)으로 확인한다. 릴레이는 개인키를 모른다.
- 뷰어 인증: 없음(6자리 페어링 코드와 호스트 승인이 문을 지킨다 — LAN IP를
  아는 것과 같은 위협 모델).

## 로컬 개발

```sh
bun install
bun run --cwd apps/relay-cloudflare dev   # 마이그레이션 적용 + wrangler dev (:8787)
```

로컬 D1 상태는 `.wrangler/`에 쌓인다.

## 배포 (leftcar.ll3.kr)

```sh
npx wrangler login                                    # 1회
npx wrangler d1 create leftcar-relay                  # database_id 출력 → wrangler.jsonc에 반영
bun run --cwd apps/relay-cloudflare deploy            # D1 마이그레이션 + Worker 배포 + 커스텀 도메인
```

`routes.pattern`이 `leftcar.ll3.kr`로 되어 있다 — 계정에 `ll3.kr` 존(zoned)이
있어야 하고, 없으면 그 줄을 지우고 워커 URL로 접근한다.

### 임시 프리뷰 배포 (로그인 없이)

`--temporary`는 브라우저 로그인 없이 사라지는 프리뷰 계정을 만든다
(약 1시간 후 폐기 — 대시보드 클레임 URL로 영구화 가능):

```sh
npx wrangler d1 create leftcar-relay-preview --temporary   # database_id → wrangler.preview.jsonc
npx wrangler d1 execute leftcar-relay-preview --temporary --remote --file migrations/0001_hosts.sql -y
npx wrangler deploy --temporary -c wrangler.preview.jsonc
```

주의: `d1 migrations apply <이름> --temporary`는 로컬 상태에 적용된다 — 원격
프리뷰 DB에는 `--remote`를 꼭 붙인다(2026-11-25 실측, no such table).

호스트: `leftcar-hostd --relay wss://leftcar.ll3.kr` (환경변수
`LEFTCAR_RELAY_URL`로도 지정 가능). 기동 로그의 `relay: online as <hostId>`가
뷰어에 입력할 8자리 ID다.

뷰어 빌드: `SOCKET_HOSTS="wss://leftcar.ll3.kr/v1/relay/<hostId>" bun run
package:viewer-nsh`.

## 제약·향후

- Workers WebSocket은 수신 메시지당 약 1MiB 상한 — 카탈로그·페어링·커서 같은
  제어 명령은 훨씬 작아 문제없고, 대용량 파일 전송 청크는 스텁 전 청킹이
  필요하다(nsh 뷰어는 카탈로그 전용이라 현재 영향 없음).
- 릴레이는 계정 로그인·가입이나 계정 연결 코드를 제공하지 않는다. 새 데이터베이스에는 계정 테이블을 만들지 않으며, 기존 운영 데이터베이스의 테이블도 삭제하지 않는다.
- 릴레이 주소로 연결해도 화면과 원격 입력 권한은 생기지 않는다. 호스트에서 기기를 페어링하고 권한을 각각 승인해야 한다.
- 등록 스팸 대응 rate limit·audit 로그는 미적용(docs/07 §DDoS 참고).

## 실증 기록 (2026-11-26)

- **인터넷 경유 E2E**: 임시 프리뷰 배포(leftcar-relay-preview)에서
  hostd(wss 인증·hostId EDXYT0T2) → Cloudflare 엣지 → node 뷰어로 핸드셰이크·
  페어링 승인·getCatalog·화면 grant 후 HDMI-A-3(1920×1080) 수신 완주.
  hostd의 rustls 프로바이더 충돌(ring 명시 설치)과 원격 D1 마이그레이션 누락
  두 가지가 이 과정에서 발견·수정되었다.
- **앱+wss 조합 미검증**: 개발 에뮬레이터(API 35)의 TLS 스택 자체가 고장
  (브라우저조차 모든 https 실패, ping/DNS 정상)이라 앱의 wss 검증은 실기기
  (태블릿)에서 해야 한다. 앱의 프로토콜 경로는 LAN ws://로 동일하게 실증됨.
