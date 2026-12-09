# 로컬 커밋 제안

이번 후속 작업에서 추가한 변경만 4개 커밋으로 분리한다. 기존 작업 트리의 다른 변경은 보존한다. 아직 커밋하지 않았고 push와 PR 생성은 포함하지 않는다.

## 1. `fix(host): 정상 종료 후 기존 기기 승인 유지`

Cargo.toml은 tokio signal 추가 부분만 포함. 기존 keymap 의존성 변경은 제외.

- [apps/host-desktop/src-tauri/Cargo.toml](~/dev/ll3/leftcar/apps/host-desktop/src-tauri/Cargo.toml)
- [apps/host-desktop/src-tauri/src/lib.rs](~/dev/ll3/leftcar/apps/host-desktop/src-tauri/src/lib.rs)
- [apps/host-desktop/src/PairingPanel.tsx](~/dev/ll3/leftcar/apps/host-desktop/src/PairingPanel.tsx)
- [apps/host-desktop/src/SourceGrantEditor.tsx](~/dev/ll3/leftcar/apps/host-desktop/src/SourceGrantEditor.tsx)

## 2. `fix(transport): Tailscale MTU에 맞춘 영상 패킷 분할`

SplitTransport는 패킷 폭 계산 부분만, 빌드 스크립트는 udp-packet-size-test 분기만 포함. 이전 입력 언어 및 계측 변경은 제외.

- [native/macos-capture-shim/Sources/Transport/UdpPacingPolicy.swift](~/dev/ll3/leftcar/native/macos-capture-shim/Sources/Transport/UdpPacingPolicy.swift)
- [native/macos-capture-shim/Sources/Transport/CaptureSession+SplitTransport.swift](~/dev/ll3/leftcar/native/macos-capture-shim/Sources/Transport/CaptureSession+SplitTransport.swift)
- [native/macos-capture-shim/Sources/Transport/CaptureSession+UdpPacket.swift](~/dev/ll3/leftcar/native/macos-capture-shim/Sources/Transport/CaptureSession+UdpPacket.swift)
- [native/macos-capture-shim/Tests/UdpPacketSizeTests.swift](~/dev/ll3/leftcar/native/macos-capture-shim/Tests/UdpPacketSizeTests.swift)
- [tools/build-macos-capture-shim.zsh](~/dev/ll3/leftcar/tools/build-macos-capture-shim.zsh)

## 3. `fix(viewer): 화면 전환 중 원격 연결 유지`

StreamActivity는 connectionOwner와 onStart/onDestroy의 서비스 소유권 부분만 포함. 이전 IME·입력·split 복귀 변경은 제외.

- [apps/viewer-expo/android/app/src/main/AndroidManifest.xml](~/dev/ll3/leftcar/apps/viewer-expo/android/app/src/main/AndroidManifest.xml)
- [apps/viewer-expo/android/app/src/main/java/dev/leftcar/viewer/stream/StreamActivity.kt](~/dev/ll3/leftcar/apps/viewer-expo/android/app/src/main/java/dev/leftcar/viewer/stream/StreamActivity.kt)
- [apps/viewer-expo/android/app/src/main/java/dev/leftcar/viewer/stream/StreamConnectionService.kt](~/dev/ll3/leftcar/apps/viewer-expo/android/app/src/main/java/dev/leftcar/viewer/stream/StreamConnectionService.kt)
- [apps/viewer-expo/android/app/src/main/res/drawable/ic_stream_connection.xml](~/dev/ll3/leftcar/apps/viewer-expo/android/app/src/main/res/drawable/ic_stream_connection.xml)
- [apps/viewer-expo/android/app/src/main/res/values/strings.xml](~/dev/ll3/leftcar/apps/viewer-expo/android/app/src/main/res/values/strings.xml)
- [apps/viewer-expo/android/app/src/main/res/values-ko/strings.xml](~/dev/ll3/leftcar/apps/viewer-expo/android/app/src/main/res/values-ko/strings.xml)
- [apps/viewer-expo/android/app/src/test/java/dev/leftcar/viewer/stream/StreamConnectionLifecycleTest.kt](~/dev/ll3/leftcar/apps/viewer-expo/android/app/src/test/java/dev/leftcar/viewer/stream/StreamConnectionLifecycleTest.kt)

## 4. `docs(validation): 실기 측정 결과와 검증 범위 정리`

설치본별 측정·실패·제한과 선택별 장단점 기록. APK·화면 캡처·원시 JSON은 로컬 artifacts에 보관.

- [docs/2026-09-16-adb-acceptance-followup.md](~/dev/ll3/leftcar/docs/2026-09-16-adb-acceptance-followup.md)

## 검증

- Host Rust 229개, 관련 TypeScript 28개, 패킷 조립·암호화/FEC 60개 검사 통과.
- Android 136개, 전체 typecheck, React Doctor 100/100, 빌드 통과.
- 정상 재시작 승인 유지·1440p 앱 이탈 복귀·메인/영상 창 분리·마지막 창 서비스 정리 실기 통과.
- 최신 1440p 고동작 성능 FAIL. 한·영 물리 입력·4K 복귀·외부 WAN은 미검증.
