
## Tauri 내장 데스크톱 뷰어 — 2026-12-06

- **실제 제어·영상·입력 경로**: R1은 Hyprland의 격리된 Host에 로컬 시험 페이지에서 실제 Tauri IPC로 페어링하고 카탈로그에서 화면을 열었다. NVDEC 영상에서 원격 테스트 카드의 다섯 색을 확인했다. 바 높이 12/30/120px 전환과 영상 숨김·복귀 후에도 창이 유지됐다. 최신 Host는 resize 후 `reconfigured`로 1140×640, 996×560(각 60fps)을 응답했다. 이는 협상된 형식이지 측정한 표시율이 아니다.
- **승인과 반납**: 시험 창의 GTK motion/button/wheel 및 `viewer_input`의 Shift down/up이 승인 후 목적지 Host의 Wayland `motion_absolute`·`button`·`axis`·`key`에 도달했다. 최신 Host의 `releaseInput` 뒤 상태는 `disabled`, 앱 종료 뒤 세션은 `[]`. 0.1.14 deb Host에는 이 명령이 없어 `command.not_found`가 정상이며 성공으로 세지 않았다. 로컬 원문: `~/.cache/leftcar-tmp/core-viewer/REPORT.ko.md`, 같은 디렉터리의 `smoke/{smoke12-packaged,smoke11-latest,latest-wayland}.log`.
- **React UI 단독**: U1은 React Doctor `100 / 100`, Host Vitest 23개 통과를 기록했다. Chromium + **mock IPC**로 허브 폭 420/920, 스트림 폭 480/1280에서 첫 실행·연결·제어 대기·실패와 복구 등 32장을 캡처했다. `~/.cache/leftcar-tmp/{viewer-doctor-final,viewer-typecheck-vitest-final,viewer-final-render}.log`. 이 캡처는 GTK E2E가 아니며 R1의 시험 페이지도 최종 React 화면이 아니다. 최종 패키지에서 두 경로를 잇는 스모크와 화면 감사는 별도다.

- **검토 후 재검증**: 구버전 0.1.14 Host가 제어 반납을 거절하면 뷰어는 캡처를 끄고 실패 이유와 재시도를 표시했다. 최신 Host에서는 `viewOnly`가 되었고 영상은 유지됐다. 창 제목과 테마도 열린 뷰어에서 바뀌었다. 로컬 원문: `~/.cache/leftcar-tmp/fix-live.DHoJK04X/{latest8,legacy8}.log`.
- **최종 Linux 내부 패키지**: `host-linux-internal-manifest.json` 검증 통과. 두 아카이브의 `usr/bin`에는 `leftcar-host-desktop`과 `leftcar-cli`만 있다. 격리된 Hyprland에서 AppImage의 실제 허브로 deb Host에 페어링했다. 열린 화면 목록을 벗어나지 않고 승인된 화면이 나타났고, 영상·제어 반납·공유 종료·재시도를 확인했다. AppImage 종료 뒤 deb Host 상태는 `sessions=[]`였다. 첫 실행은 455×490·875×505, 영상과 복구 화면은 525×395·710×440에서 확인했다. 로컬 원문과 캡처: `~/.cache/leftcar-tauri-package.CRRpq3/{smoke-isolated-final.log,native-fgf3juhl/}`.
- **창별 이벤트**: Tauri 채널을 호출한 창의 세션에만 연결하며, 뷰어에는 일반 이벤트 구독 권한을 부여하지 않는다. 세션 두 개와 구독 교체를 `viewer_events_belong_to_the_subscribed_session`으로 검사한다. `test:ui`는 현재 소스로 데스크톱 뷰어 픽스처를 다시 빌드하고 화면을 확인한다.
- **범위 밖**: 초기 통합 deb는 캡처 소켓이 없는 Xwayland에서 허브만 표시하고 Host 패널 없이 종료했다. X11 캡처·수신, 두 실제 머신 간 연결, macOS·Windows의 스트림 실행은 검증하지 않았다.

## 기존 베이스라인 결함 해소(Linux 최초 전체 녹색) — 2026-11-03

NVENC 작업(위 섹션) 이후 남았던 세 가지 기존 상태를 같은 세션에서 해소했다. 등급: E3(구현·단위) + E4(체커·테스트 실행).

- **km 테스트 리눅스 실패(km::tests::valid_peer_placement_can_confirm_after_six_hundred_milliseconds)**: 원인은 프로덕션 코드가 아니라 테스트 클라이언트 소켓의 Nagle 지연이었다 — 호스트 매니저 쪽은 `set_nodelay(true)`인 반면 테스트 소켓은 아니어서 Heartbeat 프레임이 리눅스 루프백에서 20ms 안에 도달하지 않았다(계측으로 전달 지연 실측, macOS에서는 지연 없어 미발견). 수정: 테스트 소켓에 nodelay 설정(실제 뷰어와 동일) + 고정 20ms 대기를 500ms 마감 폴링으로 교체해 상태 전이 자체를 단정. 3회 연속 통과.
- **control 테스트 리눅스 실패(failed_release_is_retried_from_status_polling)**: `virtual_display.rs`의 `call_destroy`가 macOS/비-macOS 쌍둥이 구현인데 비-macOS가 `test_destroy` 훅 검사 전에 Err를 반환해 테스트 주입 destroy가 무시됐다. 수정: 비-macOS 폴백도 `#[cfg(test)]` 훅을 macOS와 동일하게 우선 검사(프로덕션 경로 무변경).
- **아키텍처 검사 기존 위반 32건**: 커밋된 km 입력 모듈이 체커 스트리밍 규칙(네트워크는 Rust, import 화이트리스트)과 미정합이었고 km 계획 문서가 "별도 후속"으로 남겨둔 상태였다. 프로젝트의 기정 패턴(문서화된 경로 한정 예외 — StreamActivity XR 코루틴, KeyBridge 어댑터, Opus nio 선례)대로 `tools/architecture-check/ts.ts`에 km 디렉터리 한정 예외를 추가: (a) km main/test 소스의 소켓·암호·nio·Shizuku·HiddenApiBypass·org.json import, (b) km 모듈의 자체 TCP 소켓(호스트 Rust km 세션과의 고주파 채널이 설계 경계), (c) KeyBridge AIDL 바인딩 사이트로 KmKeyBridgeLease를 문서와 함께 명시. `architecture-check: TS/Kotlin rules clean` 도달, 체커 자체 테스트 3/3.
- **결과**: `cargo test -- --test-threads=1` = **400/400 전부 통과**(리눅스에서 최초), clippy -D warnings 통과, `bun run test:architecture` 통과.
- **한계**: 이번 체커 변경은 TS 측만이다 — cargo 측 미러 구현이 km을 별도 스캔한다면 후속 대조가 필요하다(현재 `bun run test:architecture`가 실행하는 것은 TS 측).

## Linux Host 내부 패키지(deb · AppImage) 산출과 실행 — 2026-12-05

사용자 요청 "리눅스도 데스크탑처럼 설치할 수 있게"에 따라 Linux Host를 deb와 AppImage로 포장하는 경로를 추가했다. 등급: E3(빌드 산출·manifest 검증) + E5 일부(같은 머신 Hyprland에서 패키지 바이너리 실행·창 표시·CLI 상태 확인). 실기기 뷰어 수용은 아니다.

- **빌드 경로**: `bun run build host-linux-internal`(`tools/build.mjs`)이 `tauri.linux.conf.json`으로 `tauri build --bundles deb,appimage --target x86_64-unknown-linux-gnu`를 돌리고 `host-linux-internal-manifest.json`을 남긴다. `doctor`에 `host-linux` 범위(pkg-config webkit2gtk-4.1·gtk+-3.0·ayatana-appindicator3-0.1·librsvg-2.0)를, `build.host-plan.mjs`에 Linux 플랜을, `release-inputs.mjs`에 `host-linux-internal` 스코프(`internal-unsigned`)를 추가했다.
- **번들러 제약 두 가지(빌드 스크립트가 흡수)**: linuxdeploy는 type-2 AppImage라 `libfuse2` 없이는 실행되지 않는다 → `APPIMAGE_EXTRACT_AND_RUN=1`. 번들 안의 `strip`이 `.relr.dyn`(SHT_RELR)을 모른다 → `NO_STRIP=1`(배포판 라이브러리는 이미 strip됨: webkit2gtk 98.8MB 동일).
- **대상 검사**: `inspectTargetArtifact`가 deb 안 `usr/bin/leftcar-host-desktop`을 `ar p` + `tar -xOf`로 꺼내 ELF 머신(62=x86_64)을 확인하고, AppImage는 런타임 ELF 헤더를 확인한다. `dpkg`가 없는 머신에서도 동작한다.
- **실측(Arch, Hyprland 0.56, bun 1.4.1(npx)·rustc 1.99.1)**:
  - `bun tools/doctor.mjs host-linux` → `OK Tauri Linux libraries ... webkit2gtk-4.1 2.54.1`
  - `bun run build host-linux-internal` → `Finished 2 bundles`: `Leftcar Host_0.1.14_amd64.deb`(4,241,296 B), `Leftcar Host_0.1.14_amd64.AppImage`(108,014,072 B). manifest `target={linux,x64,x86_64-unknown-linux-gnu}`, `signing.classification=internal-unsigned`, `releaseInputs.status=blocked`(INTERNAL_SCOPE 등 내부 스코프 차단).
  - `bun tools/release-manifest.mjs verify <manifest>` → `Manifest source hash and all current artifact hashes verified`
  - deb 데이터: `usr/bin/leftcar-cli`, `usr/bin/leftcar-host-desktop`, 아이콘, `.desktop`; `Depends: libayatana-appindicator3-1, libwebkit2gtk-4.1-0, libgtk-3-0`.
  - 실행(bwrap로 `${XDG_RUNTIME_DIR}/leftcar`와 `XDG_DATA_HOME`을 격리해 다른 개발 인스턴스 상태를 보존): deb 바이너리와 AppImage `AppRun` 모두 Hyprland에 "Leftcar Host" 창을 띄우고(`hyprctl clients`, mapped=true) `display catalog warm: 1 display(s)`, 제어 서버·mDNS·패널 파일을 남겼다. `leftcar-cli status` → `플랫폼 linux / LAN IP 192.168.0.7 / 제어 포트 <port> / 세션 없음`.
- **CI·릴리스**: `ci.yml` `linux-host` 잡(ubuntu: Tauri Linux 라이브러리 설치 → Host crate `cargo test`/`clippy`). 패키지 빌드는 `release.yml` `build-linux` 잡이 한다 — 0.1.15 배포 준비 커밋(d9e2c22)의 영역별 검증 구조(설치 파일은 Release 워크플로에서만)에 맞춰 리베이스했다. `release.yml` `build-linux` 잡은 태그마다 패키지를 만들고, `publish`는 저장소 변수 `LEFTCAR_RELEASE_LINUX=true`일 때만 공개 자산에 포함한다(실뷰어 수용 전 공개 안정판 아님).
- **한계**: 미서명. GNOME(Mutter)·X11 미지원. 소프트웨어 폴백용 `openh264`는 deb 의존성에 없다(배포판별 패키지명이 다름). deb `Description`이 `(none)`이다(tauri.conf.json에 해당 키 없음). 이 머신의 시스템 bun이 1.4.1 핀과 달라(1.4.3) `npx bun@1.4.1`로 진입했다 — 환경 문제이며 저장소 변경은 아니다. CI 실행은 푸시 후 확인해야 한다.
