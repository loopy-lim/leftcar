# @leftcar/relay-cloudflare

Leftcar 제어 평면 릴레이다. Cloudflare Workers(Hono)와 룸 Durable Object, D1로 구성한다.

뷰어가 NAT 바깥에서도 Host에 닿게 해주는 통로일 뿐이다. 끝과 끝이 나눠 갖는 암호화(핸드셰이크와 봉인 라인)는 그대로 유지되고 릴레이는 암호문만 옮긴다. 영상(미디어 평면, FEC 포함)은 릴레이 범위 밖이고 직접 연결을 그대로 쓴다.

## 회선

```
[호스트 leftcar-hostd --relay wss://…]                [뷰어 apps/viewer-expo]
        │  WSS GET /v1/host?key=<공개키 hex>                  │ WSS GET /v1/relay/<hostId>
        ▼                                                      ▼
              룸 DO  idFromName(공개키)  ←— D1: hosts(id, pubkey, name)
```

- 텍스트 프레임은 릴레이 제어 JSON이다. 종류는 `challenge`, `hello`, `ready`, `join`, `leave`, `ping`이다.
- 바이너리 프레임은 Host 쪽에서 `1바이트 슬롯 + 페이로드`이고 Viewer 쪽에서는 페이로드만이다.
- Host 인증: 처음 접속할 때 공개키로 Host ID를 D1에 등록하고, 연결마다 Ed25519 서명 챌린지·응답으로 확인한다. 릴레이는 개인키를 모른다.
- Viewer 인증은 없다. 6자리 페어링 코드와 Host 승인이 문을 지킨다. 위협 모델은 LAN IP를 아는 것과 같다.

## 로컬 개발

```sh
bun install
bun run --cwd apps/relay-cloudflare dev   # 마이그레이션 적용 뒤 wrangler dev (:8787)
```

로컬 D1 상태는 `.wrangler/`에 쌓인다.

## 배포(relay.leftcar.ll3.kr)

```sh
npx wrangler login                                    # 최초 1회
npx wrangler d1 create leftcar-relay                  # database_id를 wrangler.jsonc에 적는다
bun run --cwd apps/relay-cloudflare deploy            # D1 마이그레이션 + Worker 배포 + 커스텀 도메인
```

`routes.pattern`이 `relay.leftcar.ll3.kr`이다. 계정에 `ll3.kr` 존(zoned)이 있어야 한다. 없으면 그 줄을 지우고 Worker URL로 접근한다.

### 임시 프리뷰 배포(로그인 없이)

`--temporary`는 브라우저 로그인 없이 사라지는 프리뷰 계정을 만든다. 약 1시간 뒤 폐기되고 대시보드의 클레임 URL로 영구화할 수 있다.

```sh
npx wrangler d1 create leftcar-relay-preview --temporary   # database_id를 wrangler.preview.jsonc에 적는다
npx wrangler d1 execute leftcar-relay-preview --temporary --remote --file migrations/0001_hosts.sql -y
npx wrangler deploy --temporary -c wrangler.preview.jsonc
```

`d1 migrations apply <이름> --temporary`는 로컬 상태에 적용된다. 원격 프리뷰 DB에는 `--remote`를 붙여야 한다(2026-11-25 실측, no such table).

## Host에서 쓰기

`leftcar-hostd --relay wss://relay.leftcar.ll3.kr`로 띄운다. 환경변수 `LEFTCAR_RELAY_URL`로도 지정할 수 있다. 기동 로그의 `relay: online as <hostId>`에 나오는 8자리 ID를 뷰어에 입력한다.

## 제약

- Workers WebSocket은 받는 메시지마다 약 1MiB 상한이다. 카탈로그·페어링·커서 같은 제어 명령은 그보다 훨씬 작다. 큰 파일 전송 청크는 스텁을 내보내기 전에 청킹이 필요하다.
- 릴레이는 계정 가입·로그인과 연결 코드를 제공하지 않는다. 새 데이터베이스에는 계정 테이블을 만들지 않고 기존 운영 데이터베이스의 테이블도 지우지 않는다.
- 릴레이 주소는 연결 경로일 뿐이다. 화면을 보여 주거나 원격 입력을 허용하지는 않는다. 페어링된 기기의 화면·입력 권한은 Host에서 따로 승인하고 회수한다.
- 계정 간 컴퓨터 목록 동기화가 필요해지면 패스키나 검증된 인증 제공자를 먼저 구성한다. 계정 인증과 Host 권한은 그 경우에도 별개로 둔다.

## 실증 기록(2026-11-26)

- **인터넷 경유 종단간 연결**: 임시 프리뷰 배포(`leftcar-relay-preview`)에서 hostd(wss 인증, hostId `EDXYT0T2`)가 Cloudflare 엣지를 거쳐 node 뷰어에 연결됐다. 핸드셰이크, 페어링 승인, `getCatalog`, 화면 grant를 거쳐 HDMI-A-3(1920×1080) 수신까지 완료했다. 이 과정에서 hostd의 rustls 프로바이더 충돌(ring 명시 설치)과 원격 D1 마이그레이션 누락을 발견해 고쳤다.
- **앱과 wss 조합은 미검증**: 개발 에뮬레이터(API 35)의 TLS 스택이 고장 나 있었다(브라우저도 모든 https에 실패, ping과 DNS는 정상). 앱의 wss 검증은 실기기(태블릿)에서 해야 한다. 앱의 프로토콜 경로는 LAN의 `ws://`로 같게 실증됐다.
