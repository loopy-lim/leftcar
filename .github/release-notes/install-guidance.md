## 설치 참고

이 릴리스의 파일은 모두 같은 커밋의 소스로 만들었습니다. 플랫폼별 서명 상태는 아래와 같습니다. 파일이 제대로 받아졌는지는 `SHA256SUMS.txt`로 확인합니다.

<!-- leftcar:macos notarized -->
### macOS (`Leftcar-Host-*-macOS-arm64.zip`)

- Apple Silicon 전용 빌드입니다. Developer ID로 서명했고 Apple 공증(notarization)을 받았습니다. 우회 절차 없이 바로 실행됩니다.
- zip을 풀어 `Leftcar Host.app`을 응용 프로그램 폴더에 옮깁니다. 터미널에서는 `ditto -x -k Leftcar-Host-*.zip .`을 쓰면 됩니다.
- 처음 실행하면 "다운로드한 앱" 확인 대화상자와 화면 기록·손쉬운 사용·입력 모니터링 권한 요청이 나옵니다. 권한은 Leftcar가 안내하는 때에 허용하면 됩니다.
- 이전에 ad-hoc 서명 앱을 쓰고 있었다면 세 권한을 한 번 다시 허용해야 할 수 있습니다.
<!-- /leftcar:macos -->
<!-- leftcar:macos ad-hoc -->
### macOS (`Leftcar-Host-*-macOS-arm64.zip`)

- Apple Silicon 전용 ad-hoc 서명 빌드입니다. 공증이 없어서 첫 실행이 차단됩니다.
- zip을 풀어 `Leftcar Host.app`을 응용 프로그램 폴더에 옮깁니다. 아카이브 유틸리티를 두 번 누르는 대신 터미널에서 `ditto -x -k Leftcar-Host-*.zip .`를 권장합니다.
- 차단 알림이 뜨면 시스템 설정 → 개인정보 보호 및 보안에서 "그래도 열기"를 선택합니다. 터미널에서는 `xattr -dr com.apple.quarantine /Applications/Leftcar\ Host.app`로 quarantine 표시를 지울 수도 있습니다.
- 서명 주체가 이전 릴리스(0.1.10, Apple Development 인증서)와 달라 화면 기록·손쉬운 사용 권한을 시스템 설정에서 다시 승인해야 할 수 있습니다.
<!-- /leftcar:macos -->

### Windows (`Leftcar.Host_*_x64-setup.exe`)

- 서명되지 않은 설치 파일입니다. SmartScreen의 "Windows가 PC를 보호했습니다" 화면이 뜨면 "추가 정보 → 실행"을 선택합니다.
- 브라우저가 `.exe`를 위험 파일로 표시할 수 있습니다. 코드 서명 인증서가 있어야 사라지는 경고입니다.
- 현재 사용자 전용으로 설치되므로 관리자 권한은 필요하지 않습니다.

### Linux (`Leftcar-Host-*_amd64.deb`, `Leftcar-Host-*_amd64.AppImage`)

- 서명되지 않은 프리뷰 빌드입니다. 무결성은 `SHA256SUMS.txt`로만 확인할 수 있습니다.
- 화면을 **공유하는** 컴퓨터에는 Hyprland·sway처럼 wlr 프로토콜을 제공하는 Wayland 컴포지터가 필요합니다. GNOME(Mutter)과 X11에서는 화면 공유가 되지 않습니다.
- `sudo apt install ./Leftcar-Host-*_amd64.deb`로 설치하고 앱 메뉴에서 **Leftcar**를 엽니다. AppImage도 같은 앱을 엽니다. FUSE 없이 실행하려면 `--appimage-extract-and-run`을 붙입니다.
- Leftcar에서 **내 화면 공유** 또는 **다른 컴퓨터에 연결**을 선택합니다. 화면 공유가 지원되지 않는 Linux 세션에서는 화면 보기로 바로 들어갑니다.
- NVIDIA 하드웨어 인코더를 쓸 수 없으면 H.264 소프트웨어 폴백에 시스템 `openh264`가 필요합니다. deb 의존성에는 들어 있지 않습니다.
- Linux 컴퓨터의 화면을 실제 Android 뷰어로 받는 것은 아직 확인하지 못했습니다. macOS·Windows 뷰어의 원격 화면 재생에는 OpenH264가 필요하며 실기기 검증 전입니다.

### Android 뷰어 (`Leftcar-Viewer-*.apk`)

- APK는 이 저장소의 내부 디버그 키로 서명합니다. 기존 설치와 같은 키라 그대로 덮어쓰기 설치가 됩니다.
- Play 스토어 밖에서 직접 설치하는 방식이라 기기가 "알 수 없는 앱" 설치를 한 번 더 묻습니다. 서명 여부와 관계없는 Android 기본 절차입니다.
- Galaxy XR 같은 헤드셋을 포함한 arm64-v8a 빌드입니다. 이전 버전 위에 덮어쓰면 페어링과 설정이 유지됩니다.
