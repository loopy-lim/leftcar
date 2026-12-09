# 원격 테스트 환경 세팅 절차

2026-11-12에 작성했다. 기기를 연결하기 전 단계의 절차다. 특정 호스트명이나 기기 시리얼에 의존하지 않고 역할 기준으로 적었다. 어떤 머신과 기기가 역할을 맡아도 같은 절차를 따른다.

실제 연결과 실측 결과는 이 문서에 섞지 않고 날짜가 있는 별도 문서로 남긴다. 검증 수준 표기(E0–E7)는 [문서 인덱스](README.md#검증-수준)를 따른다.

## 역할과 조합

| 역할 | OS | 캡처·인코딩 경로 | 참고 |
| --- | --- | --- | --- |
| Host | Linux(Wayland) | wlr-screencopy, NVENC 또는 OpenH264 | [개발 환경 노트](dev-environment.md), [Linux Host 계획](plans/2026-11-01-linux-host.md) |
| Host | Windows 10 1903 이상 | WGC + Media Foundation 하드웨어 H.264 | [Windows Host](windows-remote-host.md), [Windows exe 계획](plans/2026-11-12-windows-host-exe.md) |
| Host | macOS | ScreenCaptureKit + macos-capture-shim | [개발 환경 노트](dev-environment.md)의 세션 제약 |
| Viewer | Android arm64 | viewer-expo APK + 네이티브 디코더 | [지원 범위](completion-and-support.md) |

테스트 매트릭스는 Host 3종과 Viewer 1대다. Viewer는 모든 Host에 같이 쓴다.

## 검증 사다리: 기기가 없는 단계부터

| 단계 | 필요한 것 | 할 수 있는 검증 |
| --- | --- | --- |
| 1 | Linux 빌드 머신 1대 | E1–E3. Host crate `cargo test --locked`, 교차 `cargo check`와 `clippy`(`x86_64-pc-windows-msvc`, cargo-xwin), Viewer Robolectric JVM 테스트, Windows NSIS 교차 산출 |
| 2 | Linux Host 1대 추가 | 물리 Viewer 없이 루프백 가짜 Viewer(제어 7777 루프백 + UDP 루프)로 호스트 파이프라인 라이브 검증. 스크래치 프로젝트라 필요하면 다시 만든다 |
| 3 | Android Viewer 1대 추가 | E4와 E6. 실기기 디코딩·표시·페어링·입력. 지연과 품질 수치는 E7 절차로 |
| 4 | Windows·macOS Host 추가 | E6. 각 OS의 캡처·인코딩·입력 실측(Windows는 물리 수용 8항목) |

각 단계는 이전 단계를 통과해야 의미가 있다. 기기를 동시에 다 갖출 필요는 없다.

## 네트워크 공통 전제

- 제어 평면은 **7777/tcp 인바운드**를 허용해야 한다. 인바운드가 기본 차단인 방화벽(ufw 등)은 명시 허용이 필요하다. mDNS 5353/udp는 자동 발견에 쓰고 선택이다. 대역이 다르면 IP와 QR로 직접 연결한다.
- 미디어 UDP는 Host가 Viewer로 먼저 보낸다. 데스크톱 Viewer는 설정한 범위 안에서 빈 포트를 찾는다. 기본은 `5001–5016`이다. 대시보드 설정이나 뷰어의 컴퓨터 목록에서 **뷰어 수신 UDP 포트**를 연다. `1024–65535` 안에서 연속한 1–64개를 정할 수 있고 변경은 새로 여는 영상 창부터 적용된다. Viewer 쪽 방화벽은 신뢰하는 Host IP에서 그 범위로 오는 UDP만 허용한다. Leftcar는 방화벽을 직접 바꾸지 않는다.
- 지연과 품질 측정(E6·E7)은 같은 LAN(5GHz 권장)에서만 한다. VPN이나 릴레이를 거친 지연 수치는 근거로 쓰지 않는다.
- 외부망 경로는 `wan` 모드(LCF·LCP 피드백)로 연결성과 프로토콜 정합성만 따로 확인한다.
- 빌드, 단위 테스트, CLI 원격 구동은 SSH나 VPN으로 어디서나 할 수 있다. 미디어 경로와 나눠서 계획한다.

## 역할별 체크리스트

### Linux Host

- 패키지는 [개발 환경 노트](dev-environment.md)의 빌드 요구 목록을 따른다(webkit2gtk-4.1, gtk3, libsoup3, pkg-config, openh264, NVENC을 쓸 경우 nvidia-utils, zenity, xdg-desktop-portal).
- GUI 실행에는 `WEBKIT_DISABLE_DMABUF_RENDERER=1`이 필요하다. 무인 운영은 `leftcar-hostd`를 단독 실행한다(mDNS, 7777, 패널이 함께 뜬다).
- 인코더는 세션 시작 때 자동으로 고른다(NVENC → OpenH264). `LEFTCAR_LINUX_ENCODER`로 강제할 수 있고 결과는 stats의 `encoder_id`와 `encoder_hardware_accelerated`로 확인한다.
- 방화벽은 7777/tcp가 필수이고 5353/udp는 선택이다.

### Windows Host

- 현지 빌드: [Windows Host 문서](windows-remote-host.md)의 순서대로 한다(`bun install --frozen-lockfile` → `cargo test` → `clippy -D warnings` → `tauri build`). 최초 셋업에는 Rust MSVC, VS Build Tools, Bun이 필요하다.
- 가져오기: [Windows exe 계획](plans/2026-11-12-windows-host-exe.md)의 Linux 교차 산출이나 Release 워크플로 수동 실행의 `windows-host-setup` 아티팩트를 가져다 설치한다. 현재 사용자 설치라 관리자 권한은 필요 없다. 미서명이라 SmartScreen의 "추가 정보 → 실행"이 필요하다.
- 설치 뒤에는 `%LOCALAPPDATA%\leftcar` 패널의 `leftcar-cli`로 제어한다.
- 실측은 [Windows Host 문서](windows-remote-host.md)의 물리 수용 8항목을 따른다(MFT identity, 1080p60 네 스트림, UIPI 제한, 눌린 키, 30분 soak 등).

### macOS Host

- 원격(SSH 계열) 세션에서 되는 것: shim 정책 테스트(`swift test`), Host crate `cargo test`, 빌드. WindowServer가 필요 없다.
- 원격 세션에서 안 되는 것: 화면 캡처 실측. 세션이 WindowServer 밖이고 덮개가 닫힌 화면 공유 상태면 활성 디스플레이 자체가 없다(`AppleClamshellState`로 확인). 실측은 덮개를 연 상태에서 사람이 GUI 터미널에서 실행한다.
- 무인 운영 때는 절전 방지(caffeinate 등)와 화면 잠금 상태(입력 승인과 캡처 제약)를 같이 관리한다.

### Android Viewer

- 요건은 `ro.product.cpu.abi`가 **arm64-v8a**인 기기다(기본 산출이 arm64 전용이라 32비트 전용 기기는 안 된다). 개발자 옵션과 USB 디버깅을 켠다.
- USB로 한 번 인증하면 무선 디버깅 `adb connect`로 선을 뗄 수 있다. 로그는 `adb logcat -s Leftcar`로 본다.
- APK 빌드(Linux 빌드 머신): 저장소 루트에서 `bun install`, `rustup target install aarch64-linux-android`, 환경변수 `ANDROID_HOME` 또는 `ANDROID_SDK_ROOT`, `ANDROID_NDK_HOME`, `LANG=LC_ALL=C.UTF-8`을 준비하고 `debug.keystore`를 둔 뒤 `:app:assembleRelease -PleftcarInternalBuild=true`를 돌린다(Expo 번들 포함, 디버그 서명).
- 설치는 `adb install -r`이다. 페어링은 Host의 `leftcar-cli pair begin`(터미널 QR)이나 GUI의 Ctrl+P 모달 뒤 기기 카메라 스캔으로 한다.

## 실행 기록

- 2026-11-12: 절차를 작성했다. 물리 기기를 연결하지 않아 실행은 없다. 기기를 연결하면 이 절차대로 진행하고 결과를 날짜가 있는 별도 문서로 남긴다.
