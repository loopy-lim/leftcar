# 플랫폼 권한과 남은 검증

기준일: 2026-12-09, 기준 소스 30e020e. 최초에는 2026-09-07에 조사했고 2026-10-13에 현재 구현에 맞게 다시 썼다. 최종 빌드와 실기기 상태는 [지원 범위와 완료 기준](completion-and-support.md)를 따른다.

## macOS Host

- 캡처 대상은 디스플레이다. 화면 기록 TCC 상태는 shim의 `CGPreflightScreenCaptureAccess`로 확인하고 Host 대시보드가 설정 열기와 재시작을 안내한다. 권한 없이 캡처에 성공한 것으로 처리하지 않는다.
- 원격 입력은 검토한 기기에 저장된 명시 거부가 없고 손쉬운 사용 권한이 유효하면 새 세션에서 자동 허용된다. 세션 OFF는 기기별 거부로 저장한다. OS 권한만으로 화면 승인이나 입력 허용을 대신하지 않는다.
- `persistent-content-capture`는 예제 entitlement와 런타임 확인만 있다. Apple 승인, 활성 entitlement, 장시간 안정성은 각각 확인해야 한다. entitlement가 없어도 내부 빌드는 되지만 그 권한을 가진 배포본으로 설명하지 않는다.
- `tauri.macos.conf.json`은 ad-hoc(`-`)을 기본으로 둔다. `LEFTCAR_HOST_SIGNING_IDENTITY`를 지정한 내부 빌드는 Developer ID로 서명한 번들 전체의 코드 서명을 검사한다. 공증은 `tools/release-macos-notarize.zsh`가 따로 한다. 설정 파일의 identity만으로 서명을 확인했다고 하지 않는다.
- 다음은 실기기 확인이 남아 있다. 사용자가 TCC를 허용하고 철회하는 일, Host·Viewer 종료 뒤 캡처 해제, 디스플레이 sleep/wake. 확장 화면(가상 디스플레이) 관리는 2026-10-13부터 소스에 있지만 생성·제거·권한·주 화면 보존은 미검증이다.

## Android Viewer

주력은 `apps/viewer-expo`다. `apps/viewer-android`는 옛 경로이고 현재 후보 APK의 근거로 쓰지 않는다.

### 선언된 권한

네이티브 main manifest는 네트워크, Wi-Fi/mDNS, wake lock, 진동, USB accessory 진입을 선언한다. QR용 CAMERA 등 의존성이 합치는 권한은 최종 manifest와 APK에서 함께 확인한다.

배포용 `src/release/AndroidManifest.xml`은 `READ_EXTERNAL_STORAGE`, `WRITE_EXTERNAL_STORAGE`, `SYSTEM_ALERT_WINDOW`를 merger remove로 뺀다. 파일 선택은 `expo-document-picker`와 앱 전용 경로를 써서 전체 외부 저장소 권한이 필요 없다. debug 빌드는 Expo·RN 개발 기능에 필요한 선언을 유지한다. 오버레이 기능은 만들지 않았다.

### 평문 통신 설정

`usesCleartextTraffic="true"`는 플랫폼의 설정일 뿐이다. Leftcar의 제어 채널은 애플리케이션이 인증하는 암호 채널이고 미디어는 세션 AEAD로 보호한다. 루프백 진단과 물리 AOAP 제어의 예외는 [보안 문서](07-security-privacy.md)에 적혀 있다.

### 백업

앱 전체 백업을 끄지 않고 `SecureStore`와 옛 `ReactNativePreferences.xml` shared preferences만 백업에서 뺀다. full backup, cloud backup, device transfer 세 경로를 모두 설정한다. 자체 XML을 쓰므로 `app.config.ts`의 `expo-secure-store.configureAndroidBackup`은 false다. Expo는 복원 뒤 키를 잃어 해독할 수 없는 SecureStore 항목을 이렇게 빼도록 안내한다. 근거: [Expo SecureStore](https://docs.expo.dev/versions/latest/sdk/securestore/#android-auto-backup), [Android 백업 규칙](https://developer.android.com/identity/data/autobackup).

2026-09-13에 로컬 Gradle의 `processReleaseMainManifest`와 `processDebugMainManifest`가 성공했고, release에서 세 권한 부재와 두 variant의 자체 XML 참조를 확인했다. 이후 최종 내부 APK의 manifest·resource table·compiled XML에서도 같은 것을 확인했다. 정확한 파일과 해시는 [후속 검증 기록](2026-09-13-completion-followup-validation.md)에 있다. 실제 backup/restore와 앱 업데이트는 실행하지 않았다.

### 화면 캡처 방지와 백그라운드

`StreamActivity`는 recent task에 표시되고 `FLAG_SECURE`를 쓰지 않는다. 스크린샷과 미리보기를 막지 않는다. 이 flag는 스크린샷과 비보안 display 표시를 제한하므로 Galaxy XR Home Space·Surface 호환성을 확인하기 전에는 켜지 않는다. 태블릿과 XR에서 스트림 표시, task 전환과 복귀, 스크린샷·미리보기를 따로 검증한 뒤 정한다. 근거: [Android secure activity 안내](https://developer.android.com/security/fraud-prevention/activities).

백그라운드와 화면 OFF에서의 수신은 지원 범위가 아니다. foreground service를 선언했다고 장시간 수신이 된다고 추정하지 않는다.

## Windows Host

WGC `CreateForMonitor`, Media Foundation H.264, `SendInput` 구현이 있다. CI의 Windows 빌드와 NSIS 산출은 패키징 증거일 뿐 실제 디스플레이·GPU·입력 결과는 아니다.

- 이 구현은 Win32 monitor interop 경로다. 일반 WGC picker 문서와 똑같이 `RequestAccessAsync`를 꼭 추가해야 한다고 단정하지 않는다. 사용 OS에서 `IsSupported`, 캡처 시작과 실패, 보호 콘텐츠, 노란 테두리, 종료 뒤 자원 해제를 확인한다. `CreateForMonitor`의 공식 최소 클라이언트는 Windows 10 1903이다. 근거: [Microsoft Win32 API](https://learn.microsoft.com/en-us/windows/win32/api/windows.graphics.capture.interop/nf-windows-graphics-capture-interop-igraphicscaptureiteminterop-createformonitor), [WGC 개요](https://learn.microsoft.com/en-us/windows/apps/develop/media-authoring-processing/screen-capture).
- 입력은 UIPI를 따른다. 현재 사용자 설치와 일반 권한 실행이 기본이고 관리자 앱을 조작하려고 자동으로 권한을 올리지 않는다.
- 서명된 설치본, 설치와 업데이트, 방화벽 안내, 실제 WGC·입력 검증은 배포 게이트로 남아 있다.

## iOS

지원 범위 밖이다. iOS 권한 준비를 Android·macOS 후보의 완료 조건에 넣지 않는다.

## 사용자가 다음에 할 검증

1. 같은 source digest의 Host와 APK로 LAN 제어와 미디어 연결을 짧게 3번, 그다음 10분, 30분 순서로 실행한다.
2. 태블릿과 Galaxy XR에서 source·input 승인, 회전·비율·task 복귀·process death, 케이블 재연결을 확인한다.
3. macOS TCC 철회와 종료 뒤 캡처 해제를 확인한다. Windows는 별도 기기에서 설치·WGC·UIPI·재연결을 확인한다.
4. Android에서 기존 APK 업데이트 시 페어링과 설정 유지, 백업·복원 뒤 재페어링과 저장 오류 안내를 확인한다. 자동 uninstall이나 reset으로 실패를 우회하지 않는다.

절차와 후보 선택은 [지원 범위와 완료 기준](completion-and-support.md), [Windows 검증](windows-remote-host.md), [macOS 지속 캡처](macos-persistent-capture.md)를 따른다.
