# 증거 파일

날짜별 검증 문서가 가리키는 텍스트 증거 파일이다. 2026-12-10에 원래 Mac의 `leftcar/artifacts/`에서 가져와 개인 정보를 가린 뒤 넣었다.

## 어떤 파일이 있나

| 디렉터리 | 파일 수 | 내용 | 가리키는 문서 |
| --- | --- | --- | --- |
| [final-acceptance-2026-09-16/](final-acceptance-2026-09-16/) | 56 | 최종 검수 로그와 JSON | [2026-09-16-final-test-followup.md](../2026-09-16-final-test-followup.md) |
| [latency-frame-budget-2026-09-16/](latency-frame-budget-2026-09-16/) | 28 | 비교 JSON, 설치 영수증, 빌드·정책 테스트 로그 | [2026-09-16-udp-frame-budget-improvement.md](../2026-09-16-udp-frame-budget-improvement.md) |
| [lifecycle-repair-2026-09-16/](lifecycle-repair-2026-09-16/) | 131 | 창 수명 주기 로그, 활동 덤프, 측정 JSONL | [2026-09-16-window-recovery-followup.md](../2026-09-16-window-recovery-followup.md) |
| [performance-acceptance-2026-09-16/](performance-acceptance-2026-09-16/) | 237 | S1~S6 시나리오 측정 JSONL, 요약, 빌드 로그 | [2026-09-16-latency-improvement-research.md](../2026-09-16-latency-improvement-research.md) |

## 가져오지 않은 것

- APK, ZIP, dmg, 실행 파일, 라이브러리는 바이너리라 넣지 않았다. 파일 해시는 영수증 JSON에 남아 있다.
- PNG 스크린샷은 화면 속 개인 정보를 가릴 수 없어 넣지 않았다.
- 빈 로그 파일과 UTF-8로 읽을 수 없는 로그 1개(`connection-service-build.log`)는 넣지 않았다.
- `completion-followup-artifacts-20260913`과 `completion-followup-artifacts-20260914`는 2026-12-10에 원래 Mac에 없었다. 두 문서([09-13](../2026-09-13-completion-followup-validation.md), [09-14](../2026-09-14-completion-followup-validation.md))의 링크는 열리지 않는다.
- `leftcar/artifacts/`의 다른 하위 디렉터리는 문서가 가리키지 않아 가져오지 않았다.

## 가린 것

같은 주소는 파일 사이에서 같은 번호를 쓴다. 그래서 어느 호스트끼리 연결됐는지는 읽을 수 있고 주소 자체는 보이지 않는다.

| 항목 | 바꾼 방법 | 건수 |
| --- | --- | --- |
| LAN 주소 5개 | `[lan-ip-1]`부터 `[lan-ip-5]` | 3,099 |
| Tailscale 주소 3개 | `[tailscale-ip-1]`부터 `[tailscale-ip-3]` | 2,996 |
| `/32`가 붙은 Tailscale 주소 | `[tailscale-ip-N]/32` | 14 |
| Mac 사용자 경로 `/Users/<계정>` | `~` | 212 |
| macOS 임시 디렉터리 | `$TMPDIR` | 9 |
| Host의 mDNS 이름과 Tailscale 피어 이름 | `[host].local`, `[peer]` | 21 |
| 뷰어 기기 식별자 | `[device-id]` | 24 |
| 디스플레이 UUID | `[display-id]` | 1 |
| 코드 서명 인증서 지문 | `[signing-identity]` | 12 |
| 테스트용 토큰 값 | `[redacted]` | 1 |

루프백 주소(`127.0.0.1`, `0.0.0.0`)와 대역 상수(`100.64.0.0/10`)는 그대로 두었다. 파일 해시, 커밋 해시, 패키지 이름, 기기 모델명(`TB710FU`), 활동 덤프에 나오는 설치된 앱의 구성 요소 이름은 증거라 그대로 두었다.

증거 파일 안의 링크는 당시 작업 트리의 경로다. GitHub에서는 열리지 않는다. `performance-acceptance-2026-09-16/commit-plan.md`는 당시 작업의 커밋 계획이다.

가린 뒤 저장소에 들어간 파일을 다시 훑어 주소, 사용자 경로, 식별자, 호스트 이름, 이메일, 전화번호, 비밀 값이 0건인지 확인했다.
