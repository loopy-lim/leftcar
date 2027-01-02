# Leftcar

Leftcar는 컴퓨터 화면을 다른 기기에서 보고, 필요하면 키보드와 마우스로 조작하는 화면 공유 도구다. MIT 라이선스 오픈소스다.

화면을 주는 쪽을 Host, 받는 쪽을 Viewer라 부른다. macOS·Windows·Linux용 데스크톱 앱 하나가 두 역할을 모두 맡는다. Android 폰과 태블릿은 Viewer 앱으로 받고, 모니터마다 따로 창을 연다. 계정도 중계 서버도 없이 같은 네트워크에서 바로 연결한다.

최신 공개 릴리스는 [v0.1.16](https://github.com/loopy-lim/leftcar/releases/tag/v0.1.16)(2026-12-07)이다.

## 기존 설치에서 전환하기

Android의 현재 Viewer 패키지는 `leftcar.ll3.kr`이다. 이전 `dev.leftcar.viewer` 설치와 앱 저장소를 공유하지 않으므로 자동 업데이트나 인증 토큰 복사는 불가능하다. 이전 앱을 지우기 전에 저장한 PC 주소와 포트를 확인해 두고, 현재 Viewer에서 PC를 추가한 뒤 Host에 표시된 새 코드로 페어링한다. 화면과 입력을 확인한 뒤 Host에서 이전 기기의 권한을 해제하고 이전 앱을 제거한다. 기존 Expo Viewer 사용자는 같은 패키지와 서명으로 업데이트한다.

데스크톱은 처음 열 때 이전 Host와 Viewer의 저장 PC를 가져온다. 이미 저장된 주소와 인증 정보가 충돌하면 현재 설정을 우선한다. 주소나 호스트 키가 바뀐 PC는 Host에서 신원을 확인한 뒤 다시 페어링한다.

## 지원 범위

| 역할 | 플랫폼 | 상태 |
| --- | --- | --- |
| Host | macOS(Apple Silicon) | 주 검증 대상. v0.1.15부터 Developer ID 서명과 공증을 받는다 |
| Host | Windows 10 1903 이상 x64 | 구현과 CI 빌드는 됐고 실기기 수용은 남아 있다. 설치 파일은 미서명이다 |
| Host | Linux x64(Wayland: Hyprland, sway) | v0.1.16부터 미서명 프리뷰(deb, AppImage)로 배포한다. GNOME(Mutter)과 X11은 지원하지 않는다 |
| Viewer | Android arm64 폰·태블릿 | 주 검증 대상. APK는 내부 디버그 키로 서명한다 |
| Viewer | 데스크톱 앱에 내장 | Linux는 GTK로, macOS·Windows는 WebView 캔버스로 화면마다 창을 연다. macOS·Windows 재생은 실기기 검증 전이다 |

macOS·Windows에서 원격 화면을 보려면 OpenH264가 필요하다(macOS: `brew install openh264`, Windows: `openh264.dll` 또는 `libopenh264.dll`을 앱 실행 파일과 같은 폴더에 설치).

Linux Host는 NVIDIA NVENC(HEVC/H.264) 또는 AMD/Intel VAAPI(H.264) 하드웨어 인코더를 쓰고, 없으면 OpenH264 소프트웨어로 대체한다. 소프트웨어 경로에는 시스템 `openh264`가 필요하다.

v0.1.16의 Linux Host는 H.264만 보낸다. 현재 소스는 HEVC를 먼저 시도하고, 뷰어의 재전송 요청에 답하고, 손실과 지연에 따라 비트레이트를 조절한다. 이 변경은 아직 실제 Android 기기로 받아 보지 않았다([연구 기록](docs/research/2026-12-05-linux-media-recovery-adaptive.md)).

어떤 조합을 어디까지 검증했는지는 [지원 범위와 완료 기준](docs/completion-and-support.md)에 정리했다. 날짜별 실측 기록은 [구현 증거 문서](docs/EVIDENCE.md)에 있다.

## 받는 곳과 서명

[GitHub Releases](https://github.com/loopy-lim/leftcar/releases)에서 받는다. 한 릴리스의 파일은 모두 같은 커밋의 소스로 만들고, `SHA256SUMS.txt`로 무결성을 확인한다.

| 파일 | 서명 | 첫 실행 |
| --- | --- | --- |
| `Leftcar-Host-<버전>-macOS-arm64.zip` | Developer ID 서명, Apple 공증 | 우회 절차 없이 바로 실행 |
| `Leftcar.Host_<버전>_x64-setup.exe` | 미서명 | SmartScreen에서 "추가 정보 → 실행" |
| `Leftcar-Host-<버전>_amd64.deb`, `.AppImage` | 미서명 프리뷰 | 무결성은 `SHA256SUMS.txt`로만 확인 |
| `Leftcar-Viewer-<버전>.apk` | 내부 디버그 키 | 기존 설치 위에 덮어쓴다 |

Windows는 코드 서명 인증서를 CI 시크릿으로 등록하면 서명 단계가 자동으로 켜진다. Linux 패키지는 서명 경로가 아직 없다. 자세한 설치 절차는 각 릴리스의 안내를 따른다.

## 연결 방법

1. Viewer에서 컴퓨터를 찾는다. 같은 네트워크면 자동으로 보이고, 주소를 직접 입력할 수도 있다.
2. Host가 보여 주는 QR을 스캔하거나 6자리 코드를 입력한다.
3. Host 쪽에서 기기 이름을 확인하고 허용한다. 어떤 화면을 보여 줄지도 Host에서 정한다.
4. Viewer에서 모니터마다 "열기"를 누른다. 화면마다 독립된 창이 열린다.

같은 LAN 직접 연결이 기본이다. Tailscale 주소로도 연결되고, 공개 인터넷 연결(UPnP)은 Host에서 켜야만 쓴다. 방화벽은 Leftcar가 직접 바꾸지 않는다. 제어 연결에 TCP 7777번이 필요하고, 영상은 UDP로 간다. 데스크톱 뷰어는 기본으로 UDP 5001–5016번을 받는다.

입력은 선택이다. 페어링으로 검토한 기기는 Host가 거부하지 않는 한 새 세션에서 입력을 쓴다. 세션에서 끄면 그 기기의 거부로 저장된다. macOS와 Windows는 운영체제 입력 권한도 따로 허용해야 한다. 포인터 전송률은 영상 프레임률의 2배(60fps면 120Hz)까지 올린다.

그 밖에 시스템 오디오, 파일 전송, 클립보드 공유, 개인정보 보호 커튼, macOS 확장 화면(실험), Mac과 Android 사이의 키보드·마우스 공유가 있다. 각 기능의 검증 상태는 [지원 범위와 완료 기준](docs/completion-and-support.md)에 있다.

## 보안

- 페어링 코드와 Host 승인으로 연결을 제한한다. QR에는 Host의 Ed25519 정체 키가 들어 있어 이후 연결은 같은 Host인지 확인한다.
- 제어 채널은 ChaCha20-Poly1305로 암호하고, 영상과 입력은 세션에서 새로 만든 키로 암호한다. 서버와 JavaScript 런타임은 암호문만 다룬다.
- 페어링 비밀은 macOS Keychain, Windows Credential Manager, Android SecureStore에 둔다.
- 원격 제어용 릴레이([apps/relay-cloudflare](apps/relay-cloudflare/README.md))는 제어 평면의 암호문만 옮긴다. 영상은 릴레이를 거치지 않는다.
- Windows Host는 일반 권한으로 실행되므로 관리자 권한 앱은 조작하지 못한다(UIPI).

자세한 내용은 [보안과 개인정보 보호](docs/07-security-privacy.md)에 있다.

## 개발

| 도구 | 버전 |
| --- | --- |
| Bun | 1.4.1(`package.json`의 `packageManager`) |
| Node | 22.21.1(CI 기준) |
| Rust | 1.99.1(`rust-toolchain.toml`) |
| Android 빌드 | JDK 17, NDK 27.1.12297006, cargo-ndk 4.1.2, SDK 대상 aarch64-linux-android·x86_64-linux-android |
| Linux Host 빌드 | webkit2gtk-4.1, gtk3, pkg-config |

```text
bun install --frozen-lockfile
bun run doctor      # 개발 환경 점검. 범위: js, android, host-macos, host-linux, windows, rust
bun run verify      # 전체 검증(JS, Rust, Host, Android JVM). `verify js`, `verify rust`로 나눠 돌린다
```

주요 검사 명령은 아래와 같다.

```text
bun run typecheck
bun run test                    # Vitest
bun run test:contract
bun run test:architecture       # TS·Kotlin 구조 규칙
bun run test:ui                 # 브라우저 UI 회귀. 처음엔 `bun run setup:browser`
bun run unikit:generate         # Rust 계약에서 TS·C++·Kotlin 재생성
bun run unikit:check
cargo test --workspace --locked
cargo test --manifest-path apps/host-desktop/src-tauri/Cargo.toml --locked
cargo clippy --workspace --all-targets --locked -- -D warnings
```

React·React Native·TSX를 고치면 `npx -y react-doctor@latest . --verbose`로 100점을 받은 뒤 타입 검사와 테스트를 다시 돌린다. 이 검사들은 실기기 영상 연결을 증명하지 않는다.

내부 빌드는 아래와 같다. 빌드는 저장소 밖에 manifest를 남기고, `bun run release:manifest -- verify <manifest>`로 산출물을 대조한다.

```text
bun run build android-internal        # Android APK(내부 디버그 키)
bun run build host-macos-internal     # macOS 앱(기본 ad-hoc 서명)
bun run build host-linux-internal     # Linux deb와 AppImage. Host·내장 뷰어·leftcar-cli·leftcar-hostd 포함
bun run --cwd apps/host-desktop tauri build   # Windows NSIS 설치 파일(Windows에서)
bun run dev:host:macos                # 설치본을 제자리에서 교체하는 macOS 개발 빌드
```

빌드 전에 `bun run release:preflight -- --scope host-linux-internal --json`으로 구성과 의존성을 먼저 확인할 수 있다. 서명·공증·배포 절차는 [CONTRIBUTING.md](CONTRIBUTING.md)에 있다.

## 저장소 구성

| 경로 | 내용 |
| --- | --- |
| `apps/host-desktop` | React Native Web으로 호스트 대시보드, 공유·승인, 페어링과 뷰어의 컴퓨터·디스플레이 목록을 표시한다. Rustra 생성 명령으로 코드와 검색 주소를 검사한다. Tauri 2가 창·트레이와 네이티브 IPC를 맡는다. `leftcar-cli`, `leftcar-hostd`도 포함한다. |
| `native/leftcar-unikit` | Android의 React Native 화면에서 Rustra(UniKit JSI)로 검색 주소 정책을 호출한다. 영상과 입력은 별도 네이티브 경로를 쓴다 |
| `apps/viewer-expo` | Expo·React Native Android Viewer |
| `apps/relay-cloudflare` | Cloudflare Workers 제어 평면 릴레이 |
| `crates/` | Rust 워크스페이스(계약, 세션, FEC, 디코더, 데스크톱 뷰어 엔진) |
| `native/` | Android 네이티브 뷰어, macOS 캡처 shim |
| `packages/ui-tokens` | Host와 Viewer가 같이 쓰는 디자인 토큰과 번역 |
| `tools/` | 빌드·검증·릴리스 도구 |
| `site/` | 설치 사이트 |

## 문서

- [문서 인덱스](docs/README.md): 모든 문서의 위치와 읽는 순서
- [지원 범위와 완료 기준](docs/completion-and-support.md): 무엇을 검증했고 무엇이 남았는지
- [버전·업데이트 안내](docs/versioning.md): 버전 문자열과 빌드 전 검사
- [화면 안내](docs/screen-guide/README.md): Host와 Viewer 화면 흐름
- [Linux 작업 공간](docs/linux-workspace.md): 물리 모니터를 쓰지 않는 별도 Linux 작업 공간 여는 법
- [기여 안내](CONTRIBUTING.md): 개발 환경과 검증 명령
- [디자인 시스템](DESIGN.md)
