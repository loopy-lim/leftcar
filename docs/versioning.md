# 버전·업데이트 안내

기준일: 2026-12-09. 기준 소스는 30e020e이다.

## 버전 문자열은 어디에 있나

| 위치 | 값 | 역할 |
| --- | --- | --- |
| `apps/host-desktop/src-tauri/tauri.conf.json` `version` | `0.1.16` | 실제 Host 번들 버전 |
| `apps/host-desktop/src-tauri/Cargo.toml` `version` | `0.1.16` | Host crate 버전. 번들 버전과 같아야 한다 |
| `apps/viewer-expo/android/app/build.gradle` `versionName` / `versionCode` | `0.1.16` / `20` | Viewer Android 버전. 설치 판별에는 `versionCode`를 쓴다 |
| `apps/host-desktop/package.json` `version` | `0.1.13` | 개발 추적용이다. 번들 버전과는 무관하다 |
| `apps/viewer-expo/package.json`, `app.config.ts` `version` | `0.1.6` | Expo가 표시하는 버전 |
| macOS capture shim 시작 ABI | `leftcar_capture_start_v9` | Host가 shim에서 찾는 진입점 |

숫자가 같다는 사실만으로 호환성이 증명되지 않는다. Host와 Viewer는 같은 소스에서 만든 한 쌍을 쓰고, build manifest의 `source.sha256`·`versions`·`artifactMetadata`·`target`·`signing`과 실제 파일 해시를 대조한다. Host의 계약과 Viewer의 계약은 서로 다른 계약이라 해시를 같게 만들지 않는다.

## 공개 릴리스

최신 공개 릴리스는 [v0.1.16](https://github.com/loopy-lim/leftcar/releases/tag/v0.1.16)(2026-12-07)이다. 파일은 아래와 같다(2026-12-09 GitHub API 조회).

| 파일 | 크기(bytes) | 서명 |
| --- | --- | --- |
| `Leftcar-Host-0.1.16-macOS-arm64.zip` | 5,608,042 | Developer ID 서명, Apple 공증 |
| `Leftcar.Host_0.1.16_x64-setup.exe` | 2,971,513 | 미서명 |
| `Leftcar-Host-0.1.16_amd64.deb` | 4,691,088 | 미서명 |
| `Leftcar-Host-0.1.16_amd64.AppImage` | 84,453,880 | 미서명 |
| `Leftcar-Viewer-0.1.16.apk` | 24,113,946 | 내부 디버그 키 |
| `SHA256SUMS.txt` | 491 | |

이번 조회는 메타데이터만 확인했다. 파일을 내려받아 서명·설치·업데이트를 다시 검증하지는 않았다.

과거 기록: 2026-09-13에 v0.1.4 APK를 `aapt2 dump badging`과 `apksigner verify --print-certs`로 확인했다. package `leftcar.ll3.kr`, versionCode `3`, versionName `0.1.4`, 인증서 DN `CN=Android Debug, O=Android, C=US`였다. APK SHA-256은 `3dade6eb378b54a60ca674335dd8d260fe5ecc8c0195ce9ba238dd99939e96fe`, 공개 인증서 SHA-256은 `dd0f47dc0791450eac89ac2d304930d642ff32ad888a618a1992a6225f3b9655`이다.

## 릴리스는 어떻게 만들어지나

태그를 밀거나 Release 워크플로를 수동 실행하면 `.github/workflows/release.yml`이 GitHub 호스팅 러너에서 만든다.

- 태그 이름은 Host 번들 버전, Viewer `versionName`과 같아야 한다. 워크플로가 둘을 검사하고 다르면 멈춘다.
- macOS는 `bun run build host-macos-internal`, Android는 `bun run build android-internal`, Linux는 `bun run build host-linux-internal`을 그대로 돌린다. Windows는 `tauri build`로 current-user NSIS 설치 파일을 만든다.
- APK는 기존 설치와 같은 내부 디버그 키로 서명한다. 키 파일은 저장소에 두지 않고 GitHub Actions 시크릿 `LEFTCAR_INTERNAL_DEBUG_KEYSTORE_BASE64`로만 전달한다.
- macOS는 Apple 서명 시크릿이 있으면 Developer ID로 서명하고 공증한다. 없으면 ad-hoc ZIP과 그에 맞는 설치 안내를 만들어 릴리스를 초안으로 남긴다. Apple 키를 GitHub에 올리지 않고 공증하려면 [로컬 공증 절차](../CONTRIBUTING.md#macos-로컬-공증)를 쓴다.
- Windows는 `WINDOWS_CERTIFICATE_BASE64` 시크릿이 있을 때만 서명 단계가 켜진다.
- Linux deb과 AppImage는 저장소 변수 `LEFTCAR_RELEASE_LINUX`가 `true`일 때만 공개 자산에 포함된다. v0.1.16부터 포함됐다.

## 산출물별 만드는 법

| 산출물 | 명령 | 서명과 증거 범위 |
| --- | --- | --- |
| 내부 Android | `bun run build android-internal` | release 최적화와 내장 JS, 내부 디버그 키 서명 |
| 개발 Android | `bun run build android-debug` | 개발 서버 의존. 독립 배포판이 아니다 |
| 배포 키 Android | `bun run build android-release` | 별도 키 설정이 필요하다 |
| 내부 macOS | `bun run build host-macos-internal` | 기본 ad-hoc. `LEFTCAR_HOST_SIGNING_IDENTITY`를 주면 shim 포함 번들 전체의 팀·타임스탬프·hardened runtime을 검증한다. 공증은 하지 않는다 |
| 공증 macOS | `zsh tools/release-macos-notarize.zsh <signed.app> <zip>` | 공증·스테이플 뒤 `spctl`이 Notarized Developer ID로 받아들이는지 확인한다 |
| 내부 Linux | `bun run build host-linux-internal` | deb과 AppImage. Host·내장 뷰어·`leftcar-cli`가 한 패키지다. 별도 뷰어 바이너리는 없다. 미서명 |
| Windows | Windows에서 `bun run --cwd apps/host-desktop tauri build` 또는 Release 워크플로 | current-user NSIS 설치 파일 |

## 빌드 전 검사

```text
bun run release:preflight -- --scope android-internal --json
bun run release:preflight -- --scope host-macos-internal --json
bun run release:preflight -- --scope host-linux-internal --json
bun run release:manifest -- verify /absolute/path/build-manifest.json
```

preflight는 구성 요소 버전, Android ABI와 Rust 대상, 필수 shim 심볼, lockfile, Gradle 배포 checksum, 의존성 관측을 검사한다. 결과는 둘로 나뉜다.

- `internalBuildable`: 구조가 갖춰져 내부 빌드를 시작할 수 있다.
- `distributionReady`: 공개 배포 준비가 끝났다. 취약점 검사 통과, Gradle 의존성 잠금, 라이선스 메타데이터가 모두 충족돼야 `true`다.

`android-release`은 공개 준비가 미완료면 실패한다. Gradle 의존성 목록은 잠기지 않은 캐시 관측이며 취약점 검사가 아니다. 이미 준비한 RustSec DB가 있으면 `LEFTCAR_CARGO_AUDIT_DB`로 디렉터리를 지정한다. 도구가 scanner를 자동 설치하지 않는다.

build manifest의 `releaseInputs`는 구성과 의존성 관측을 내용 해시로 연결한다. schema 1·2 manifest의 산출물 검증은 계속 지원하지만 `releaseInputs` 없는 옛 파일을 새 배포 준비 통과로 승격하지 않는다.

## 업데이트

자동 updater는 완료 조건으로 주장하지 않는다. [GitHub Releases](https://github.com/loopy-lim/leftcar/releases)에서 검증된 파일과 checksum을 확인해 수동으로 업데이트한다.

1. 릴리스 안내에서 지원 OS·기기, Host와 Viewer 조합, source commit, SHA-256, 알려진 제한을 확인한다.
2. 진행 중인 스트림과 파일 전송을 끝낸다. 앱 데이터와 페어링을 먼저 지우지 않는다.
3. Android는 같은 application ID와 호환되는 서명으로 `versionCode`가 큰 APK를 덮어쓴다. 설정·페어링·Host 핀 유지와 권한 재요청을 직접 확인한다.
4. debug 키와 배포 키가 다르면 덮어쓰기가 되지 않는다. 다른 application ID의 시험판이나 명시적 이전 경로를 먼저 준비한다. 기존 설치를 지워야 하면 데이터 손실과 재페어링을 설명하고 사용자가 선택하게 한다. 도구가 자동으로 uninstall하지 않는다.
5. macOS는 이전 앱과 새 앱의 서명 requirement를 비교한다. 다르면 화면 기록·손쉬운 사용 권한을 다시 허용해야 한다.
6. 첫 실행에서 Host identity 불일치, 승인 재검토, 저장 오류를 숨기지 않는다.

Android SecureStore는 앱 제거나 기기 복원 뒤 재사용을 보장하지 않는다. 복원된 자격으로 자동 신뢰를 가정하지 말고 다시 페어링한다. Host identity 파일과 OS 보호 페어링 토큰의 차이는 [보안 문서](07-security-privacy.md)에 있다.

기준: [Android 앱 서명](https://developer.android.com/studio/publish/app-signing), [Android 앱 버전](https://developer.android.com/studio/publish/versioning), [Expo SecureStore](https://docs.expo.dev/versions/latest/sdk/securestore/#android-auto-backup).

## 문제 버전 회수

문제가 확인된 파일은 릴리스 안내에 사용 중단을 적고, 정확한 버전·SHA-256·조합과 검증된 대체 파일을 안내한다. 이전 APK로 되돌리거나 Host를 재서명하는 것을 자동 안전 복구로 취급하지 않는다. 데이터와 설정 형식, 서명 호환성을 확인한 뒤 복구 절차를 준다.

문제 보고에는 OS·기기·코덱·전송 방식·해상도·FPS·창 수·재현 단계와 source·package 해시를 포함한다. QR·토큰·키·개인 화면·원본 파일명·IP가 담긴 로그는 그대로 게시하지 않는다.

## 브리지 버전

Rust와 TypeScript 사이의 계약은 `unikit-bridge`가 만든다(옛 이름 Rustra). 현재 버전은 아래와 같다.

| 패키지 | 버전 |
| --- | --- |
| Rust `unikit-bridge` | git `bb7f2df9119378afda57b5973ed8eaa6961d8fe4`(0.13.0) |
| `@unikit-bridge/cli`, `@unikit-bridge/rustra`, `@unikit-bridge/types` | 0.13.0 |
| `@unikit-bridge/react-native` | 0.11.0(패치 적용) |
| `@unikit-bridge/ui` | 0.7.2(패치 적용) |

계약을 고치면 `bun run unikit:generate`로 Rust 계약과 RN 모듈을 함께 갱신하고 `bun run unikit:check`로 일치를 확인한다. 생성 TS·C++·Kotlin은 직접 고치지 않는다. 네이티브 어댑터가 바뀌는 갱신은 JS만 교체하는 OTA로 취급하지 않고 APK를 다시 빌드한다.
