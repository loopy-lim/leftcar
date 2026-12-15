# 기여 안내

## 개발 환경

| 도구 | 버전 | 비고 |
| --- | --- | --- |
| Bun | 1.4.1 | `package.json`의 `packageManager`. 설치와 JS·TS 스크립트의 기본 진입점이다. 상위 호환 릴리스(1.4.3)도 `bun run doctor`를 통과한다 |
| Node | 22.21.1 | CI 기준. Expo·React Native·Gradle 플러그인이 쓴다 |
| Rust | 1.99.1 | `rust-toolchain.toml`. rustfmt과 clippy 포함 |
| JDK | 17 | `JAVA_HOME` |
| Android SDK | NDK 27.1.12297006 | `ANDROID_HOME` 또는 `ANDROID_SDK_ROOT` |
| cargo-ndk | 4.1.2 | Rust 대상 aarch64-linux-android·x86_64-linux-android. 앱 APK의 기본 ABI는 arm64다 |
| macOS | Xcode 명령줄 도구 | Swift와 NSH CLI 0.9.0 |

## 로컬 셋업

```bash
bun install --frozen-lockfile
bun run doctor js
bun run setup:browser           # 브라우저 UI 회귀를 처음 돌릴 때
```

## 검증 명령

```bash
bun run doctor                  # 개발 환경 전체 점검
bun run verify                  # JS + Rust 워크스페이스 + Host crate + Android JVM
bun run verify js               # 타입·Vitest·계약·구조·React Doctor·브라우저 UI 회귀
bun run verify rust             # Rust 포맷·구조·테스트·clippy와 플랫폼별 네이티브 검사
```

전체 검증은 설치·기기 실행·화면 전송을 하지 않는다. 개별 검사는 아래와 같다.

```bash
bun run typecheck                            # 루트 tsc -b와 viewer-expo·relay typecheck
bun run nsh:host:check && bun run nsh:host:test # 데스크톱 UI와 네이티브 확장
bun run test                                  # Vitest
bun run test:contract
bun run test:architecture                     # TS·Kotlin 구조 규칙
bun run test:ui                               # 브라우저 UI 회귀
cargo test --workspace --locked
cargo test --manifest-path apps/host-desktop/core/Cargo.toml --locked   # Host crate(루트 워크스페이스 밖)
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo clippy --manifest-path apps/host-desktop/core/Cargo.toml --all-targets --locked -- -D warnings
```

React·React Native·JSX·TSX·스타일·컴포넌트 동작을 고치면 루트에서 `npx -y react-doctor@latest . --verbose`를 돌려 **100 / 100**을 받는다. 그 다음 타입 검사와 관련 테스트를 다시 돌린다. ignore 규칙이나 점수 덮어쓰기로 결과를 숨기지 않는다. 도구가 돌아가지 않으면 통과했다고 쓰지 않고 미검증 항목으로 남긴다.

`bun run test:architecture`는 PR 전에 통과해야 한다. 2026-11-03에 KM Kotlin 모듈의 네트워크·암호 규칙 위반 32건을 문서화된 경로 한정 예외로 정리했고 지금은 깨끗하다([기록](docs/EVIDENCE.md#기존-베이스라인-결함-해소linux-최초-전체-녹색--2026-11-03)). 예외를 더 두려면 문서에 근거를 먼저 적는다. 허용목록을 넓히거나 검사에서 빼서 숨기지 않는다.

## CI

`.github/workflows/ci.yml`는 바뀐 영역에 맞는 잡만 돌린다.

| 잡 | 실행 머신 | 하는 일 |
| --- | --- | --- |
| TypeScript | ubuntu | 단위·계약 테스트, 타입 검사, React Doctor 100점 확인, 브라우저 UI 회귀, 구조 규칙, 코드재생성 diff 없음 |
| Rust | ubuntu | 포맷, 구조 테스트, 워크스페이스 테스트, clippy |
| macOS Host | macos | 캡처 shim 빌드, Swift와 Rust 미디어 암호 상호 운용, Host crate 테스트·clippy, Swift 정책 테스트 |
| Android native | ubuntu | NDK와 cargo-ndk 설치, 디버그 키 생성, Gradle APK 링크와 JVM 단위 테스트 |
| Windows Host | windows | Host 테스트와 clippy |
| Linux Host | ubuntu | GTK 4와 NSH CLI 설치, NSH 빌드·테스트, 런처 검사(`desktop-file-validate`), Host 테스트와 clippy |

CI의 증거 수준 요약은 E1·E2·E3까지만 주장한다. 기기 설치와 실제 화면 전송(E5~E7)은 별도 게이트다.

## 내부 빌드와 산출물 확인

```bash
bun run build android-internal
bun run build host-macos-internal
bun run build host-linux-internal
bun run release:manifest -- verify /absolute/path/build-manifest.json
```

내부 Android 빌드는 기존 `apps/viewer-expo/android/app/debug.keystore`를 쓴다. 다른 위치의 키를 쓰려면 `LEFTCAR_INTERNAL_DEBUG_KEYSTORE`에 절대 경로를 지정한다. 키가 없으면 빌드를 시작하기 전에 실패하고 자동으로 만들지 않는다. 공개 배포용 키는 `android-release`의 별도 설정이다.

macOS 내부 빌드는 기본 ad-hoc으로 서명하고 로컬 서명과 공증 여부를 manifest에 구분해 기록한다. 공개 배포는 하지 않는다.

### macOS 로컬 공증

검토한 릴리스 태그나 커밋의 깨끗한 체크아웃에서 실행한다. `SIGNED_APP`에는 빌드 manifest의 `host-bundle` 경로가 가리키는 앱을 **복사한 경로**를 지정한다. 스테이플이 원본 번들의 manifest 해시를 깨지 않게 하려는 것이다.

```bash
export APPLE_SIGNING_IDENTITY="Developer ID Application: Name (TEAMID)"
export APPLE_KEYCHAIN_PROFILE="my-notary-profile"
LEFTCAR_HOST_SIGNING_IDENTITY="$APPLE_SIGNING_IDENTITY" bun run build host-macos-internal
zsh tools/release-macos-notarize.zsh "$SIGNED_APP" "$OUTPUT_ZIP"
```

`LEFTCAR_HOST_SIGNING_IDENTITY`를 주면 빌드가 캡처 shim을 번들링 전에 서명한다. `tools/build.host-nsh.mjs`가 도우미 실행 파일과 앱 번들을 같은 인증서로 서명한다. 빌드는 번들 안 모든 Mach-O의 팀·보안 타임스탬프·hardened runtime까지 검증한다. 공증·스테이플·Gatekeeper 평가는 `release-macos-notarize.zsh`가 따로 하고 CI와 로컬이 같은 경로를 쓴다. 스테이플은 번들 바이트를 바꾸므로 manifest의 `host-bundle` 해시는 스테이플 전 기준이다.

로컬 인증서와 `notarytool store-credentials` 프로필은 Mac에만 둔다. 공개 저장소에 개인 Mac 러너를 등록하지 않는다.

GitHub 호스팅 Release는 Apple 시크릿이 없으면 ad-hoc ZIP을 만들어 릴리스를 초안으로 남긴다. 같은 태그에서 만든 로컬 공증 ZIP으로 교체하고 전체 자산의 `SHA256SUMS.txt`를 다시 계산한다. `bun tools/release-notes.mjs .github/release-notes/install-guidance.md --macos notarized`로 설치 안내를 갱신한다. 초안에서 받은 자산을 검증하고 나서 게시한다.

호스팅 런너에서 자동 서명하려면 Apple 개인키를 GitHub에 맡겨야 한다. `tools/release-apple-secrets.zsh`가 시크릿을 등록한다.

```bash
zsh tools/release-apple-secrets.zsh --repo <owner/name> --identity "Developer ID Application: Name (TEAMID)" \
  --key <private-key.pem> --cert <certificate.pem> --ca <developer-id-ca.pem> \
  --api-key <AuthKey_KEYID.p8> --issuer <issuer-uuid> [--dry-run]
```

`--dry-run`은 `.p12`를 만들어 비대화형 서명만 검증한다. 이 옵션 없이 실행하면 Apple 시크릿을 등록한다.

빌드는 저장소 밖에 manifest와 산출물을 보관한다. 소스 해시와 패키지 안의 네이티브가 일치해도 설치·OS 권한·실기기 성능까지 확인된 것은 아니다. 비교 시험은 별도 `LEFTCAR_BENCHMARK_PROFILE`과 전용 절대 경로 `LEFTCAR_BENCHMARK_ROOT`로 한다.

## 실제 Host와 모델 테스트의 범위

실제 세션 승인·취소·정리 정책은 `apps/host-desktop/core`의 ControlServer·PairingServer와 네이티브 캡처 경로에 연결돼 있다. `crates/host-core`의 FakeCapture·FakeEncoder 경로는 모델 테스트용이다. 이 crate의 테스트 결과를 실제 ScreenCaptureKit·Windows 캡처·기기 전송의 증거로 취급하지 않는다.

Linux Host의 NVENC·NVDEC 테스트는 드라이버 런타임이 있으면 실제 하드웨어를 쓰고 없으면 건너뛴다. GPU가 있는 머신에서는 테스트를 한 번에 하나씩 돌리고 Docker나 cargo 빌드가 도는 중에는 시작하지 않는다.

## 브리지 코드젠

계약(Rust `control-contract`)을 고치면 두 명령으로 Rust 계약과 RN 모듈을 함께 갱신하고 검사한다.

```bash
bun run unikit:generate
bun run unikit:check
```

- 생성되는 TS·C++·Kotlin과 manifest는 직접 고치지 않는다. Bun hoisting 경로와 공유 Cargo 입력 검사는 앱이 소유한 Android Gradle에 있고 재생성 뒤에도 유지된다.
- RN 정적 어댑터가 바뀌는 갱신은 JS만 교체하지 않고 APK를 다시 빌드한다. Android 디렉터리에서 `./gradlew :app:assembleDebug :app:testDebugUnitTest --no-daemon`으로 C++ 링크와 JVM 검사를 함께 확인할 수 있다.

## PR 규칙

- 작은 변경 단위로 만들고 계획 문서와 연결해 요약한다.
- PR 전에 `bun run test:architecture`를 통과한다. 입력 주입이나 Kotlin shim 정책을 침범하지 않는다.
- 보안·증거가 바뀌면 `docs/EVIDENCE.md`에 반영한다.
- `docs/`에 파일을 추가하면 `docs/README.md` 인덱스에 한 줄을 더한다.
- 라이선스·저작권 머리말을 바꾸면 `LICENSE`와 매니페스트의 SPDX 정책을 맞춘다.
