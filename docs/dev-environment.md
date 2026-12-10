# 개발 환경 노트

머신과 세션의 제약처럼 "문서로 남겨야 다음 사람이 같은 시도를 반복하지 않는 것"을 모은 문서다. 상시 갱신한다. 2026-09-03에 작성했다.

각 머신에서 할 수 있는 확인과 사람이 직접 해야 하는 확인을 구분한다. 단위 테스트나 컴파일 결과를 실기기 영상 연결의 증거로 쓰지 않는다.

## MacBook Pro(macOS)

- MacBook Pro, Apple M1 Max(32코어 GPU), macOS 26.6.2(25G83), Xcode 26.2(Swift 6.2.3, SDK macOS 26.2)
- 테스트 폰: Lenovo TB710FU, Android 16, 시리얼 `HA2D6EMP`. [구현 증거](EVIDENCE.md)의 실기기 표본과 같다.

### 창 관리: Aerospace

이 머신은 타일링 창 관리자 **Aerospace**를 쓴다. `option+1..9`로 화면(워크스페이스)을 바꾼다.

- 가상 디스플레이 프로브가 디스플레이를 잠깐 만들면 Aerospace가 새 출력을 한 화면으로 인식한다. 프로브가 종료 전에 정리하므로 수동 복구는 필요 없다.
- UI 자동화(Accessibility·System Events)나 창 위치를 가정한 검증은 Aerospace 단축키·워크스페이스 상태와 간섭할 수 있다. 창 좌표 단언은 전환 뒤를 기준으로 잡는다.

### 자동화 셸은 GUI 세션 밖이다

Claude Code 같은 자동화 셸(SSH 계열 세션, `com.apple.access_ssh` 소속)에서는 아래가 모두 실패한다.

- `CGGetActiveDisplayList`가 0을 돌려주고 `CGSessionCopyCurrentDictionary`는 nil이다.
- `open`, Apple Events(System Events), `NSWorkspace.openApplication`이 `-10827 kLSNoExecutableErr`나 `-1728`로 실패한다.

따라서 디스플레이 생성·모드 변경·스크린샷·창 조작이 필요한 실측은 사람이 GUI 터미널(Ghostty 등)에서 직접 실행한다. 세션 번호(`ps`의 SESS)가 0으로 같아도 SSH 유래 프로세스는 WindowServer 세션에 붙지 못한다.

세션과 무관한 확인은 자동화 셸에서도 된다. Objective-C 런타임 클래스 존재 확인(`cgvd-exist`), 컴파일, 단위 테스트, 파일·프로세스 관찰이다.

### 덮개를 닫으면 활성 화면이 없다(2026-09-03 실측)

이 노트북을 덮개를 닫고 화면 공유(Screen Sharing)로 원격 쓰는 경우가 있다. 클램셸이 닫히고(`AppleClamshellState=Yes`) 콘솔 로그인 화면이면 GUI 터미널에서 실행해도 `CGGetActiveDisplayList`가 0을 돌려준다. WindowServer가 활성 디스플레이를 갖지 않기 때문이다. Aerospace의 `option+1..9`는 화면 공유 세션 안의 워크스페이스 전환일 뿐 활성 출력을 만들지 못한다.

디스플레이 실측 전에 아래로 확인한다. 값이 `Yes`면 덮개를 열거나 외장 모니터를 켠 뒤 실행한다.

```sh
ioreg -r -k AppleClamshellState | grep ClamshellState
pmset -g systemstate
```

### 실측 절차 인덱스

| 대상 | 절차 | 실행 주체 |
| --- | --- | --- |
| USB AOAP 물리 게이트(T11) | [USB 물리 검증](usb-physical-validation.md)의 검증 1~6 | 사람과 폰 `HA2D6EMP` |
| 60분 soak·고모션·glass-to-glass | [구현 증거](EVIDENCE.md)의 E4–E7 표 | 사람과 기기 |

### Android 기기 확인

자동화 셸에서도 된다.

```zsh
adb devices                            # 기기 인식 확인
adb shell getprop ro.build.version.release # Android 버전 확인
adb logcat -d -s Leftcar               # 스트리밍 세션 로그 덤프
```

## Linux Host 개발 머신(2026-11-01)

- Arch Linux, Hyprland 0.56.2(Wayland), Ryzen 9 9950X. 출력은 HDMI-A-3 1920×1080@60 하나다.
- 자동화 셸은 Hyprland GUI 세션 밖이다(`XDG_SESSION_TYPE=tty`). GUI가 필요한 실행은 `WAYLAND_DISPLAY=wayland-1 XDG_RUNTIME_DIR=/run/user/1000`을 주입해 세션 소켓에 붙인다. 필요하면 `HYPRLAND_INSTANCE_SIGNATURE=$(ls /run/user/1000/hypr | head -1)`도 준다. grim 캡처, wlr-screencopy, 가상 입력 프로토콜이 이 경로로 동작한다.

### 빌드와 실행에 필요한 패키지

| 패키지 | 필요한 때 |
| --- | --- |
| webkit2gtk-4.1, gtk3, libsoup3, pkg-config | 빌드 |
| libayatana-appindicator | 트레이(런타임 dlopen). 없으면 트레이만 실패한다 |
| openh264 | 소프트웨어 폴백 인코더(런타임 dlopen) |
| nvidia-utils | NVENC 하드웨어 인코더(`libnvidia-encode.so.1`, `libcuda.so.1`). NVIDIA 독점 드라이버 머신에서 자동으로 선택되고 없으면 openh264로 폴백한다 |
| zenity, xdg-desktop-portal | 파일 대화 상자 |

이 머신에는 adb가 없어 Android 실기기 검증은 하지 않았다.

### 패키징

`bun run build host-linux-internal`이 `tauri.linux.conf.json`으로 deb과 AppImage를 만들고 `host-linux-internal-manifest.json`을 남긴다.

- `doctor`의 `host-linux` 범위는 pkg-config 모듈(webkit2gtk-4.1, gtk+-3.0, ayatana-appindicator3-0.1, librsvg-2.0)을 검사한다.
- 번들러가 쓰는 linuxdeploy는 type-2 AppImage라 `libfuse2`가 없으면 실행되지 않는다. 빌드 스크립트가 `APPIMAGE_EXTRACT_AND_RUN=1`을 넣는다. FUSE 없는 머신에서 만들어진 AppImage를 실행하려면 `"./Leftcar Host_<버전>_amd64.AppImage" --appimage-extract && ./squashfs-root/AppRun`을 쓴다. 릴리스에 올라가는 이름은 `Leftcar-Host-<버전>_amd64.AppImage`다.
- deb은 `openh264`를 의존성에 적지 않는다. 배포판마다 패키지명이 다르고 NVENC가 먼저 선택되기 때문이다. 소프트웨어 폴백이 필요한 머신은 시스템 패키지로 설치한다.

### 인코더와 코덱 선택

세션 시작 때 자동으로 고른다.

| 변수 | 값 | 뜻 |
| --- | --- | --- |
| `LEFTCAR_LINUX_ENCODER` | `auto`(기본) | NVENC가 있으면 하드웨어, 없으면 소프트웨어 |
| | `hardware` / `software` | 고정. `software`는 항상 OpenH264 H.264다 |
| `LEFTCAR_LINUX_CODEC` | `auto`(기본) | NVENC에서 HEVC를 먼저, 거절되면 H.264. 소프트웨어는 H.264 |
| | `h264` / `hevc` | 고정 |
| `LEFTCAR_LINUX_INTRA_REFRESH` | `0`(기본) / `1` | 순환 intra-refresh와 `LSI1` 통지. 그에 맞는 뷰어 APK가 같이 필요하다 |

모르는 값은 세션 시작 오류다. 선택 결과는 stats의 `encoder_id`(`nvenc-hevc`, `nvenc`, `openh264`), `encoder_profile`, `current_bitrate`와 `linux_encoder_selected`, `linux_media_adaptive` 로그로 확인한다. HEVC 실기기 재생은 아직 받지 않았다.

### NVENC 입력 경로

클래식 `nvEncCreateInputBuffer`와 `nvEncLockInputBuffer`를 쓴다.

- 드라이버 615.78.08에서 CUDADEVICEPTR register/map 경로는 sync 모드 인코딩이 `NV_ENC_ERR_EVENT_NOT_REGISTERED`로 실패했다. FFmpeg의 h264_nvenc가 쓰는 클래식 경로는 같은 드라이버에서 정상이다.
- sync 모드의 `NV_ENC_LOCK_BITSTREAM.hwEncodeStatus`는 성공한 인코딩에서도 NVENCSTATUS가 아닌 내부값(2)을 담으므로 믿지 않는다.
- 이 드라이버에서 NVENC H.264 최소 해상도는 145×49다(caps의 WIDTH_MIN·HEIGHT_MIN 실측).

### Wayland(tao 0.35) 제약

숨은 창에 `set_ignore_cursor_events(true)`를 보내면 tao event_loop의 `window().unwrap()`이 패닉한다. 인디케이터 배지는 Linux에서 이 요청을 건너뛴다(`lib.rs`의 `create_indicator_window` 주석). 배지는 클릭을 받는 대신 "항상 위" 특성을 쓰는데 컴포지터가 무시할 수 있다.

### Hyprland 0.56의 dispatch

`hyprctl dispatch`는 Lua 파서를 거치므로 옛 공백 인자 문법이 실패한다. 스크립트는 IPC 소켓에 Lua 인자 형식(`dispatch name("arg")`)으로 보낸다.

### GPU 프로브 규칙

NVENC·NVDEC 테스트와 Hyprland·weston 프로브는 라이브 데스크톱과 NVIDIA 커널 드라이버를 공유한다. 한 번에 하나씩 머신 전체 lock을 잡고 돌리고, Docker나 cargo 빌드가 도는 중에는 시작하지 않는다. 중첩 컴포지터는 `/dev/dri/renderD…` 노드 하나만 붙인 bwrap 샌드박스로 띄운다. 라이브 세션의 `WAYLAND_DISPLAY`에서 직접 띄우지 않는다. 2026-12-06에 프로브 두 개와 Docker 빌드가 동시에 돌아 머신 전체가 멈춘 일이 있다.

### 내장 뷰어의 창과 모니터

Linux 스트림 창은 같은 Tauri 창 안에서 GTK GLArea가 영상을 그리고 WebKit은 그림 밖의 컨트롤 바만 그린다. 배포 기본값 `WEBKIT_DISABLE_DMABUF_RENDERER=1`에서는 투명 웹뷰 오버레이가 깨져 위·아래 분할 배치를 쓴다. 스트림은 창의 디바이스 픽셀 크기와 원본 해상도 중 작은 쪽에 맞춰 비율을 유지한다. 프레임률은 모니터 주사율과 `min(maxFps, 90)`을 넘지 않는다(기본 `maxFps=60`).

Wayland에서는 창 크기와 컨트롤 바 설정은 복원해도 절대 위치는 복원하지 않는다. "항상 위" 요청은 컴포지터에 따라 효과가 없을 수 있다. 2026-12-06 빌드로는 XRGB8888만 내놓는 sway 출력에서 영상을 캡처하지 못했다. macOS·Windows는 허브만 구현됐고 스트림 창에는 플랫폼별 네이티브 영상 뷰가 필요하다.

### 로컬 화면과 별도의 Linux 작업 공간

[Linux 작업 공간](linux-workspace.md)은 기존 모니터를 캡처하지 않는 Sway 세션과 그 세션 전용 Leftcar Host를 실행한다.

## 호스트 CLI: leftcar-cli (2026-11-12)

실행 중인 호스트(Tauri GUI `leftcar-host-desktop` 또는 사이드카 `leftcar-hostd`)를 루프백 패널 프로토콜로 제어한다. CLI는 호스트를 시작하지 않고 떠 있는 호스트를 조작한다.

### 연결

- 표준 발견 경로는 `${XDG_RUNTIME_DIR}/leftcar/panel-token`(0600)과 `panel-port`다. 두 호스트 변형이 같은 위치에 쓰므로 CLI는 어느 쪽이 떠 있든 붙는다.
- GUI 호스트는 기동할 때 자동으로 게시한다(`panel on 127.0.0.1:<port>` 로그). hostd는 인자를 생략하면 같은 위치를 쓰고 `--panel-token-file`로 바꿀 수 있다.
- 위치를 알 수 없으면 `--token-file`과 `--port-file`로 직접 지정한다.

### 헤드리스 기동

`leftcar-hostd`를 인자 없이 실행하면 mDNS, 제어 평면 7777, 패널이 함께 뜬다(2026-11-12 Linux 실측). 같은 프로필에서는 GUI 호스트와 동시에 실행할 수 없다(7777 단일 인스턴스).

### 상태 경로

플랫폼별 표준 경로는 Linux `${XDG_RUNTIME_DIR}/leftcar`, macOS `${TMPDIR}/leftcar`(사용자별 `/var/folders`), Windows `%LOCALAPPDATA%\leftcar`다. 셋 다 사용자 전용 권한 범위다.

CLI 코드는 크레이트 전체가 플랫폼 독립적이다(std만 쓴다). Linux 네이티브 테스트, Windows `cargo check --target x86_64-pc-windows-msvc --bins`, macOS CI(macos-latest에서 호스트 크레이트 clippy와 테스트)로 검증한다.

빌드는 아래와 같다.

```sh
cargo build --manifest-path apps/host-desktop/src-tauri/Cargo.toml --bin leftcar-cli
```

### 명령

| 명령 | 하는 일 |
| --- | --- |
| `status` | 플랫폼, LAN IP, 제어 포트, 세션, WAN 요약 |
| `pair begin` | 페어링 시작. 6자리 코드와 터미널 QR을 출력한다 |
| `pair show` | 마지막 세션의 QR을 다시 표시한다. 기존 offer와 대기 요청은 유지한다 |
| `pair pending`, `pair approve <offerId>`, `pair reject <offerId>`, `pair cancel <offerId>` | 대기 중인 페어링 요청 관리 |
| `devices`, `devices grant [deviceId]`, `devices revoke <deviceId>`, `devices revoke-all` | 기기 목록과 화면 접근 권한 |
| `wan`, `wan on`, `wan off` | 공개 WAN 매핑 상태와 켜기·끄기 |
| `sources` | 공유 가능한 화면 목록 |
| `session requests` | 입력 허용 대기 요청 목록 |
| `session input <id> on`, `session input <id> off` | 입력 승인과 해제 |
| `session stop <id>` | 세션 종료 |

- 터미널 QR은 어두운 터미널 극성에 맞춘다. 밝은 터미널에서는 `--json`의 `qr_payload`를 다른 QR 도구에 넣는다.
- `pair show`는 서버가 QR 페이로드를 보관하지 않으므로 CLI가 토큰 파일 옆 `cli-last-pairing.json`(0600)에 캐시한다. 패널 확장 명령 `get_active_pairing`으로 활성 offer와 대조해 죽은 QR은 거절한다.
- `--json`은 원시 패널 응답을 그대로 출력한다.
- 종료 코드는 0이 성공, 1이 호스트·프로토콜 오류, 2가 사용법 오류다.
