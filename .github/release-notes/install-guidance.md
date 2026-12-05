## 설치 참고

이 릴리스 파일들은 같은 커밋의 소스로 만들었다. 플랫폼별 서명 상태는
아래와 같다. 파일 무결성은 `SHA256SUMS.txt`로 확인할 수 있다.

<!-- leftcar:macos notarized -->
### macOS (`Leftcar-Host-*-macOS-arm64.zip`)

- Apple Silicon 전용 빌드다. Developer ID로 서명하고 Apple 공증(notarization)
  티켓을 포함하고 있어 별도 우회 절차 없이 바로 실행된다.
- zip 해제 후 `Leftcar Host.app`을 응용 프로그램 폴더로 옮긴다.
  (터미널이면 `ditto -x -k Leftcar-Host-*.zip .`)
- 처음 실행하면 "다운로드한 앱" 확인 대화상자와 화면 기록·손쉬운 사용·입력
  모니터링 권한 요구만 나온다. 권한은 Host가 안내하는 시점에 허용한다.
- 기존에 ad-hoc 서명 앱을 쓰고 있었다면 화면 기록·손쉬운 사용·입력 모니터링
  권한을 한 번 다시 허용해야 할 수 있다.
<!-- /leftcar:macos -->
<!-- leftcar:macos ad-hoc -->
### macOS (`Leftcar-Host-*-macOS-arm64.zip`)

- Apple Silicon 전용 ad-hoc 서명 빌드다. 공증(notarization)이 없어서
  첫 실행이 차단된다.
- zip 해제 후 `Leftcar Host.app`을 응용 프로그램 폴더로 이동한다.
  (`아카이브 유틸리티` 더블클릭 대신 터미널이면
  `ditto -x -k Leftcar-Host-*.zip .` 권장)
- 차단 알림이 뜨면: 시스템 설정 → 개인정보 보호 및 보안 → 아래쪽
  "그래도 열기". 또는 터미널에서
  `xattr -dr com.apple.quarantine /Applications/Leftcar\ Host.app`.
- 서명 identity가 이전 릴리스(0.1.10, Apple Development 인증서)와 달라
  화면 기록·손쉬운 사용 권한을 시스템 설정에서 다시 승인해야 할 수 있다.
<!-- /leftcar:macos -->

### Windows (`Leftcar.Host_*_x64-setup.exe`)

- 서명되지 않은 설치 파일이다. SmartScreen의 "Windows가 PC를 보호했습니다"
  화면이 뜨면 추가 정보 → 실행을 선택한다.
- 브라우저가 `.exe`를 위험 파일로 표시할 수 있다. 마찬가지로 서명
  경로(코드 서명 인증서 구매)를 열면 사라지는 경고다.

### Linux (`Leftcar-Host-*_amd64.deb`, `Leftcar-Host-*_amd64.AppImage`)

- 서명되지 않은 내부 후보 빌드다. 무결성은 `SHA256SUMS.txt`로만 확인할 수 있다.
- 화면을 **공유하는** Linux 컴퓨터에는 Hyprland·sway 등 wlr 프로토콜을 제공하는
  Wayland 컴포지터가 필요하다. GNOME(Mutter)과 X11에서의 화면 공유는 지원하지 않는다.
- `sudo apt install ./Leftcar-Host-*_amd64.deb`로 설치하고 앱 메뉴에서 **Leftcar**를 연다.
  AppImage도 실행하면 같은 앱이 열린다. FUSE 없이 실행하려면 `--appimage-extract-and-run`을 붙인다.
- Leftcar에서 **내 화면 공유** 또는 **다른 컴퓨터에 연결**을 선택한다. 화면 공유가 지원되지 않는
  Linux 세션에서는 화면 보기로 바로 들어간다.
- NVIDIA 하드웨어 가속을 사용할 수 없으면 H.264 소프트웨어 폴백에 시스템 `openh264`가 필요하다
  (deb 의존성에는 포함되어 있지 않다).
- 실제 Android 뷰어 수용이 끝나기 전 단계라, 저장소 변수 `LEFTCAR_RELEASE_LINUX`를
  `true`로 두지 않으면 공개 릴리스에는 올라가지 않는다.

### Android 뷰어 (`Leftcar-Viewer-*.apk`)

- APK는 이 저장소의 내부 디버그 키로 서명된다(기존 설치와 같은 키라
  덮어쓰기 설치가 호환된다). Play 스토어 외 직접 설치(sideload)라서
  기기가 "알 수 없는 앱" 설치 확인을 한 번 더 요구하는데, 이는 서명
  여부와 무관한 Android의 기본 절차다.
- Galaxy XR 등 헤드셋에 맞는 arm64-v8a 빌드다. 이전 버전 위에 그대로
  덮어쓰기 설치하면 페어링·설정이 유지된다.
