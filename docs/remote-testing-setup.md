# 원격 테스트 환경 세팅 절차 (역할 기반)

상태: 2026-11-12 작성. 물리 기기 연결 **전**의 절차 문서다. 특정 호스트명·기기 시리얼에
의존하지 않고 역할 기준으로 서술하며, 어떤 머신·기기가 역할을 맡아도 같은 절차를 따른다.
연결 실행과 실측 결과는 이 문서에 섞지 않고 별도 날짜 문서로 남긴다(문서 변경 규칙).
검증 수준 표기(E0–E7)는 [문서 인덱스](README.md)를 따른다.

## 역할과 조합

| 역할 | OS | 캡처·인코딩 경로 | 참고 |
| --- | --- | --- | --- |
| Host | Linux(Wayland) | wlroots screencopy, NVENC → openh264 폴백 | [dev-environment.md](dev-environment.md), [plans/2026-11-01-linux-host.md](plans/2026-11-01-linux-host.md) |
| Host | Windows 10 1903+ | WGC + Media Foundation HW H.264 | [windows-remote-host.md](windows-remote-host.md), [plans/2026-11-12-windows-host-exe.md](plans/2026-11-12-windows-host-exe.md) |
| Host | macOS | ScreenCaptureKit + macos-capture-shim | [dev-environment.md](dev-environment.md) 세션 제약 |
| Viewer | Android(arm64) | viewer-expo APK + 네이티브 디코더 | [README.md](README.md) 지원 표 |

테스트 매트릭스는 **Host 3종 × Viewer 1대**. Viewer는 모든 Host에 공용으로 재사용한다.

## 검증 사다리 — 기기가 없는 단계부터

| 단계 | 필요 조건 | 가능한 검증 |
| --- | --- | --- |
| 1 | 리눅스 빌드 머신 1대 | E1–E3. 호스트 크레이트 `cargo test --locked`, 교차 `cargo check`/`clippy`(`x86_64-pc-windows-msvc`, cargo-xwin), viewer Robolectric JVM 테스트, Windows NSIS 교차 산출 |
| 2 | + 리눅스 Host 1대 | 호스트 파이프라인 라이브 검증을 물리 뷰어 없이 루프백 fake viewer(제어 7777 루프백 + UDP 루프)로 수행. 스크래치 프로젝트이므로 필요 시 재구성한다 |
| 3 | + Android Viewer 1대 | E4/E6. 실기기 디코딩·표시·페어링·입력. 지연·품질 수치는 E7 절차로 |
| 4 | + Windows/macOS Host | E6. 각 OS 캡처·인코딩·입력 실측(Windows는 물리 수용 8항목) |

각 단계는 이전 단계를 통과한 뒤에만 의미가 있다. 기기가 전부 동시에 있을 필요는 없다.

## 공통 네트워크 전제

- 제어 평면 **7777/tcp 인바운드 허용**. 인바운드 DROP이 기본인 방화벽(ufw 등)은 명시
  허용이 필요하다. mDNS 5353/udp는 자동 발견용(선택) — 같지 않은 대역이면 수동 IP+QR로
  대체한다.
- 미디어 UDP 도달성 확인은 Host에서 Viewer로 먼저 보낸다. 데스크톱 Viewer는 설정한 범위 안에서 빈 포트를 찾는다. 기본은 `5001–5016`이다. 대시보드 설정이나 뷰어의 컴퓨터 목록에서 **뷰어 수신 UDP 포트**를 열고, `1024–65535` 안에서 연속 1–64개를 설정할 수 있다. 변경은 새로 여는 영상 창부터 적용된다. Viewer 방화벽은 신뢰하는 Host IP에서 그 범위로 오는 UDP만 허용한다. Leftcar는 방화벽을 직접 바꾸지 않는다.
- 지연·품질 측정(E6/E7)은 **같은 LAN(5GHz 권장)에서만**. VPN 릴레이 경유 지연 수치는
  근거로 쓰지 않는다.
- 외부망 경로는 `wan` 모드(LCF/LCP 피드백)로 연결성·프로토콜 정합성만 별도 검증한다.
- 빌드·단위 테스트·CLI 원격 구동은 SSH/VPN으로 어디서나 가능하다 — 미디어 경로와
  구분해서 계획한다.

## 역할별 온보딩 체크리스트

### Linux Host

- 패키지: [dev-environment.md](dev-environment.md)의 빌드 요구 목록(webkit2gtk-4.1,
  gtk3, libsoup3, pkg-config, openh264, NVENC 시도 시 nvidia-utils, zenity·xdg-desktop-portal).
- GUI 실행은 `WEBKIT_DISABLE_DMABUF_RENDERER=1` 필수. 무인 운영은 `leftcar-hostd`
  단독 실행(mDNS·7777·패널이 함께 기동).
- 인코더는 세션 시작 시 자동 선택(NVENC → openh264). `LEFTCAR_LINUX_ENCODER`로
  강제할 수 있고 결과는 stats의 `encoder_id`/`encoder_hardware_accelerated`로 확인한다.
- 방화벽: 7777/tcp 필수, 5353/udp 선택.

### Windows Host

- 산출 경로 A — 현지 네이티브 빌드: [windows-remote-host.md](windows-remote-host.md)의
  빌드 절차(`bun install --frozen-lockfile` → `cargo test` → `clippy -D warnings` →
  `tauri build`). 첫 셋업에 Rust MSVC + VS Build Tools + bun이 필요하다.
- 산출 경로 B — 가져오기: 리눅스 교차 산출(NSIS 인스톨러, 레시피는
  [plans/2026-11-12-windows-host-exe.md](plans/2026-11-12-windows-host-exe.md)) 또는 Release
  워크플로 수동 실행의 `windows-host-setup` 아티팩트를 전송해 설치. current-user 설치라 관리자 권한 불필요,
  미서명이라 SmartScreen "추가 정보→실행" 절차가 예상된다.
- 설치 후 제어는 `%LOCALAPPDATA%\leftcar` 패널의 `leftcar-cli`.
- 실측 체크리스트는 [windows-remote-host.md](windows-remote-host.md) 물리 수용 8항목
  (MFT identity, 1080p60/4-stream, UIPI 제한, stuck key, 30분 soak 등).

### macOS Host

- 원격(SSH 계열) 세션에서 가능: shim 정책 테스트(`swift test`), 호스트 크레이트
  `cargo test`, 빌드. WindowServer 불필요.
- 원격 세션에서 **불가능**: 화면 캡처 실측. 세션이 WindowServer 밖이고, 클램셸
  닫힘+화면 공유 상태면 활성 디스플레이 자체가 없다(`AppleClamshellState` 확인).
  실측은 **덮개를 연 상태에서 사람이 GUI 터미널에서** 실행한다.
- 무인 원격 운영 시 절전 방지(caffeinate 등)와 화면 잠금 상태(입력 승인·캡처 제약)를
  함께 관리한다.

### Android Viewer

- 요건: `ro.product.cpu_abi`가 **arm64-v8a**(기본 산출이 arm64 전용 — 32비트 전용
  기기는 불가), 개발자 옵션·USB 디버깅.
- USB 1회 인증 뒤 무선 디버깅 `adb connect`로 물리 분리 가능. 로그는
  `adb logcat -s Leftcar`.
- APK 빌드(리눅스 빌드 머신): 저장소 루트 `bun install`,
  `rustup target install aarch64-linux-android`, 환경변수
  `ANDROID_HOME`/`ANDROID_SDK_ROOT`/`ANDROID_NDK_HOME` + `LANG=LC_ALL=C.UTF-8`,
  `debug.keystore` 복사 후 `:app:assembleRelease -PleftcarInternalBuild=true`
  (Expo 번들 포함·디버그 서명).
- 설치 `adb install -r`. 페어링은 호스트 `leftcar-cli pair begin`(터미널 QR) 또는
  GUI Ctrl+P 모달 → 기기 카메라 스캔.

## 실행 기록

- 2026-11-12: 절차 작성. 물리 기기는 미연결이라 실행 없음. 기기가 연결되면 이 절차를
  따라 진행하고 결과를 별도 날짜 문서로 남긴다.
