# 구현 증거

날짜별 실측·검증 기록이다. 최신 항목이 위에 온다. 각 항목의 등급은 [검증 수준](README.md#검증-수준)(E0–E7)을 따른다. `~/.cache/...` 같은 로컬 경로는 작성한 머신에만 있고 저장소에 없다. 2026-09-16 기록이 가리키는 텍스트 증거 파일은 개인 정보를 가려 [evidence/](evidence/README.md)에 두었다.

## 스트림 랩(내부 테스트 환경)과 1080p60 내부 기준선 — 2027-01-02

기기 없이 한 머신 안에서 Linux Host → Android Viewer 스트림을 돌리는 `tools/stream-lab`을 추가하고 1080p60 기준선을 수집했다. 등급: E4(에뮬레이터)와 Host 실제 하드웨어 경로.

- **구성**: 격리 Sway 작업 공간(`tools/linux-workspace.sh`, sway는 root 없이 랩 디렉터리에 푼 것), 테스트 클립, `leftcar-hostd` release, 에뮬레이터(`leftcar-perf`)의 실제 Viewer APK. `lab.sh up` 한 번에 페어링과 화면 열기까지 된다. Host 식별 키가 바뀐 경우(새 작업 공간 상태)와 예전 상태로 돌아온 경우 둘 다 자동 페어링을 확인했다.
- **기준선**: 180초 × 5회. 5라운드 모두 세션 유지(표본 900/900, 오류 0), AU 46,558개. Host fps p50 54(A구간)·52(B구간)이고 viewer fps는 같다. 와이어 약 21Mbps. 프레임당 p50은 캡처 3.0ms + 변환·인코딩 5.9ms + 배출 6.1ms다. 라운드 1·4에 프레임 갭이 1건씩 있었다. 기록: [연구 문서](research/2027-01-02-stream-lab-1080p60-baseline.md).
- **검증**: `bash -n`, `py_compile`, Vitest 91개 파일 1,096개, 구조 검사(TS·Kotlin) 통과. 새 랩 디렉터리에서의 냉간 시작과 랩 종료·재시작을 실행해 확인했다.
- **독립 리뷰**: 하위 티어 리뷰어(DeepSeek)가 두 차례 봤다. 첫 차례 지적 12건 중 10건을 고치고, 1건(코드 입력 상자 선택자)은 재현되지 않아 대안 선택자만 더했고, 1건(시스템 안내 버블 탭)은 기각했다. 둘째 차례는 수정분을 확인하고 4건을 더 찾았고 모두 고쳤다. 마지막 4건의 수정은 독립 재확인 없이 실주행(`up`→`run`→`down`, 수집 중 SIGTERM, 무관한 PID가 적힌 PID 파일)으로만 검증했다.
- **돌리지 않은 것**: Galaxy XR 실기기, 실제 Hyprland 화면 캡처, HEVC·다중 창·손실 주입, 원격 CI.

## Linux 미디어 복구·적응·HEVC와 Linux 작업 공간 커밋 검증 — 2026-12-10

작업 트리에 며칠 남아 있던 Linux 미디어 경로 변경과 Linux 작업 공간 런처, 사이트 갱신을 커밋하며 합친 상태 그대로 검증했다. 등급: E1–E3.

- **JS**: 타입 검사 통과. Vitest 89개 파일 1,079개, 계약 4개, 구조 검사(TS·Kotlin) 통과. React Doctor 100/100. UI 회귀 스위트 전부 통과.
- **사이트**: `tsc --noEmit`과 `vite build` 통과. 1280과 390 너비에서 페이지를 띄워 오류 없이 그려지는지 확인했다.
- **Rust(Linux)**: fmt와 clippy(`-D warnings`) 통과. 워크스페이스 테스트 723개, Host crate 508개 통과. GPU 라이브러리를 가린 상태라 NVENC·NVDEC 하드웨어 테스트는 건너뛰었다.
- **다른 대상**: Host crate의 Windows 대상 clippy(`cargo xwin`) 통과. `viewer-decoder`와 `android-viewer`의 aarch64-linux-android 대상 `cargo check` 통과.
- **커밋 전에 고친 것**: rustfmt와 clippy에 걸리던 `wayland.rs`의 불필요한 borrow, `leftcar-cli`에서 빠져 있던 `session stop` 구문 분석, Windows에서 연결되지 않은 모듈의 dead-code, 사이트 설치 파일 섹션의 빈 목록과 왼쪽 여백.
- **돌리지 않은 것**: APK 링크와 Android JVM 테스트, macOS 빌드, 실기기 영상 연결, 이 커밋들의 원격 CI.

## 릴리스 줄기 통합 검증 — 2026-12-09

main과 v0.1.16을 낸 줄기(`feat/viewer-window-controls`)를 30e020e로 합치고 격리 워크트리에서 검증했다. 등급: E1–E3.

- **JS**: `bun install --frozen-lockfile`, `bun run typecheck` 통과. Vitest 89개 파일 1,078개, 계약 테스트 4개 통과. React Doctor 100/100. `bun run test:architecture`는 "TS/Kotlin rules clean".
- **UI 회귀**: `bun run test:ui`의 모든 스위트 통과. Host 화면 검사는 뷰어가 항상 앱에 내장된 구조에 맞춰 다시 썼다.
- **Rust**: `cargo fmt --check`(워크스페이스와 Host crate), `cargo run -p architecture-check --locked`(위반 0건), `cargo test --workspace --locked`(720개), Host crate `cargo test --locked`(480개), `cargo clippy --all-targets --locked -- -D warnings` 통과.
- **하드웨어 테스트는 돌리지 않았다**: NVENC·NVDEC 테스트는 드라이버 런타임이 있으면 실제 GPU를 쓴다. 라이브 데스크톱과 드라이버를 공유하므로 bwrap으로 `libcuda.so.1`·`libnvcuvid.so.1`·`libnvidia-encode.so.1`을 가린 상태에서 돌려 건너뛰게 했다. CI의 GPU 없는 러너와 같은 조건이다.
- **재생성**: `bun run unikit:generate` 뒤 diff 없음. `desktop-file-validate apps/host-desktop/src-tauri/leftcar.desktop` 통과.
- **돌리지 않은 것**: Android JVM 테스트, 30e020e의 원격 CI, 실기기 영상 연결.

## Tauri 내장 데스크톱 뷰어 — 2026-12-06

등급: 같은 머신의 격리된 Host에 대한 E6일부와 mock IPC UI 검사.

- **실제 제어·영상·입력**: Hyprland의 격리된 Host에 로컬 시험 페이지에서 실제 Tauri IPC로 페어링하고 카탈로그에서 화면을 열었다. NVDEC 영상에서 원격 테스트 카드의 다섯 색을 확인했다. 컨트롤 바 높이를 12·30·120px로 바꾸고 영상을 숨겼다 되돌려도 창이 유지됐다. resize 뒤 Host가 `reconfigured`로 1140×640, 996×560(각 60fps)을 응답했다. 이는 협상된 형식이고 측정한 표시율이 아니다.
- **승인과 반납**: 시험 창의 GTK motion·button·wheel과 `viewer_input`의 Shift down/up이 승인 뒤 목적지 Host의 Wayland `motion_absolute`·`button`·`axis`·`key`에 도달했다. 최신 Host에서 `releaseInput` 뒤 상태는 `disabled`, 앱 종료 뒤 세션은 `[]`였다. 0.1.14 deb Host에는 이 명령이 없어 `command.not_found`를 돌려줬고 성공으로 세지 않았다. 원문: `~/.cache/leftcar-tmp/core-viewer/REPORT.ko.md`, 같은 디렉터리의 `smoke/{smoke12-packaged,smoke11-latest,latest-wayland}.log`.
- **React UI 단독**: React Doctor 100/100, Host Vitest 23개 통과. Chromium과 mock IPC로 허브 폭 420·920, 스트림 폭 480·1280에서 첫 실행·연결·제어 대기·실패와 복구 화면 32장을 캡처했다. 로그: `~/.cache/leftcar-tmp/{viewer-doctor-final,viewer-typecheck-vitest-final,viewer-final-render}.log`. 이 캡처는 GTK E2E가 아니고 시험 페이지도 최종 React 화면이 아니다.
- **검토 뒤 재검증**: 0.1.14 Host가 제어 반납을 거절하면 뷰어가 캡처를 끄고 실패 이유와 재시도를 표시했다. 최신 Host에서는 `viewOnly`가 되고 영상은 유지됐다. 창 제목과 테마도 열린 뷰어에서 바뀌었다. 로그: `~/.cache/leftcar-tmp/fix-live.DHoJK04X/{latest8,legacy8}.log`.
- **최종 Linux 내부 패키지**: `host-linux-internal-manifest.json` 검증 통과. 두 아카이브의 `usr/bin`에는 `leftcar-host-desktop`과 `leftcar-cli`만 있다. 격리된 Hyprland에서 AppImage의 실제 허브로 deb Host에 페어링했다. 열린 화면 목록을 벗어나지 않고 승인된 화면이 나타났고 영상·제어 반납·공유 종료·재시도를 확인했다. AppImage 종료 뒤 deb Host 상태는 `sessions=[]`였다. 첫 실행 창은 455×490·875×505, 영상과 복구 화면은 525×395·710×440에서 확인했다. 로그와 캡처: `~/.cache/leftcar-tauri-package.CRRpq3/{smoke-isolated-final.log,native-fgf3juhl/}`.
- **창별 이벤트**: Tauri 채널을 호출한 창의 세션에만 이벤트를 연결하고 뷰어에는 일반 이벤트 구독 권한을 주지 않는다. 세션 두 개와 구독 교체를 `viewer_events_belong_to_the_subscribed_session`으로 검사한다. `test:ui`는 현재 소스로 데스크톱 뷰어 픽스처를 다시 빌드해 확인한다.
- **범위 밖**: 초기 통합 deb는 캡처 소켓이 없는 Xwayland에서 허브만 표시하고 Host 패널 없이 종료했다. X11 캡처·수신, 두 실제 머신 간 연결, macOS·Windows의 스트림 실행은 검증하지 않았다.

## Linux Host 내부 패키지(deb · AppImage) 산출과 실행 — 2026-12-05

"리눅스도 데스크톱처럼 설치할 수 있게"라는 요청으로 Linux Host를 deb과 AppImage로 포장하는 경로를 추가했다. 등급: E3(빌드 산출과 manifest 검증)와 E5일부(같은 머신의 Hyprland에서 패키지 바이너리 실행·창 표시·CLI 상태 확인). 실기기 뷰어 수용은 아니다.

- **빌드 경로**: `bun run build host-linux-internal`(`tools/build.mjs`)가 `tauri.linux.conf.json`으로 `tauri build --bundles deb,appimage --target x86_64-unknown-linux-gnu`를 돌리고 `host-linux-internal-manifest.json`을 남긴다. `doctor`에 `host-linux` 범위(pkg-config webkit2gtk-4.1·gtk+-3.0·ayatana-appindicator3-0.1·librsvg-2.0)를, `build.host-plan.mjs`에 Linux 계획을, `release-inputs.mjs`에 `host-linux-internal` 범위(`internal-unsigned`)를 더했다.
- **번들러 제약 두 가지**: linuxdeploy는 type-2 AppImage라 `libfuse2` 없이는 실행되지 않는다. 빌드 스크립트가 `APPIMAGE_EXTRACT_AND_RUN=1`을 넣는다. 번들 안의 `strip`이 `.relr.dyn`(SHT_RELR)을 모른다. `NO_STRIP=1`로 건너뛴다(배포판 라이브러리는 이미 strip됐다. webkit2gtk 98.8MB 동일).
- **대상 검사**: `inspectTargetArtifact`가 deb 안 `usr/bin/leftcar-host-desktop`을 `ar p`과 `tar -xOf`로 꺼내 ELF 머신(62=x86_64)을 확인하고 AppImage는 런타임 ELF 헤더를 확인한다. `dpkg`가 없어도 동작한다.
- **실측**(Arch, Hyprland 0.56, bun 1.4.1, rustc 1.99.1):
  - `bun tools/doctor.mjs host-linux`가 `OK Tauri Linux libraries ... webkit2gtk-4.1 2.54.1`을 출력했다.
  - `bun run build host-linux-internal`이 `Finished 2 bundles`를 출력했다. `Leftcar Host_0.1.14_amd64.deb`(4,241,296 B), `Leftcar Host_0.1.14_amd64.AppImage`(108,014,072 B). manifest는 `target={linux,x64,x86_64-unknown-linux-gnu}`, `signing.classification=internal-unsigned`, `releaseInputs.status=blocked`(내부 범위 차단).
  - `bun tools/release-manifest.mjs verify <manifest>`가 `Manifest source hash and all current artifact hashes verified`를 출력했다.
  - deb 데이터: `usr/bin/leftcar-cli`, `usr/bin/leftcar-host-desktop`, 아이콘, `.desktop`. `Depends: libayatana-appindicator3-1, libwebkit2gtk-4.1-0, libgtk-3-0`.
  - 실행: bwrap로 `${XDG_RUNTIME_DIR}/leftcar`와 `XDG_DATA_HOME`을 격리해 다른 개발 인스턴스 상태를 지켰다. deb 바이너리와 AppImage `AppRun` 모두 Hyprland에 "Leftcar Host" 창을 띄웠고(`hyprctl clients`, mapped=true) `display catalog warm: 1 display(s)`를 남기며 제어 서버·mDNS·패널 파일을 만들었다. `leftcar-cli status`는 플랫폼 linux, LAN IP 192.168.0.7, 제어 포트, 세션 없음을 보였다.
- **CI·릴리스**: `ci.yml`의 `linux-host` 잡(ubuntu)이 Tauri Linux 라이브러리를 설치하고 Host crate `cargo test`와 `clippy`를 돌린다. 패키지는 `release.yml`의 `build-linux` 잡이 태그마다 만든다. `publish`는 저장소 변수 `LEFTCAR_RELEASE_LINUX=true`일 때만 공개 자산에 포함한다.
- **한계**: 미서명. GNOME(Mutter)·X11 미지원. 소프트웨어 폴백용 `openh264`는 deb 의존성에 없다(배포판마다 패키지명이 다르다). deb `Description`이 `(none)`이다(`tauri.conf.json`에 해당 키가 없다). 당시 머신의 시스템 bun이 1.4.1 핀과 달라(1.4.3) `npx bun@1.4.1`로 진입했다.

## 기존 베이스라인 결함 해소(Linux 최초 전체 녹색) — 2026-11-03

NVENC 작업 뒤에 남았던 세 가지 기존 상태를 같은 세션에서 해소했다. 등급: E3(구현·단위)와 E4(검사 실행).

- **km 테스트의 Linux 실패**(`km::tests::valid_peer_placement_can_confirm_after_six_hundred_milliseconds`): 원인은 프로덕션 코드가 아니라 테스트 클라이언트 소켓의 Nagle 지연이었다. 호스트 매니저 쪽은 `set_nodelay(true)`였지만 테스트 소켓은 아니어서 Heartbeat 프레임이 Linux 루프백에서 20ms 안에 닿지 않았다(계측으로 전달 지연을 실측. macOS에서는 지연이 없어 발견되지 않았다). 테스트 소켓에 nodelay를 설정하고 고정 20ms 대기를 500ms 마감 폴링으로 바꿔 상태 전이 자체를 단정했다. 3회 연속 통과.
- **control 테스트의 Linux 실패**(`failed_release_is_retried_from_status_polling`): `virtual_display.rs`의 `call_destroy`는 macOS와 비-macOS 두 구현이 있다. 비-macOS 쪽이 `test_destroy` 훅을 확인하기 전에 Err를 돌려줘서 테스트가 주입한 destroy가 무시됐다. 비-macOS 폴백도 `#[cfg(test)]` 훅을 macOS와 같이 먼저 검사하도록 고쳤다. 프로덕션 경로는 바꾸지 않았다.
- **구조 검사 위반 32건**: 커밋된 km 입력 모듈이 검사기의 스트리밍 규칙(네트워크는 Rust, import 허용목록)과 맞지 않았다. 기존 관례(문서화된 경로 한정 예외: StreamActivity XR 코루틴, KeyBridge 어댑터, Opus nio)대로 `tools/architecture-check/ts.ts`에 km 디렉터리 한정 예외를 추가하고 문서에 근거를 적었다. 예외는 세 가지다.
  - km main·test 소스의 소켓·암호·nio·Shizuku·HiddenApiBypass·`org.json` import.
  - km 모듈의 자체 TCP 소켓. Host Rust km 세션과의 고주파 채널이 설계 경계다.
  - KeyBridge AIDL 바인딩 사이트로의 `KmKeyBridgeLease`. `architecture-check: TS/Kotlin rules clean`에 도달했고 검사기 자체 테스트는 3/3이다.
- **결과**: `cargo test -- --test-threads=1` 400/400 통과(Linux에서 처음), clippy `-D warnings` 통과, `bun run test:architecture` 통과.
- **한계**: 이번 변경은 TS 쪽 검사기만이다. cargo 쪽 검사기가 km을 따로 훑는다면 뒤에 대조가 필요하다.
