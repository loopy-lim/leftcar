# Leftcar Host Desktop에 UniKit Engine(`unikit-skia`) 적용 기록 (2027-01-02)

작성일은 2027-01-02이다. 대상은 `apps/host-desktop`의 Linux x64 `unikit-skia` 전환 경로와 엔진 저장소 `/home/loopy/dev/ll3/unikit-desktop`(`@unikit-bridge/engine@0.1.0-alpha.0`)이다. 엔진은 Linux x64에서 `RN 0.89.1 + Hermes + Fabric + Yoga + Rustra + Skia`를 단일 프로세스로 실행한다.

## 1. 적용한 것

### A. UniKit Engine 기능 확장 (`/home/loopy/dev/ll3/unikit-desktop`)

1. 비동기 Rustra 호출과 이벤트 푸시 (`src/portable-bundle.mjs`)
   - `UnikitJSIBridge.cpp`에 이미 있던 `invokeTypedAsync`, `invokeCancel`, `onEvent`, `offEvent`, `drainEvents`를 외부 Rustra 플러그인 어댑터에 노출했다. 어댑터는 2번째 `bridge` 인자(`{ invoke, invokeAsync, cancel, on, off, drainEvents }`)와 `invoke.async` 속성으로 받는다. 인자 1개짜리 동기 어댑터는 그대로 동작한다.
2. 외부 네이티브 RGBA 라이브 표면 (`runtime/portable/core/src/surface.rs`, `linux-skia.h`, `linux-skia.cpp`, `scene.cpp`, `compositor.h`, `compositor.cpp`)
   - `unikit_surface_publish_rgba`와 `unikit_surface_remove` C-ABI, 스레드 안전 표면 레지스트리(최대 16개, `8192×8192`, 16M 픽셀 상한)를 추가했다. `<Image source={{ uri: "unikit-surface://<name>" }} />`가 `SkImage`를 Base64, JSON, JS 스레드를 거치지 않고 합성한다.
   - `Compositor::preroll`에 표면 리비전 기반 부분 손상(dirty rect) 추적을 추가했다. 영상 프레임이 바뀌면 해당 영역만 다시 합성하고, `LayerCache`는 라이브 표면을 고정 캐시하지 않는다.
3. 네이티브 데스크톱 창 제어 (`runtime/rust/skia-window/src/window.rs`, `linux-skia.h`, `linux-skia.cpp`, `init.js`)
   - `NativeModules.UnikitWindow`(`setTitle`, `setFullscreen`, `setAlwaysOnTop`, `setDecorated`, `setVisible`, `setSize`, `focus`)과 기동 옵션 `UNIKIT_WINDOW_{TITLE,ALWAYS_ON_TOP,DECORATED,FULLSCREEN}`을 추가했다.
4. 교차 플랫폼 `--rustra-plugin` 메타데이터 (`src/rustra-plugins.mjs`, `src/rust-package.mjs`, `test/clay-rustra-plugins.test.mjs`)
   - `rustraPlugins()`와 `generateRustraCrate()`가 플랫폼 태그를 `p.platform`과 `p.arch`(`process.arch`)로 정한다(`linux-x64`, `darwin-arm64`, `darwin-x64`, `win32-x64`). `macosFrameworks`와 `windowsLibraries` 검증, 매니페스트 출력을 추가했다. CLI `--rustra-plugin` 실행 경로와 macOS/Windows 호스트 빌드 스크립트 연결은 실기기 검증 전까지 Linux 전용이다.
5. Linux `.run` 인스톨러의 사이드카 실행 파일 (`src/linux-installer/install.py`, `test/linux-installer.test.mjs`)
   - `runtime.json`의 검증된 `executables` 목록에 있는 `leftcar-hostd`와 `leftcar-cli`가 설치 후에도 `0o700` 실행 권한을 유지한다.

### B. Leftcar Host Desktop(`apps/host-desktop`) 기능 이관과 Linux 패키징

- UniKit Engine 런타임 패키지 `apps/host-desktop/unikit/`는 RN 0.89.1, React 19.3.0, Metro 0.88.2를 다른 앱과 격리한 패키지이다(`disableHierarchicalLookup: true`). `tools/unikit-host.mjs`가 미설치 상태에서 `bun install --frozen-lockfile`을 실행한다.
- Rustra 네이티브 플러그인 `apps/host-desktop/unikit-bridge/`는 `scope: "app"` 플러그인(`leftcar-host-unikit`, `NativeModules.LeftcarHostBridge`)이다. 호스트·뷰어 명령 대부분은 `bridge.invokeAsync`로 비동기 실행한다. 동기 `invoke` 명령은 `viewerPairState`, `cancelViewerPair`, `closeViewerStream`, `viewerStreamState`, `setViewerControl`, `sendViewerInput`, `leftcarTrayTakeActions`, `leftcarQuit`이다. 종료 명령은 트레이 해제와 `leftcar-hostd` 정리를 마치고 프로세스를 끝낸다. 단일 TCP 연결로 세션, 승인, 기기, 소스, 파일 공유 큐를 묶어 호스트 스냅샷을 읽는다. `src/hostd.rs`가 `leftcar-hostd`를 자동으로 기동하고 종료하며, 조기 종료 시 stderr를 캡처하고 15초간 재기동을 쉰다. `src/qr.rs`가 QR 행렬을 네이티브로 만든다. `src/tray.rs`가 Linux에서 StatusNotifierItem(ksni 0.4)을 등록한다. 트레이 아이콘은 내장 64px PNG에 공유 중 점을 합성하고, 툴팁과 메뉴(화면 공유 관리, 연결 코드 만들기…, 모든 공유 중지, Leftcar Host 종료)를 상태에 맞춰 바꾼다. 메뉴 클릭과 활성화는 플러그인 큐에 쌓아 `leftcarTrayTakeActions` 폴링으로 UI에 전달한다. 화면 공유 관리와 연결 코드 만들기는 창을 표시하고 각각 호스트 탭과 페어링 탭으로 이동하며, 열린 뷰어 스트림은 닫는다. 모든 공유 중지는 열린 세션 정지를 모두 기다린 뒤 스냅샷을 다시 읽는다. 뷰어 저장소는 `O_NOFOLLOW`와 디렉터리 `fsync`로 쓴다. `viewer-discovery`로 mDNS 주변 검색을 하고, `viewer-desktop`으로 6자리 페어링, 카탈로그, 실시간 스트림 디코드(`yuv420_to_rgba` 결과를 `unikit_surface_publish_rgba`로 게시), 입력 전달을 한다(`src/viewer.rs`).
- RN 데스크톱 UI `apps/host-desktop/src/native/`는 폭 800pt 이상에서는 사이드바(주소 복사 포함), 미만에서는 2줄 헤더를 쓴다. 호스트 대시보드(세션 화질 상한 조절, 접이식 진단, 파일 공유 큐, 오프라인 복구), 페어링(상단 승인 우선, 스캔 가능한 네이티브 Skia QR과 6자리 코드, 카운트다운, 코드 복사, 화면 허용과 삭제), 뷰어 허브(mDNS 주변 검색, 6자리 페어링, 원격 디스플레이 목록), 풀블리드 네이티브 Skia 뷰어 스트림(`ViewerStreamView.tsx`, `unikit-surface://`, 조작 요청과 승인 대기, 전체화면과 항상 위), 설정(보안과 프라이버시, 실험 기능, 언어와 테마)을 담는다. 승인 대기와 인라인 공유 종료 배너는 어느 탭과 스트림 화면에서도 유지한다. 트레이 스냅샷은 호스트 스냅샷을 읽을 때와 실패할 때, 언어를 바꿀 때, 첫 마운트에서 갱신하고 250ms 간격으로 트레이 동작을 처리한다.
- 빌드, 패키징, 스모크 도구인 `tools/unikit-host.mjs`와 `tools/unikit-host-smoke.py`는 `host:unikit:{doctor,dev,build,run,package}`를 제공한다. `package`는 `unikit package` 결과물에 `leftcar-hostd`와 `leftcar-cli`를 함께 넣고 `.run` 인스톨러를 만든다. 스모크는 Xvfb에서 5개 뷰포트와 트레이 2개 시나리오를 띄운다. 활성 넓음은 탭, QR 생성, 언어 전환을 클릭한 뒤 창을 닫고, 창을 닫기 직전의 명령 로그와 닫은 뒤 로그를 비교해 연결 코드 오퍼의 수명을 검증한다. 트레이 시나리오는 격리된 `dbus-daemon`과 `tools/unikit-host-smoke-watcher.py`의 모의 `org.kde.StatusNotifierWatcher`로 트레이 등록, 툴팁과 아이콘, 메뉴 클릭, 활성화, 종료를 D-Bus에서 직접 확인한다. `tools/ui-regression/unikit-host.{jsx,cjs}`는 react-native-web과 headless Chromium으로 실제 `UnikitDesktopApp`를 띄워 38개 시나리오를 검사한다.

## 2. 검증 결과

### Leftcar 저장소

- `React Doctor`는 100 / 100이다 (258 files, 0 issues).
- `bun run typecheck`는 exit 0이다 (`check:ui-theme`, `check:react-runtime`, `tsc -b`, `viewer-expo`, `host-desktop`, `relay-cloudflare`).
- `bun run test`는 91개 파일의 1,099개 테스트를 통과했다.
- `bun run test:contract`는 4/4, `bun run test:architecture`는 clean, `bun run test:ui`는 18개 스위트를 통과했다. 이번에 추가한 `unikit-host.cjs`는 38/38이다. 검사 항목은 언어 전환, 만료 코드 재발급, 진행 중 페어링 요청의 언마운트 취소와 폴링 중단, 허브 전체에서 채운 primary 버튼 하나, 두 번째 카탈로그를 열 때 이전 카탈로그 대체, 새 페어링이 이전 시도 대체, 컴퓨터 잊기와 카탈로그·검사 결과·오류 정리와 primary 해제, 잊은 컴퓨터의 늦은 카탈로그 응답 무시, 잊은 컴퓨터의 진행 중 페어링 취소, 다중 화면 카탈로그의 primary 버튼 하나와 컴퓨터 전환, 주소 미잘림, 오버레이 좌표, 스트림 실패 상태와 실패 시 조작 요청 차단, 조작 중 입력 바를 열어도 primary 버튼 하나, 치명적 unauthorized 사유 노출, 재연결 성공과 실패, 오프라인 사유 표시, 조작 승인 대기와 거절, 트레이 상태·동작 7건이다.
- `apps/host-desktop/unikit-bridge/Cargo.toml`의 `cargo test`는 19/19(라이브러리 18, 트레이 통합 1), `cargo clippy --all-targets -- -D warnings`는 0 warning, `cargo fmt --check`는 exit 0이다. 라이브러리 테스트는 모든 `leftcar_*` 명령이 `register_commands`에 들어 있는지 스키마로 확인하고, 트레이 통합 테스트는 개인 `dbus-daemon`과 모의 `StatusNotifierWatcher`로 등록, 아이콘 픽셀, 툴팁, 메뉴, 클릭 동작 순서, 활성화, 공유 종료 뒤 유휴 갱신을 확인한다.
- `bun run host:unikit:build`는 `leftcar-host-unikit`와 `unikit-skia`를 링크하고 Metro Hermes 번들을 만들었다.
- `tools/unikit-host-smoke.py`(Xvfb 실렌더)는 7개 실행 모두 `exitCode: 0`이었다. 활성 넓음(`1120×760`)은 호스트, 페어링, QR 생성, 뷰어, 설정 탭을 클릭하고 EN으로 전환한 뒤 페어링 탭으로 돌아온다. 창을 닫기 전에 18종 패널 명령을 주고받았고, `begin_pairing` 1회, `cancel_pairing` 0회, 코드 카운트다운이 이어졌다. 창을 닫을 때 `cancel_pairing`이 정확히 1회 발생한다. 트레이 정지 시나리오(`1120×760`, 격리 D-Bus)는 처음에 "공유 중 · 화면 1개" 툴팁과 공유 점이 찍힌 아이콘, 정지 항목이 있는 메뉴를 확인한다. "모든 공유 중지" 클릭이 패널의 `force_stop_session`을 호출한 뒤 툴팁은 대기 중인 연결 요청 1건을 알리고 메뉴에서 정지 항목이 사라진다. 트레이 종료 시나리오는 공유 중 상태를 확인한 뒤 활성화와 "Leftcar Host 종료" 클릭으로 프로세스가 exit 0으로 끝난다. 나머지 뷰포트는 활성 좁음(`560×780`), 첫 실행 넓음과 좁음, 오프라인(`960×680`)이다. 스크린샷은 이전 육안 확인과 같은 UI이며, 이번 실행에서는 생성과 크기를 확인했다.
- `bun run host:unikit:package -- --force --output <dir> --installer <file.run>`은 `unikit-skia`, `leftcar-hostd`, `leftcar-cli`, `start`, `runtime.json`을 담은 패키지와 `.run` 인스톨러(모드 `0700`)를 만들었다. 격리한 `XDG_DATA_HOME`에 설치하면 사이드카 실행 파일이 `0700`을 유지하고, `--uninstall` 뒤 남는 파일은 0개다.

### UniKit Engine 저장소 (`/home/loopy/dev/ll3/unikit-desktop`, 커밋 `a8db529` 기준)

- `bun run test`는 240 pass / 0 fail / 10 skip이다 (`darwin-arm64`/`win32-x64` 플러그인 메타데이터와 `linux-installer` executables 테스트 포함).
- `cargo test --locked --manifest-path runtime/rust/Cargo.toml --workspace`는 103 passed / 0 failed다 (테스트 바이너리 11개와 doctest).
- `cargo check --locked --manifest-path runtime/rust/Cargo.toml --workspace --all-features`는 통과했다. 경고 1건(`unikit-skia-window`의 미사용 `ImageFetch::get`)은 엔진 저장소에 이미 있던 것이다.
- `runtime/portable/build-skia-linux.sh`와 `test:skia:plugins`는 이번 재검증에서 실행하지 않았다. `host:unikit:build`와 `host:unikit:package`는 `a8db529`의 캐시된 엔진 산출물(플러그인 키 `7551a074…`)로 링크를 마쳤고, Xvfb 실렌더 스모크와 `.run` 설치·제거로 확인했다. 엔진 저장소는 이번 후속 수정에서 변경하지 않았다.

## 3. 해소된 격차와 남은 한계

### 해소된 격차

- Rustra 플러그인이 비동기 호출(`invokeAsync`)과 이벤트 푸시를 쓴다. JS 스레드가 TCP와 mDNS 응답을 기다리며 멈추지 않는다.
- 외부 네이티브 RGBA 라이브 표면(`unikit-surface://`)과 증분 Compositor 손상 추적으로 데스크톱 뷰어 스트림을 WebView나 Base64 없이 합성한다.
- 네이티브 창 제어(`UnikitWindow`: 제목, 전체화면, 항상 위, 장식, 크기, 포커스)와 `.run` 인스톨러의 사이드카 실행 파일을 지원한다.
- 호스트와 뷰어의 주요 기능을 옮겼다. 파일 공유 큐(대화상자 300초 타임아웃), 원격 입력 요청 배지와 승인(`list_input_requests`), 세션 화질 상한, 실험 기능, 네이티브 QR 행렬, 주소와 코드 복사, mDNS 검색, 비동기 워커 6자리 페어링, 원격 디스플레이 카탈로그와 스트림(`contain` 레터박스 좌표 보정, 보조 바로 텍스트와 우클릭, 스크롤, `release_all`), `leftcar-hostd` 자동 기동과 종료를 포함한다.
- 최종 재감사와 코드 재검토가 지적한 결함을 고쳤다. 언어를 전환할 때 활성 연결 코드가 취소되던 회귀는 취소 effect를 언마운트 전용으로 분리해 고쳤다. 만료된 코드가 남아 있어도 첫 실행 CTA가 새 코드를 발급한다. 페어링되지 않은 컴퓨터가 여러 대여도 채운 primary 버튼은 하나이고, 컴퓨터를 새로 열면 이전 카탈로그를 버려 열린 카탈로그를 하나만 둔다. 컴퓨터를 잊으면 그 컴퓨터의 카탈로그, 검사 결과, 오류와 진행 중인 페어링을 함께 지운다. 새 페어링 시도나 언마운트가 이전 폴링 루프를 대체하면 그 루프는 상태를 덮어쓰지 않고 멈춘다. 스트림 열기에 실패하면 조작 요청을 비활성화하고 대기 상태를 지운다. 영문 사이드바에서 주소가 잘리던 문제는 복사 버튼을 아이콘 전용(접근성 이름 유지)으로 바꿔 고쳤다.
- 뷰어 스트림 상태는 디코드 실패와 엔진 명령 거절을 나눈다. 디코드 실패는 프레임이 제시되면 지워진다. 엔진 명령 거절은 `commandError`에 담기며 세션이 재시작하거나 입력 상태가 바뀌거나 재요청하면 지워진다. 조작 요청에는 승인 대기 상태를, 첫 프레임 전 실패에는 안내를 추가했다. 마지막 요청 실패(조작, 재연결)는 종료 사유보다 먼저 표시되고 재연결에 성공하면 지워진다. 페어링 요청 진행 중에 언마운트하면 응답이 온 뒤 `cancel_pairing`을 보낸다. 대기 오버레이와 표면에는 `pointerEvents="none"`을 걸어 터치 대상을 스테이지로 고정했다. 오프라인 안내에는 `runtime.detail`의 실패 사유를 함께 표시하고, 스트림 열기에 실패하면 배지가 "실패"로 바뀐다.

### 남은 한계 (미검증 범위 포함)

- Linux 시스템 트레이는 모의 `StatusNotifierWatcher`와 격리 D-Bus에서만 검증했다. 실제 KDE·GNOME 트레이 호스트와 데스크톱 알림 영역에서의 표시와 클릭은 확인하지 않았다. 다른 플랫폼에서는 `tray::update`가 `The system tray is only available on Linux` 오류를 돌려주고 UI는 이를 무시한다. 엔진 창은 닫기 요청을 받으면 프로세스를 종료하므로 창을 닫을 때 트레이로 숨기는 동작은 아직 없다. 트레이는 창이 살아 있는 동안에만 동작하며, 백그라운드 상주와 창 닫기 가로채기는 엔진 창 옵션이 필요하다.
- Linux 실 `leftcar-hostd` Wayland 캡처는 확인하지 못했다. `leftcar-hostd`는 Linux에서 Wayland 컴포지터(`WAYLAND_DISPLAY`)가 필요하다. 격리된 Xvfb에서는 `Wayland connect` 오류를 돌려주고 종료한다. `hostd.rs`가 이 오류를 받아 UI에 표시하고 15초간 재기동을 막는다. 실제 Wayland 세션에서 라이브 호스트와 뷰어가 H.264 영상을 주고받는 확인은 남아 있다.
- 뷰어 스트림 상태는 일부만 검증했다. 실패 안내, 승인 대기, 오버레이 좌표는 react-native-web 테스트 환경에서 실제 컴포넌트 코드로 검증했다. `unikit-skia` 엔진의 터치 대상 좌표계와 라이브 스트림 복구(디코드 실패 뒤 다음 프레임 제시)는 격리 Xvfb에 라이브 영상이 없어서 검증하지 못했다.
- 원격 하드웨어 키와 휠 직접 캡처, 기존 Tauri 뷰어 저장소 호환은 구현하지 않았다. `ViewerStreamView`는 레터박스 보정 포인터 클릭과 드래그, 보조 바를 통한 텍스트, 우클릭, 스크롤, `release_all`을 지원한다. `unikit-skia`에서 원시 키업, 마우스 휠, 우클릭 이벤트를 RN으로 직접 전달하려면 엔진 입력 훅을 추가해야 한다. 새 뷰어 컴퓨터 목록은 `viewer-computers.json`에 저장하며 기존 Tauri `desktop.computers` 키를 자동으로 옮기지는 않는다.
- macOS와 Windows 런타임은 검증하지 못했다. 엔진의 `check.mjs`는 `--rustra-plugin`을 Linux x64 Skia 또는 Clay에서만 허용하므로, Leftcar 호스트 플러그인은 현재 macOS와 Windows에서 빌드할 수 없다. `src/rustra-plugins.mjs`의 플랫폼 메타데이터와 크레이트 생성 단위 테스트는 통과했지만, 이 제약을 풀려면 엔진의 macOS·Windows 플러그인 호스트 지원이 먼저 필요하다. 기존 Tauri 기반 macOS·Windows 경로는 유지한다.
- Tauri WebView 호스트와 Linux 릴리스 패키징은 그대로 남아 있다. Linux에서는 `host:unikit:package`로 `.run` 인스톨러를 만들지만, `.github/workflows/release.yml`과 `tools/build.mjs`는 아직 Tauri 산출물(deb, AppImage 등)을 내보낸다. Tauri 호스트를 제거하고 릴리스 경로를 UniKit으로 바꾸려면 macOS·Windows 플러그인 지원과 실기기 검증, 창 닫기로 트레이 숨기기와 같은 엔진 기능이 먼저 필요하다.
- 별도 다중 프로세스 창(`#/indicator`, `#/curtain`)은 구현하지 않았다. 현재는 `unikit-skia` 단일 창과 상시 긴급 배너로 창이 열려 있는 동안의 호스트 안전성을 유지한다. 엔진의 `skia-window`는 단일 창이고 닫기 이벤트에서 프로세스를 종료하므로, 다중 창과 창 숨기기는 엔진 창 계층 변경이 필요하다. 엔진 저장소는 다른 세션이 사용 중이어서 수정하지 않았다.
