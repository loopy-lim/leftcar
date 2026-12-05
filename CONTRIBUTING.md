# Contributing

## 개발 환경

- Rust **1.99.1**: 저장소의 `rust-toolchain.toml` 사용, rustfmt·clippy 포함
- Bun: 설치와 JS/TS 스크립트의 기본 진입점. `package.json`의 `packageManager`(**1.4.1**)가 CI 기준 버전이며 `bun run doctor`는 호환되는 상위 릴리스(1.4.3 등)도 통과시킨다
- Node **22.21.1**: CI 기준. Expo/React Native와 Gradle 플러그인의 요구 버전은 `bun run doctor`로 확인
- JDK **17**(`JAVA_HOME`), Android SDK(`ANDROID_HOME` 또는 `ANDROID_SDK_ROOT`), NDK **27.1.12297006**, `cargo-ndk` **4.1.2**, Rust 대상 `aarch64-linux-android`·`x86_64-linux-android`(생성 Rustra 모듈의 두 ABI). 앱 APK의 기본 ABI는 arm64다.
- macOS Host: Xcode 명령줄 도구의 Swift와 저장소에 선언된 Tauri CLI

## 로컬 셋업

```bash
bun install --frozen-lockfile
bun run doctor js
bun run setup:browser           # 최초 실제 브라우저 검사 준비
```

## 기본 검증 명령

```bash
bun run doctor                 # 전체 개발 환경 확인
bun run verify                 # JS + Rust workspace + 별도 Host + Android JVM
bun run verify js              # JS/React/타입/계약/구조/실제 화면 검사
bun run verify rust            # Rust와 해당 플랫폼의 네이티브 컴파일·정책 검사
```

전체 검증은 설치·기기 실행·화면 전송을 수행하지 않는다. macOS 전체 캡처 어댑터는 컴파일하고, 실제로 실행하는 Swift 검사는 합성 데이터의 순수 정책 경계다. React/React Native/스타일 변경은 루트의 `npx -y react-doctor@latest . --verbose`에서 **100 / 100**을 받아야 하며 이후 타입 검사와 관련 테스트를 다시 통과해야 한다. 경고를 숨기는 ignore나 점수 덮어쓰기는 사용하지 않는다.

개별 검사:

```bash
cargo test --workspace
cargo clippy --workspace --tests -- -D warnings
bun run typecheck                # 루트 tsc -b + viewer-expo/host-desktop 앱 typecheck 포함
bun run --cwd apps/viewer-expo typecheck  # Expo app/ 화면 포함(루트 typecheck에도 포함됨)
bun run test
bun run test:contract
bun run test:architecture
cargo test --manifest-path apps/host-desktop/src-tauri/Cargo.toml --locked  # Host crate(루트 워크스페이스 밖)
```

- 빌드 산출이 필요할 때: `cargo check --workspace`. 계약 생성은 아래 `unikit:generate`·`unikit:check`를 사용한다.
- `docs/` 변경 시: `docs/README.md`의 상태 표/근거 수준과 동기화

2026-10-13 기준 `test:architecture`는 기존 KM Kotlin 네트워크·암호 정책 위반 **32건**으로 실패한다. `verify js`·전체 verify·CI도 이 검사를 포함하므로 전체 통과로 표시하지 않는다. React Doctor·타입·단위 테스트의 통과와 구분하며, ignore로 숨기지 않는다. 나머지 검사와 의존성 경고는 [현재 작업 기록](docs/plans/2026-10-13-performance-security.md)을 따른다.

## 내부 빌드와 산출물 확인

```bash
bun run build android-internal
bun run build host-macos-internal
bun run release:manifest -- verify /absolute/path/build-manifest.json
```

내부 Android 빌드는 기존 `apps/viewer-expo/android/app/debug.keystore`를 사용한다. 다른 위치의 기존 키를 사용할 때는 `LEFTCAR_INTERNAL_DEBUG_KEYSTORE`에 절대 경로를 지정한다. 키가 없으면 빌드를 시작하기 전에 실패하며 자동 생성하거나 복사하지 않는다. 공개 배포용 키는 `android-release`의 별도 설정이다. macOS 내부 빌드는 기본 ad-hoc으로 서명하고 로컬 서명과 공증 여부를 manifest에 구분해 기록하며 공개 배포를 수행하지 않는다.

### macOS 로컬 공증

검토한 릴리스 태그 또는 커밋의 깨끗한 체크아웃에서 실행한다. `SIGNED_APP`에는 빌드 manifest의 `host-bundle` 경로가 가리키는 앱을 **복사한 경로**를 지정한다. 스테이플이 원본 번들의 manifest 해시를 깨뜨리지 않도록 하기 위해서다.

```bash
export APPLE_SIGNING_IDENTITY="Developer ID Application: Name (TEAMID)"
export APPLE_KEYCHAIN_PROFILE="my-notary-profile"
LEFTCAR_HOST_SIGNING_IDENTITY="$APPLE_SIGNING_IDENTITY" bun run build host-macos-internal
# 빌드된 번들을 복사한 뒤 실제 경로와 릴리스 버전을 지정한다.
zsh tools/release-macos-notarize.zsh "$SIGNED_APP" "$OUTPUT_ZIP"
```

`LEFTCAR_HOST_SIGNING_IDENTITY`를 주면 캡처 shim을 번들링 전에, 실행 파일과 번들을 Tauri가 같은 인증서로 서명하고, 빌드가 번들 안 모든 Mach-O의 팀·보안 타임스탬프·hardened runtime을 검증한다(Tauri와 `codesign --deep`은 `Contents/Resources`의 shim을 서명하지 않는다). 공증·스테이플·Gatekeeper 평가는 빌드와 분리된 `release-macos-notarize.zsh`가 수행하며 CI와 로컬 리허설이 같은 경로를 쓴다. 스테이플은 번들 바이트를 바꾸므로 빌드 manifest의 `host-bundle` 해시는 스테이플 전 번들 기준이다.

로컬 인증서와 `notarytool store-credentials` 프로필은 Mac에만 둔다. 공개 저장소에 개인 Mac 러너를 등록하지 않는다. 브랜치 조건이나 러너 라벨은 외부 기여 코드의 러너 접근을 차단하지 못한다. 키를 내보내지 않고 자동화하려면 신뢰된 워크플로만 실행할 별도 비공개 릴리스 저장소가 필요하다.

GitHub 호스팅 Release는 Apple 시크릿이 없으면 ad-hoc ZIP을 만들어 릴리스를 초안으로 남긴다. 같은 태그에서 만든 로컬 공증 ZIP으로 교체하고 전체 자산의 `SHA256SUMS.txt`를 다시 계산한다. `bun tools/release-notes.mjs .github/release-notes/install-guidance.md --macos notarized`로 설치 안내를 갱신한다. 초안에서 받은 자산을 검증하고 나서 게시한다. 다른 플랫폼 자산은 그대로 둔다.

호스팅 러너에서 자동 서명하는 대안은 Apple 개인키를 GitHub에 맡겨야 하므로 기본 설정에서는 사용하지 않는다. 아래 도구의 `--dry-run`은 `.p12`를 만들어 비대화형 서명만 검증한다. 이 옵션 없이 실행하면 Apple 시크릿을 등록한다.

```bash
zsh tools/release-apple-secrets.zsh --repo <owner/name> --identity "Developer ID Application: Name (TEAMID)" \
  --key <private-key.pem> --cert <certificate.pem> --ca <developer-id-ca.pem> \
  --api-key <AuthKey_KEYID.p8> --issuer <issuer-uuid> [--dry-run]
```

빌드는 저장소 밖에 manifest와 실제 산출물을 보관한다. 소스 해시와 패키지 안의 네이티브 일치를 확인해도 설치·OS 권한·실기기 성능까지 확인된 것은 아니다. 비교 시험은 별도 `LEFTCAR_BENCHMARK_PROFILE`과 전용 절대 `LEFTCAR_BENCHMARK_ROOT`를 사용한다. 일반 설치본의 앱 데이터나 자격 저장소를 시험 상태로 재사용하지 않는다.

## 실제 Host와 모델 테스트의 범위

실제 세션 승인·취소·정리 정책은 `apps/host-desktop/src-tauri`의 ControlServer/PairingServer와 네이티브 캡처 경계에 연결돼 있다. `crates/host-core`의 FakeCapture/FakeEncoder 경로는 모델 테스트용이다. 이 crate의 테스트 결과를 실제 ScreenCaptureKit·Windows 캡처 또는 기기 전송 증거로 취급하지 않는다.

## UniKit 코드젠

계약(Rust `control-contract`)을 고치면 다음 두 명령으로 Rust 계약과 RN 모듈을 함께 갱신·검사한다:

```bash
bun run unikit:generate
bun run unikit:check
```

- 현재 `unikit-bridge` 코어(0.13.0)·CLI(0.13.0)·react-native(0.11.0)·types(0.13.0)를 사용한다.
- 생성 TS/C++/Kotlin과 manifest는 직접 고치지 않는다. Bun hoisting 경로와 공유 Cargo 입력 검사는 앱 소유 Android Gradle에 있으며 재생성 후에도 유지된다.
- 새 RN 정적 어댑터는 owned-response FFI를 요구한다. JS만 교체하지 말고 APK를 다시 빌드한다. Android 디렉터리에서 `./gradlew :app:assembleDebug :app:testDebugUnitTest --no-daemon`으로 C++ 링크와 JVM 검사를 함께 확인할 수 있다.
- 기기 검증 절차(E9 역사 기록): Metro를 띄우고(`bunx expo start --dev-client --port 8082` + `adb reverse tcp:8081 tcp:8082`) 대상 앱 설치·실행 뒤 `leftcar://unikit-proof`에서 `addNumbers(20,22)=42`와 계약 해시를 확인한다.

## PR 규칙

- 최소 변경 단위로 구현하고, 각 변경은 plan task와 연동해 요약
- 아키텍처 위반(입력 주입, Kotlin shim policy 침범)은 PR 전에 `bun run test:architecture`를 통과해야 함
- 보안·증거가 바뀌면 `docs/EVIDENCE.md`에 상태 반영
- 라이선스/저작권 header 변경이 있을 경우 `LICENSE` 및 매니페스트의 SPDX 정책 일치 확인
