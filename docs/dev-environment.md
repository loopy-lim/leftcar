# 개발 환경 노트 (실측·테스트용)

상태: 상시 갱신 문서. 기기/세션 제약처럼 "문서로 남겨야 다음 사람(또는 에이전트)이
재시도하지 않는 것"을 기록한다. 2026-09-03 작성.

## 머신

- MacBook Pro, Apple M1 Max (32코어 GPU), macOS 26.6.2 (25G83), Xcode 26.2 (Swift 6.2.3, SDK macOS 26.2)
- 테스트 폰: Lenovo TB710FU, Android 16, 시리얼 `HA2D6EMP` (docs/EVIDENCE.md 실기 표본과 동일)

## 창 관리: Aerospace

- 이 머신은 **Aerospace**(타일링 창 관리자)를 쓰며, `option+1..9`로 화면(워크스페이스) 전환을 한다.
- 테스트 시 유의점:
  - 가상 디스플레이 프로브(`tools/cgvd-spark`)가 디스플레이를 잠깐 만들면 Aerospace가
    새 출력을 하나의 화면으로 인식한다. 프로브는 종료 전 스스로 정리하므로 수동 복구는 불필요.
  - UI 자동화(Accessibility/System Events)나 창 위치 가정이 필요한 검증은 Aerospace 단축키·
    워크스페이스 상태와 간섭할 수 있다 — 창 좌표 어설션은 전환 후 기준으로 잡을 것.

## 세션 제약: 자동화 셸은 WindowServer(GUI) 세션 밖이다

- Claude Code 자동화 셸(SSH 계열 세션, `com.apple.access_ssh` 소속)에서는:
  - `CGGetActiveDisplayList` → 0, `CGSessionCopyCurrentDictionary` → nil
  - `open`, Apple Events(System Events), `NSWorkspace.openApplication` → 전부
    `-10827 kLSNoExecutableErr`/`-1728`로 실패 (EVIDENCE.md 검증 6의 -10827 기록과 동일 근원)
- 따라서 **디스플레이 생성·모드 변경·스크린샷·창 조작이 필요한 실측은 사람이
  GUI 터미널(Ghostty 등)에서 직접 실행**해야 한다. 세션 번호(ps SESS)가 0으로 같아도
  SSH 유래 프로세스는 WindowServer 세션에 못 붙는다(launchd gui 도메인 spawn 필요).
- 세션과 무관한 확인은 가능하다: objc 런타임 클래스 존재 확인(`cgvd-exist`),
  컴파일, 단위 테스트, 파일/프로세스 관찰 등.

### 추가 전제(2026-09-03 실측): 활성 화면이 물리적으로 켜져 있어야 한다

- 이 노트북은 **덮개를 닫고 화면 공유(Screen Sharing)로 원격 사용**하는 경우가 있다.
  클램쉘 닫힘(`AppleClamshellState=Yes`)+콘솔 로그인 화면 상태에서는 **GUI 터미널에서
  실행해도** `CGGetActiveDisplayList`가 0을 반환한다 — WindowServer가 활성
  디스플레이를 아예 갖지 않기 때문이다. Aerospace option+1..9 전환은 화면 공유
  세션 안의 워크스페이스 전환일 뿐 활성 출력을 만들지 못한다.
- 디스플레이 관련 실측 전 확인 명령:
  `ioreg -r -k AppleClamshellState | grep ClamshellState` (Yes면 덮개 닫힘),
  `pmset -g systemstate`. **덮개를 열거나 외장 모니터를 켠 뒤 실행할 것.**

## 실측 절차 인덱스

| 대상 | 절차 | 실행 주체 |
|---|---|---|
| USB AOAP 물리 게이트 (T11) | `docs/usb-physical-validation.md` (검증 1~6) | **사람 + 폰 `HA2D6EMP`** |
| 60분 soak·고모션·glass-to-glass | `docs/EVIDENCE.md` E4–E7 표 | 사람 + 기기 |

## Android 디바이스 확인 (자동화 셸에서 가능)

```zsh
adb devices            # 기기 인식 확인
adb shell getprop ro.build.version.release
adb logcat -d -s Leftcar   # 스트리밍 세션 로그 덤프
```

## 리눅스 Host 개발 머신 (2026-11-01)

- Arch Linux, Hyprland 0.56.2 (Wayland), Ryzen 9 9950X, 출력 HDMI-A-3 1920x1080@60 단일.
- 자동화 셸은 Hyprland GUI 세션 밖이다(`XDG_SESSION_TYPE=tty`). GUI가 필요한 실행은
  `WAYLAND_DISPLAY=wayland-1 XDG_RUNTIME_DIR=/run/user/1000`(및 필요 시
  `HYPRLAND_INSTANCE_SIGNATURE=$(ls /run/user/1000/hypr | head -1)`)을 env로 주입해
  세션 소켓에 붙는다. grim 캡처·wlr-screencopy·가상 입력 프로토콜은 이 경로로 동작한다.
- 빌드 요구 패키지: webkit2gtk-4.1, gtk3, libsoup3, pkg-config(빌드),
  libayatana-appindicator(트레이, 런타임 dlopen — 없으면 트레이만 실패),
  openh264(런타임 dlopen, Linux Host 소프트웨어 폴백 인코더),
  nvidia-utils(런타임 dlopen `libnvidia-encode.so.1`+`libcuda.so.1`, Linux Host
  NVENC 하드웨어 인코더 — NVIDIA 독점 드라이버 머신에서 자동 선택, 없으면
  openh264로 폴백), zenity·xdg-desktop-portal(파일 대화상자).
  adb는 미설치 — Android 실기기 검증은 미실행.
- Linux Host 인코더 선택은 세션 시작 시 자동이다: NVENC(H.264 baseline, CBR,
  P4+ULTRA_LOW_LATENCY 튜닝, 무한 GOP·뷰어-IDR 구동, 클래식 시스템 메모리 입력
  버퍼 경로) → 실패 시 OpenH264 소프트웨어. `LEFTCAR_LINUX_ENCODER` 환경변수로
  강제할 수 있다(`auto`(기본) | `hardware` | `software`; 알 수 없는 값은
  세션 시작 오류). 선택 결과는 stats(`encoder_id`/`encoder_hardware_accelerated`)
  와 `linux_encoder_selected` 로그로 관찰된다.
- NVENC 입력 경로는 클래식 `nvEncCreateInputBuffer`+`nvEncLockInputBuffer`를
  쓴다. 드라이버 615.78.08에서 CUDADEVICEPTR register/map 경로는 sync 모드
  encode가 NV_ENC_ERR_EVENT_NOT_REGISTERD로 실패하는 것을 실측했고(FFmpeg
  h264_nvenc가 쓰는 클래식 경로는 동일 드라이버에서 정상), sync 모드의
  `NV_ENC_LOCK_BITSTREAM.hwEncodeStatus`는 성공 인코딩에서도 비-NVENCSTATUS
  내부값(2)을 담으므로 신뢰하지 않는다. NVENC H.264 최소 해상도는 이 드라이버
  기준 145x49(caps WIDTH_MIN/HEIGHT_MIN 실측)다.
- 루트는 `cargo test --workspace --locked`, Tauri Host는 별도 매니페스트로 `cargo test --manifest-path apps/host-desktop/src-tauri/Cargo.toml --locked`를 실행한다. 같은 `CARGO_TARGET_DIR`를 공유하면 두 워크스페이스의 `android-viewer` 빌드가 충돌해 `VideoCodec` 타입 불일치가 날 수 있다. 반복 검증에는 서로 다른 target 디렉터리를 권장한다.
- Wayland(tao 0.35) 제약: 숨은 창에 `set_ignore_cursor_events(true)`를 보내면
  tao event_loop의 `window().unwrap()`이 패닉한다. 인디케이터 배지는 리눅스에서 이
  요청을 건너뛴다(lib.rs create_indicator_window 주석). 배지는 클릭을 받는 대신
  항상 위 특성은 컴포지터가 무시할 수 있다.
- Hyprland 0.56의 `hyprctl dispatch`는 Lua 파서를 거치므로 구형 공백 인자 문법이
  실패한다. 스크립트는 IPC 소켓에 Lua 인자 형식(`dispatch name("arg")`)으로 보낸다.

### 내장 뷰어의 창과 모니터

Linux 스트림 창은 같은 Tauri 창 안에서 GTK GLArea가 영상을 그리고 WebKit은 그림 밖의 컨트롤 바만 그린다. 배포 기본값 `WEBKIT_DISABLE_DMABUF_RENDERER=1`에서는 투명 웹뷰 오버레이가 깨져 위·아래 분할 배치를 쓴다. 스트림은 창의 디바이스 픽셀 크기와 원본 해상도 중 작은 범위에 맞춰 비율을 유지한다. 프레임률은 모니터 주사율과 `min(maxFps, 90)`을 넘지 않는다(기본 `maxFps=60`).

Wayland에서는 창 크기와 바 설정은 복원해도 절대 위치는 복원하지 않는다. 항상 위 요청은 컴포지터에서 효과가 없을 수 있다. 이 브랜치의 Host는 XRGB8888만 제공하는 sway 출력에서 영상을 캡처하지 못한다. macOS·Windows는 허브만 구현됐고 스트림 창에는 플랫폼별 네이티브 영상 뷰가 필요하다.

## 호스트 CLI: leftcar-cli (2026-11-12)

- 실행 중 호스트(Tauri GUI `leftcar-host-desktop` 또는 사이드카 `leftcar-hostd`)는
  루프백 패널 프로토콜로 제어한다. 표준 발견 경로는
  `${XDG_RUNTIME_DIR}/leftcar/panel-token`(0600)·`panel-port` — 두 호스트 변형이
  같은 위치에 기록하므로 CLI는 어느 쪽이 떠 있든 붙는다. GUI 호스트는 기동 시
  자동 게시하고(`panel on 127.0.0.1:<port>` 로그), hostd는 인자 생략 시 같은
  표준 위치를 쓴다(`--panel-token-file`로 재정의 가능).
- **GUI 없이 헤드리스 기동**: `leftcar-hostd` 한 줄(인자 불필요)이 mDNS·제어
  평면 7777·패널을 모두 띄운다(2026-11-12 리눅스 실측). CLI가 호스트를
  시작하는 건 아니고 실행 중 호스트를 제어하는 역할 분담이다. 같은 프로필에선
  GUI 호스트와 동시 실행이 불가하다(7777 단일 인스턴스).
- 플랫폼별 표준 경로: 리눅스 `${XDG_RUNTIME_DIR}/leftcar`, macOS
  `${TMPDIR}/leftcar`(유저별 /var/folders), Windows
  `%LOCALAPPDATA%\leftcar`. 세 경로 모두 유저 전용 권한 범위다.
  코드는 크레이트 전체가 플랫폼 독립(std만 사용)이며, 리눅스 네이티브
  테스트·윈도우 `cargo check --target x86_64-pc-windows-msvc --bins`·
  macOS CI(macos-latest에서 호스트 크레이트 clippy/테스트)로 검증된다.
- 빌드: `cargo build --manifest-path apps/host-desktop/src-tauri/Cargo.toml --bin leftcar-cli`.
- 주요 명령: `status`(플랫폼·LAN IP·제어 포트·세션·WAN 요약), `pair begin`
  (6자리 코드 + 터미널 QR 출력 — 어두운 터미널 극성, 밝은 터미널에서는
  `--json`의 `qr_payload`를 다른 QR 도구로), `pair show`(마지막 세션의 QR
  다시 표시 — 기존 offer·대기 요청을 유지한 채 재출력. 서버가 QR 페이로드를
  보관하지 않으므로 CLI가 토큰 파일 옆 `cli-last-pairing.json`(0600)에
  캐시하고, 패널 확장 명령 `get_active_pairing`으로 활성 offer와 대조해
  죽은 QR은 거부한다), `pair pending`/`approve`/`reject`/
  `cancel`, `devices`/`devices revoke <id>`/`revoke-all`, `wan`/`wan on`/`wan off`,
  `sources`, `session stop <id>`. `--json`은 원시 패널 응답을 그대로 출력한다.
- 종료 코드: 0 성공, 1 호스트·프로토콜 오류, 2 사용법 오류.
