# 데스크톱 설치·데스크톱 뷰어 계획 (2026-12-05)

원 요청: "리눅스 지금 있자나. 이거 데스크탑끼리도 설치를 지원하게 하는게 좋을꺼 같은데 가능할까?" → "둘다. 모두 진행하자. 너가 말한 것들 모두. 맥에서도 따로 진행해줄래?"

두 축으로 진행한다. ① Linux Host 설치 파일(deb·AppImage), ② Host와 같은 설치로 쓰는 데스크톱 뷰어(데스크톱↔데스크톱). Linux·macOS 두 머신에서 병렬로 진행하고, 같은 작업 트리를 다른 세션(Linux Host 성능 작업)과 공유하므로 파일 소유를 분리한다.

## 1. Linux Host 패키지 — 완료(내부 후보)

| 항목 | 내용 |
|---|---|
| 빌드 | `bun run build host-linux-internal` → `Leftcar Host_<v>_amd64.deb` + `.AppImage` + `host-linux-internal-manifest.json`. `tools/build.mjs` Linux 갈래, `tools/build.host-plan.mjs`(`hostBuildArguments`), `doctor host-linux`, `release-inputs` `host-linux-internal`(`internal-unsigned`) |
| 번들러 제약 | linuxdeploy(type-2 AppImage) → `APPIMAGE_EXTRACT_AND_RUN=1`; 번들 `strip`이 `.relr.dyn`을 모름 → `NO_STRIP=1`(배포판 라이브러리는 이미 strip됨) |
| 검증 | `inspectTargetArtifact`: deb 안 주 바이너리 ELF 머신, deb `control`(Package/Version/Architecture) 대조, AppImage `AI\x02` 매직·러런타임 ELF. `dpkg` 불요(`ar`+`tar`) |
| CI/릴리스 | `ci.yml` `linux-host`(ubuntu: 라이브러리 설치 → Host crate `cargo test`/`clippy`). `release.yml` `build-linux`이 태그 또는 수동 실행 때 패키지를 만들고, `publish`는 `LEFTCAR_RELEASE_LINUX=true`일 때만 Linux 자산 포함, Linux 실패는 옵트인 때만 게시 차단. 0.1.15 배포 준비의 영역별 검증 구조에 맞춰 리베이스 |
| 실측 | [EVIDENCE 2026-12-05](../EVIDENCE.md#linux-host-내부-패키지deb--appimage-산출과-실행--2026-12-05): deb 4,241,296 B, AppImage 108,014,072 B, manifest verify 통과, Hyprland에서 deb 바이너리·AppImage 모두 창 표시·`leftcar-cli status` 확인 |
| 한계 | 미서명. GNOME(Mutter)·X11 미지원. `openh264`는 deb 의존성에 없음. 실뷰어 수용 전 공개 안정판 아님. CI는 푸시 후 확인 |

## 2. 데스크톱 뷰어 — 진행 중

### 2.1 조사 결론(스카우트 지도, HEAD ec22ff2 기준)

- 제어 평면은 `crates/viewer-app-core`(연결·보안 핸드셰이크·봉인 프레이밍·FIFO·페어링·세션)가 Rust로 이미 있고, TS에만 있는 것은 `mediaKey` 생성·UDP 수신기 선준비·`startStream` 인자 조립·스트림 수명이다.
- 미디어 평면의 순수 모듈(`native/android-viewer`의 `media_datagram`·`media_crypto`·`prepared_udp`·`net_guard`·`input_protocol`)은 호스트에서 컴파일된다. 단일 세션 런타임(`renderer/single_session/**`)은 `cfg(target_os="android")`이고 `AndroidDecoder`·`ANativeWindow`에 묶여 있으며 **다른 세션이 지금 편집 중**이다 → 재사용은 라이브러리 의존성으로만 하고 데스크톱 루프는 새로 쓴다.
- 입력 와이어는 Android `AKEYCODE_*` + Android 메타 비트다. `crates/keymap`은 Android→플랫폼 방향만 있어 데스크톱 키 → Android 키코드 역방향 표가 필요하다(와이어 변경 없음).
- Linux Host는 V1 `LT` 조각 헤더를 쓰므로 capture/encode 단계 나이는 측정되지 않는다(`wire_to_decoder_ms`만 실측).
- 뷰어가 `LCF1`/`LCP1`을 1초마다 보내지 않으면 적응 제어가 없고 15초 후 세션이 끊긴다.

### 2.2 렌더러 결정 — GPUI 탈락, egui/eframe(wgpu) 채택

GPUI(`gpui-kit 0.9` → gpui-pre 0.3.14)로 1920×1080 RGBA 프레임을 `img()`로 60Hz 넣는 스파이크(`/tmp/leftcar-gpui-video-spike`, Hyprland, dev 프로필):

```
t= 2.0s rendered_fps=61 ... cpu_one_core_pct=37 rss_mb=264
t= 6.1s rendered_fps=61 ... cpu_one_core_pct=87 rss_mb=272
t= 7.1s rendered_fps=44 ... cpu_one_core_pct=118
t=10.1s rendered_fps=36 ... cpu_one_core_pct=123
```

프레임마다 새 `RenderImage`가 아틀라스 텍스처로 쌓여(GPU 메모리 2,707 MiB 관측) 6초 뒤부터 표시율이 무너진다. GPUI의 영상 경로(`surface()`/`paint_surface`, `CVPixelBuffer`)는 macOS/iOS 전용이다. 같은 조건의 egui/eframe 0.33(wgpu) 스파이크(`/tmp/leftcar-egui-video-spike`, `TextureHandle::set`로 같은 텍스처 갱신):

```
t= 2.0s ui_frames=61 ... cpu_one_core_pct=15 rss_mb=220
t=10.1s ui_frames=60 ... cpu_one_core_pct=15 rss_mb=220
```

10초 내내 59–61 fps, RSS 220 MB 고정. 두 스파이크 모두 dev 프로필·같은 머신·다른 프로세스 혼재 조건이라 제품 지연 주장이 아니라 렌더러 선택 근거다. Host 앱의 GPUI 전환(`host-gpui`)과는 별개 프로세스·별도 툴킷으로 간다(설치 파일 하나, 역할 둘).

### 2.3 구조

| 조각 | 위치 | 소유 |
|---|---|---|
| 데코더 | `crates/viewer-decoder/src/desktop` (`OpenH264Decoder`, `DecodedFrame` I420) | Mac 레인(`viewer/desktop-decoder` 브랜치, 로컬 커밋) |
| 엔진 | `crates/viewer-desktop` (제어 평면 + UDP 미디어 평면 + 입력, std 스레드, UI 무관, `leftcar-viewer-smoke` CLI) | Linux C1 |
| UI | egui/eframe 앱(Hub·페어링·디스플레이 목록·스트림 창, Host와 같은 패키지) | Linux C2 (C1 뒤) |
| macOS | VideoToolbox 디코더 후보, macOS 빌드·실행 | Mac 레인 2단계 |

엔진 계약: `DesktopViewer::start(EngineOptions, EnginePorts)` → 명령 채널(`PairByCode`/`Connect`/`StartStream`/`SendInput`/`StopStream`/`Shutdown`)과 이벤트 채널(`Catalog`/`StreamStarted`/`DecoderConfig`/`AccessUnit`/`Frame`/`Stats`/`Terminated`). 디코딩은 엔진 밖 트레이트(`FrameDecoder`)로 주입하고 I420 프레임을 이벤트로 올린다.

### 2.4 상태

| ID | 내용 | 상태 |
|---|---|---|
| L1 | Mac 레인: `OpenH264Decoder` — Z.ai 5시간 한도(429)로 중단, D1이 Linux에서 같은 계약으로 구현. macOS 재검증은 푸시 후 Mac에서 같은 테스트·VideoToolbox 스트림으로 실행 | 대기 |
| D1 | `crates/viewer-decoder/src/desktop` — `OpenH264Decoder`·`DecodedFrame`·`Send`, 테스트 48+1 통과, libx264·NVENC 1080p60 180프레임 디코딩(1.2–2.0 ms/프레임, 단일 스레드 소프트웨어) | 완료(리뷰 전) |
| C1 | `crates/viewer-desktop` 엔진 + 스모크 CLI + 루프백 테스트 + 실제 Linux Host 대상 실경로(10초 AU 303개 디코딩) | 완료 |
| C3 | 엔진 리뷰 7건 수정(HEVC 능력 판정, 논블로킹 이벤트, CFG 유실 복구, UDP 재증명, TCP 오류 분류·롤백, 타입 카탈로그) — 회귀 8건 재현 후 단위 2·통합 15 통과, 실측 AU 302개·`HostForced` 0.023초 종료 | 완료(재리뷰 중) |
| C2 | egui 뷰어 앱 `apps/viewer-desktop`(Hub/페어링/목록/스트림 창, 입력 캡처, 한국어·영어) — 실경로: 페어링→열기→제어 요청·승인→입력 주입 로그 확인→강제 종료→재시도. 시각 감사 16장 중 13 PASS, P2 3건(승인 대기 상태, 오류 순서, 복구 행) | 완료(수정 대기) |
| D2 | Mac Host 기본(HEVC) 대응: 뷰어 쪽 NVDEC(`libnvcuvid.so.1`) H.264/HEVC 디코더 — RTX 4070 Ti SUPER에서 HEVC·H.264 60/60, Host 덤프 303/303, 테스트 55+1(신규 7, 실제 GPU) | 완료(리뷰 전) |
| C4 | 엔진 2차 수정: 세대 태그, 실패한 시작의 재접속 정리, 입력 큐 포화, OpenH264 리셋 오류 전달 | 완료 |
| C5 | 승인 대기·오류·복구 화면 정리, 좁은 스트림 바, NVDEC 우선·OpenH264 폴백 | 완료 |
| C6 | 이벤트 수신 큐 단일화, 실패한 시작의 정리 기록 보존, 입력 역압, NVDEC 종료·리셋 오류 분리 | 완료. 이전 세대 제거와 비차단 수신 모두 회귀 테스트 통과 |
| I1 | Linux 최종 패키지에서 Host 페어링·영상·공유 중단. 640×480과 910×510에서 첫 실행과 복구 화면을 확인했고, 두 창 모두 `다시 연결`로 새 세션을 만들었다. 종료 후 세션 0 | 한 머신의 격리된 Hyprland 및 네트워크에서 통과. 별도 두 실기 연결은 미검증 |
| M2 | macOS 빌드·실행, VideoToolbox 검증 | Tailscale로 범위가 제한된 소스 아카이브 전송 성공. 원격 T3가 격리 작업 트리 작업을 거부해 Mac 실행·설치는 미검증 |
| P1 | deb·AppImage에서 하나의 `Leftcar` 진입점으로 공유와 화면 보기 선택. 보기 창은 내부 렌더러로 열고, 지원되지 않는 공유 환경에서는 보기로 진입. Cargo 산출물과 deb 내부 파일 대조 | 격리 Linux에서 각 패키지의 단일 앱 항목, 연결 코드 창, 보기 창 재열기, 앱 종료 시 함께 닫힘 확인. 비지원 캡처 경로의 중복 실행 차단은 격리 프로세스 테스트 통과. 서명·공개 배포 없음 |

### 2.5 리뷰 결과와 남은 일 (2026-12-06)

엔진·디코더는 세 번의 독립 리뷰와 수정을 거쳤고, 마지막 확인 리뷰에서 8건 중 6건 FIXED·2건 PARTIAL 판정을 받았다. 리뷰가 남긴 것과 그 밖에 열려 있는 일은 아래와 같다.

| 항목 | 상태 | 내용 |
|---|---|---|
| 입력 재전송 소진 미통지 | P2 잔여 | 공유 스케줄러(`native/android-viewer/src/input_protocol.rs`)가 재전송 한도에 닿으면 대기 입력을 `ReleaseAll`로 바꾸는데, 엔진이 이를 호출자에게 알리지 않는다(`crates/viewer-desktop/src/media.rs`). 256칸 초과는 막혔고 이 경로는 기존 스케줄러 동작이다. |
| NVDEC `Drop` 연속 실패 | P2 잔여 | `flush()`가 두 번 연속 실패해도 CUDA 컨텍스트를 해제해 해제가 확인되지 않은 채 끝날 수 있다(`crates/viewer-decoder/src/desktop/nvdec.rs`). 첫 실패 뒤 성공하는 경로는 테스트로 확인했다. |
| B-frame EOF 드레인 16/16 | 미확인 | 수정 레인은 16/16을 보고했지만 리뷰어가 쓴 release 하네스가 다른 체크아웃 빌드여서 독립 확인되지 않았다. 다음 빌드에서 `/tmp/leftcar-c6-bframes.264`로 재확인한다. |
| macOS에서 드러난 세 가지 | 수정 대기 | Homebrew openh264 2.7.0은 인코더 `iStride[2]`도 검사한다(테스트 인코더가 `[w, w/2, 0, 0]`이면 `EncodeFrame` 실패). `libopenh264.dylib` bare 이름은 Homebrew 경로를 찾지 못한다(`LEFTCAR_OPENH264_PATH` 필요). 마지막 슬라이스 뒤에 비-VCL NAL(SEI/AUD)이 오는 호출에서 openh264가 그림을 버린다 — 하네스 AU 분할기가 SEI를 앞 P 프레임에 붙이면 VT 인코더 스트림에서 GOP마다 1프레임을 잃는다. |
| Mac Host 기본(HEVC) | Linux만 | macOS Host는 HEVC를 먼저 보낸다. NVDEC이 있는 Linux 뷰어는 재생하고, 그 외에는 "이 빌드는 H.264만 디코딩합니다"로 종료한다. macOS용 VideoToolbox 디코더와 macOS 통합 셸은 Mac 레인에 남아 있고, 코드 전달은 리눅스 머신의 SSH 공개키 등록 뒤 가능하다. |
| 통합 앱 macOS 적용 | 대기 | "내 화면 공유 / 다른 컴퓨터에 연결"은 Linux 패키지만 해당한다. |

### 2.6 남은 위험

- 역방향 키 표의 정확성(한글 IME는 `Text` 이벤트로 보내고 키 코드는 물리 키 기준).
- Linux Host 입력 자동 허용은 컴포저터 가상 입력 글로벌이 있을 때만 켜지므로 UI는 `LCS1`/`LCA1.enabled`를 보고 입력 컨트롤을 열어야 한다.
- 엔진이 의존하는 `native/android-viewer` 모듈이 다른 세션의 편집을 받는 중이다 — 그 세션 커밋 이전에는 그 크레이트의 테스트 실패가 엔진 결함이 아닐 수 있다.

## 3. 두 번째 반복 — 화면별 창·접히는 바·설정 (2026-12-06)

원 요청(사용자 결정, 그대로): "1, 2번의 경우에는 움직이게 하고 줄어들게 해야할꺼 같아. 그리고 작게 해야하고, 3번은 꺼짐으로 하자. 4번의 경우에는 따로 넣는거 이번에 하자." 작업 브랜치는 `feat/viewer-window-controls`(origin/main `eb57c6e`, 0.1.15 배포 준비 위에 1·2절 커밋 7개를 올린 `viewer/desktop-viewer-rebased`에서 갈랐다).

### 3.1 구현

| 영역 | 내용 | 위치 |
|---|---|---|
| 화면별 창 | 열린 디스플레이마다 egui 뷰포트를 따로 열고 창마다 엔진 하나를 둔다. 같은 (컴퓨터, 화면)을 다시 열면 기존 창으로 포커스. "모두 열기". 창 크기·바 상태는 `windows.json`(0600)에 남고, 모니터 경계를 모르면(Wayland) 크기만 복원하고 배치는 창 관리자에 맡긴다 | `apps/viewer-desktop/src/app.rs`, `app/windows.rs` |
| 컨트롤 바 | 펼치면 한 줄 30pt 이하, 접으면 12pt 버튼(컴퓨터·화면 이름 + `⌃`/`⌄` + "도구 열기"). 위/아래 도킹(`↑ 바를 위로`/`↓ 바를 아래로`)과 접힘 상태 저장. 상태마다 주 행동 하나: 보기 전용 `→ 제어 요청`, 대기 `제어 승인 대기 중` + "컴퓨터에서 승인해 주세요", 제어 중 `■ 제어 끄기`. `맞춤 | 1:1` 배율, 진단, 연결 해제. 그림 위에는 아무것도 올리지 않는다 | `app/stream.rs`, `app/control.rs`, `video.rs` |
| 전체화면·항상 위 | F11과 그림 두 번 클릭(제어 중 원격으로 보낸 클릭은 로컬 전체화면을 켜지 않음), 항상 위는 진단 영역의 토글. 둘 다 실행마다 꺼진 채 시작 | `input.rs`, `app/stream.rs` |
| Host 설정 | "화면 보기" 섹션: 언어(`English`/`한국어`), 진단 기본 표시(꺼짐), 화면 배율(맞춤/1:1), 단축키 안내. 좁은 폭에서 언어 버튼은 설명 아래로 | `apps/host-desktop/src/ViewSettingsSection.tsx`, `packages/ui-tokens/src/i18n.ts` |
| 실시간 설정 전달 | Host → 뷰어 표준입력 JSON Lines 스냅샷 `{"v":1,"lang":"ko","view":{"diagnostics":false,"scale":"fit"}}`. 시작 직후와 언어·설정이 바뀔 때마다 전체 스냅샷을 다시 보낸다. 뷰어는 줄마다 멱등하게 적용하고 깨진 줄은 무시한다 | `apps/host-desktop/src-tauri/src/desktop_viewer.rs`, `settings.rs`; `apps/viewer-desktop/src/attach.rs` |
| 제어 반납 프로토콜 | 뷰어가 자기 세션의 제어를 끄는 명령이 없었다. Host `releaseInput { session }`(소유 검사, 세션만 끄고 기기별 거부로 남기지 않음, 감사 로그 `input_released`)와 엔진 `ViewerCommand::ReleaseControl`을 추가했다 | `apps/host-desktop/src-tauri/src/control.rs`, `audit.rs`; `crates/viewer-desktop/src/control.rs` |
| 엔진·Host 수정 | 여러 엔진 인스턴스가 한 프로세스에서 나던 결함: UDP 포트 충돌·Host별 단일 복구 기록 덮어쓰기(한 창의 중지가 형제 창을 끊음), `Connect` 때 이전 프로세스가 남긴 고아 세션 복구, 복구 경고를 차단하지 않는 `RecoveryPending` 이벤트로 분리, 재전송 소진 통지(`InputDropped`)와 마지막 ACK 유예의 순번 구멍 수정. Linux Host가 모니터 두 대를 나열할 때 첫 출력만 두 번 bind하던 버그와 출력 제거(`GlobalRemove`) 무시를 고쳤다 | `crates/viewer-desktop/**`, `crates/viewer-decoder/**`, `apps/host-desktop/src-tauri/src/linux_backend/wayland.rs` |
| 종료 결합 | 표준입력 EOF 뒤 5초가 지나도 프로세스가 살아 있으면(가려진 창은 프레임 이벤트가 없다) 엔진 스레드가 `Disconnect`/`Shutdown`을 직접 보내고 종료한다 | `apps/viewer-desktop/src/attach.rs`, `engine_bridge.rs` |
| 디코더 폴백 | NVDEC 열기가 어떤 이유로 실패해도 OpenH264로 돌아가고, 60 AU 동안 프레임이 없으면 OpenH264로 교체한 뒤 복구 가능 오류로 키프레임을 다시 요청한다(진단 `NVDEC → OpenH264`) | `apps/viewer-desktop/src/engine_bridge.rs` |

### 3.2 검증

- 기계 게이트(최종 소스): `cargo fmt --all --check`, `cargo clippy --workspace --tests --locked -- -D warnings`, `cargo test --workspace --locked` 748개, Android 타깃 check, `bun run typecheck`, `bun run test` 1046개, 계약 4개, 아키텍처, React Doctor **100 / 100**, Host crate 테스트 461개(+컴포저터 2개 무시).
- 독립 리뷰(깨끗한 맥락): 코드 3회·확인 1회, UI 2회·확인 1회. 마지막 코드 리뷰의 P2 6건과 UI 재감사의 P1 1건·P2 3건은 모두 수정 전 실패를 재현한 테스트로 닫았다. UI 확인 감사는 10장 전부 PASS.
- 실경로(Hyprland, 상태 격리 Host): 뷰어 한 프로세스가 격리 Host 두 대에서 스트림 창 두 개와 허브를 동시에 유지, 한 Host의 공유 중단이 다른 창에 영향 없음. `RequestControl` → 승인 → `ReleaseControl` 뒤 `InputStatus { enabled: false }`와 프레임 계속 수신, 감사 로그 기록. 2출력 headless sway에서 `HEADLESS-1`/`HEADLESS-2`가 한 번씩 나열되고 출력을 끄면 카탈로그에서 빠짐.
- 패키지(0.1.15, manifest 검증): AppImage 공유 동선(첫 화면 → "내 화면 공유" 페어링 코드·QR, 설정 섹션 ko/en) PASS. **샌드박스 밖 deb 뷰어**(실제 사용자 경로)로 NVDEC 30.0 fps 실제 화면, 제어 승인·`제어 끄기`, Host #2·#3 창 두 개, 실행 중 언어 전환, `Sharing ended` PASS. 가려진 허브·최대화 스트림 창에서 Host를 트레이로 종료하면 뷰어가 5.26초 뒤 종료. 샌드박스 안(GPU 노드를 바인딩한 bwrap)에서는 NVDEC이 프레임을 내지 않아 감시자가 OpenH264로 전환하고 28.9 fps로 재생됐다(R5 실측, 첫 화면까지 15.9초). 그 뒤 감시자에 3초 시간 기준을 더해 최종 패키지(`/home/loopy/.cache/leftcar-pkg-0315-r6`)를 빌드했다. 시간 기준은 단위 테스트로만 확인했고 패키지 스모크는 R5 기준이다.

### 3.3 알려진 제한

- bwrap 샌드박스 안에서 GPU 노드를 바인딩해도 NVDEC이 프레임을 내지 않는다(CUDA no-device는 아님). 실제 데스크톱(샌드박스 밖)에서는 NVDEC이 정상 동작하며, 샌드박스 안에서는 감시자가 OpenH264로 돌아간다.
- 커밋된 Linux Host는 캡처 버퍼 형식을 Argb8888로 고정해 XRGB8888을 광고하는 컴포저터(sway)에서 캡처가 시작되지 않는다. 형식 협상 수정은 다른 작성자의 진행 중 변경이라 이 브랜치에는 없다.
- Wayland는 창 절대 위치를 주지 않아 위치 복원이 안 되고, winit의 항상 위 설정은 no-op다. 전체화면은 Hyprland에서 동작을 확인했다.
- macOS 통합 셸과 VideoToolbox 디코더는 Mac 레인에 남아 있고, 코드 전달은 리눅스 머신의 SSH 공개키 등록 뒤 가능하다.

## 4. 세 번째 반복 — 뷰어 UI를 Tauri로 통일 (2026-12-06, Linux 내부 후보)

사용자 결정(그대로): "일단 tauri로 통일하고 만약 문제가 생긴다 싶으면 egui또는 gpui같은 것으로 변경해보자." 이유(사용자): "나는 지금 tauri로 표현한거 아니었어? 물론 화면을 그리고 표현하는 것에서는 다른 것을 사용해야겠지만." 모니터 사양 질문(그대로): "그리고 각 화면의 모니터의 사양에 따라서 지원해야하는거 아니야?"

### 4.1 목표 구조

| 조각 | 지금(egui) | 목표(Tauri) |
|---|---|---|
| 앱 | `leftcar-host-desktop`(Tauri) + `leftcar-viewer`(egui 별도 프로세스, 표준입력 JSON Lines로 설정 수신) | `leftcar-host-desktop` 하나. 대시보드·허브·화면 목록·스트림 창이 모두 Tauri 창(React + `ui-tokens`) |
| 그림 | egui 텍스처 | 창 안의 네이티브 비디오 영역. Linux는 GTK GLArea에 OpenGL로 I420→RGBA 업로드·그리기, macOS는 MTKView, Windows는 자식 HWND. 배치(웹뷰 투명 오버레이 vs 그림 위/아래 바 분할)는 스파이크로 정한다 |
| 입력 | egui 이벤트 → `input.rs`(물리 키 → Android 키코드) | 웹뷰 JS `pointermove`(병합 배치)·`keydown/keyup`(`KeyboardEvent.code`)·`compositionend` → Tauri 명령 → Rust 키 표 → 엔진 `InputEvent` |
| 설정·언어 | 표준입력 스냅샷 | 같은 프로세스 상태(대시보드 설정) |
| 엔진·디코더 | `crates/viewer-desktop`, `crates/viewer-decoder`, 뷰어 앱의 디코더 선택·폴백·감시자 | 그대로 재사용. 디코더 선택·폴백·감시자는 Host crate의 뷰어 모듈로 옮긴다 |
| 모니터 사양 | 1920×1080·30/60fps 고정 | 창의 물리 픽셀 크기(≤ 원본 해상도)와 모니터 주사율(Host 한도 90fps)에 맞춰 `Reconfigure`로 live 변경. HiDPI 1:1 |

### 4.2 순서

1. 스파이크: Tauri(WebKitGTK) + 네이티브 GL 비디오 영역이 Wayland에서 60fps로 동작하는지(오버레이 vs 분할), 입력 IPC 지연·처리량, 텍스처 업로드 비용.
2. 설계 확정 후 Host crate에 뷰어 모듈(세션·디코더·입력·창 관리 명령), React 뷰어 화면(허브·목록·스트림 창 바·진단·복구·설정), `ui-tokens` ko/en 문구 이전.
3. egui 앱과 표준입력 프로토콜, `externalBin` 제거. 패키지 하나.
4. 게이트: React Doctor 100, workspace/Host crate 테스트·clippy·fmt, UI 감사(좁음·넓음·복구), 패키지 스모크(공유·보기·제어·언어·종료).

### 4.3 스파이크 결과와 고정 계약 (2026-12-06)

스파이크(`/home/loopy/.cache/leftcar-tmp/tauri-spike/REPORT.md`, Tauri 2.12.5·Wry 0.57.1·GTK 3.24·WebKitGTK 2.54, Hyprland): 같은 Tauri 창에서 `GtkGLArea`가 I420 세 평면(`GL_R8`×3, 셰이더 YUV→RGB)을 그리고 WebKitWebView는 바만 그리는 **split** 배치가 60 render/s, 앱+WebKit CPU 2.62%(한 코어=100%). 웹뷰를 투명하게 해 그림 위에 얹는 overlay는 기본 가속에서는 되지만 Host 배포 기본값 `WEBKIT_DISABLE_DMABUF_RENDERER=1`에서는 WebKit 합성이 꺼져 바가 깨진다(14/32). 그래서 **기본 배치는 split**이고 overlay는 가속이 보장된 프로필에서만 선택지다. 입력은 WebKit이 DOM `pointermove`를 주사율 근처로 합쳐 주므로 rAF를 더 기다리지 말고 DOM 이벤트당 묶음을 즉시 `invoke`한다(p50 8.7ms/p95 15.9ms). 4K RGBA 직접 업로드는 ~16.8ms라 평면 업로드만 쓴다. 분할 배치에서는 그림 위 포인터·휠을 GTK(GLArea)가 받고, 키는 포커스를 가진 웹뷰의 DOM이 받는다.

**창 구조.** 뷰어 허브 창(`viewer-hub`): 웹뷰만 — 컴퓨터 목록, 컴퓨터 추가(발견·수동 주소·코드·연결 링크), 화면 목록("열기"/"모두 열기"). 스트림 창(`viewer-stream-<n>`): 세로 `GtkBox`에 `GtkGLArea`(확장)와 웹뷰(높이 지정)를 둔다. 바가 접히면 웹뷰 높이 12, 펼치면 30, 진단을 펼치면 그만큼 늘어난다(그림 밖). 재화가 없을 때(연결 중·종료·오류)는 GLArea를 숨기고 웹뷰가 창을 채운다. 바 도킹(top/bottom)은 `pack_start`/`pack_end` 순서로 바꾼다. 창마다 엔진 하나(`DesktopViewer`)와 디코더 스레드(디코더 선택·폴백·무음 감시자는 egui 앱에서 옮긴 것)를 두고, 디코딩된 프레임은 최신값 슬롯으로 GTK 스레드에 전달해 새 프레임이 있을 때만 `queue_render`한다.

**명령(JS → Rust, 호출한 창 label이 세션 키).**
| 명령 | 인자 | 결과 |
|---|---|---|
| `viewer_computers` | — | `{ computers: [{ name, host, port }] }` |
| `viewer_forget_computer` | `{ computer }` | `null` |
| `viewer_discover` | `{ seconds }` | `{ discovered: [{ name, host, port }] }` |
| `viewer_pair` | `{ computer, method: {kind:"code",code} \| {kind:"link",payload}, deviceName }` | `{ state: "paired"\|"pending"\|"rejected"\|"failed", computer?, message? }` |
| `viewer_catalog` | `{ computer }` | `{ platform, decoder: string\|null, displays: [{ sourceId, index, name, width, height }] }` |
| `viewer_open_display` | `{ computer, display, fps }` | `null` (결과는 이벤트) |
| `viewer_close_display` | — | `null` |
| `viewer_control` | `{ action: "request" \| "release" }` | `null` |
| `viewer_input` | `{ keys: [{ code, meta, down, repeat }], texts: [string], releaseAll?: bool }` | `null` |
| `viewer_set_capture` | `{ active }` | `null` |
| `viewer_set_bar` | `{ dock: "top"\|"bottom", height }` | `null` |
| `viewer_set_video_visible` | `{ visible }` | `null` |
| `viewer_set_policy` | `{ maxFps, scaleMode: "fit"\|"native" }` | `null` (그림 영역 크기가 바뀌면 Rust가 `Reconfigure`) |
| `viewer_fullscreen` / `viewer_always_on_top` | `{ on }` | `null` |
| `viewer_window_state` | — | `{ dock, collapsed, scaleMode, maxFps, diagnostics, fullscreen:false, alwaysOnTop:false }` |
| `viewer_open_hub` | — | `null` — 대시보드의 "다른 컴퓨터에 연결". 허브 창(`viewer-hub`)을 만들거나 포커스 |
| `viewer_close_window` | — | `null` — 세션 정리 뒤 창 닫기 |

**이벤트(Rust → JS, `viewer_subscribe`).** JavaScript가 전달한 Tauri 채널을 호출 웹뷰의 세션에만 등록한다. `{ kind: "stream", state: "connecting"\|"viewOnly"\|"pendingControl"\|"controlling"\|"ended"\|"failed", reason?, recovery? }`, `{ kind: "stats", fps, rttMs, aus, gaps, decodeMs, uploadMs, inputDrops, decoder, width, height, streamFps }`(1Hz), `{ kind: "reconfigured", width, height, fps }`.

**키.** JS는 `keydown`/`keyup`의 물리 `KeyboardEvent.code`와 수정키 비트를 그대로 보내고 Rust가 Android 키코드로 옮긴다. `Esc`는 로컬에서 포획 해제만 하며 원격으로 보내지 않는다. `compositionend`의 글자는 `texts`로 보낸다. 그림 영역의 포인터·휠·버튼은 GTK가 받아 그림 사각형으로 정규화한다(egui 앱과 같은 규칙). 제어 승인 상태(`InputStatus`)일 때만 엔진에 전달한다.

**상태 저장.** 페어링·핀·복구 기록은 Host 데이터 디렉터리 아래 `leftcar-host/viewer/`(0600). 창 크기·바 상태·정책은 `windows.json`(컴퓨터·화면별). 위치는 플랫폼이 알려줄 때만 복원한다.

**계약 추가(2026-12-06, 두 레인 합의).** `viewer_window_state`는 `computer`·`display`(스트림 창의 이름과 재시도 식별)와 현재 `stream`(상태·사유·복구·해상도·fps·디코더)·최근 `stats`를 함께 돌려줘 페이지가 이벤트를 구독하기 전에 첫 화면을 그린다. 새 이벤트 `{ kind: "capture", active }`(그림 클릭으로 포획이 켜짐, blur·Esc·종료로 꺼짐)와 허브 창의 `{ kind: "pair", state: "pending"|"paired"|"rejected"|"failed", computer?, message? }`. `viewer_pair`는 요청을 보내자마자 `{ state: "pending" }`으로 돌아오고 결과는 이벤트로 온다. `viewer_cancel_pair`가 진행 중 페어링을 취소한다.

**계약 추가(20261206, 창별 오버라이드).** `viewer_set_bar`에 선택 인자 `{ collapsed?, diagnostics? }`, `viewer_window_state`에 `overrides: { scale, diagnostics }`가 붙는다. `settings` 이벤트의 `view.scale`/`view.diagnostics`는 대시보드 기본값이라 창에 저장된 오버라이드가 없을 때만 적용하고, 창에서 직접 바꾼 값은 저장되어 우선한다. 허브 창 최소 크기는 420×480.

### 4.4 구현·검증 결과 (2026-12-06)

- Host 프로세스 안에 Tauri 허브와 화면별 스트림 창을 두었다. egui 앱, 별도 뷰어 실행 파일, 표준입력 설정 스냅샷은 제거했다. 대시보드는 `viewer_open_hub`로 기존 허브를 열거나 포커스한다. 언어와 보기 기본값을 저장하면 Rust가 창마다 등록된 채널로 알린다.
- Linux는 §4.3의 split을 사용한다. WebKit 바 아래/위에 GTK GLArea를 두고 GLArea가 포인터·휠, 웹뷰가 물리 키·IME를 받는다. 창 크기를 바꾸면 원본 이하의 디바이스 픽셀 해상도와 모니터 주사율 이하로 재협상한다(`maxFps` 기본 60, 상한 90). Wayland 절대 위치 복원과 항상 위 강제는 보장하지 않는다. sway XRGB 캡처는 미지원이다.
- [실행 근거](../EVIDENCE.md#tauri-내장-데스크톱-뷰어--2026-12-06): R1에서 실제 NVDEC 그림·분할 바·재협상·승인된 Wayland 입력·최신 Host 반납을 확인했다. U1은 React 상태별 Chromium 캡처 32장(mock IPC)과 테스트 23개·React Doctor 100점을 확인했다. 두 레인의 결과를 합산해 패키지 E2E 통과로 보지 않는다.
- 최종 패키지는 격리된 Hyprland에서 실제 대시보드, 허브, 원격 영상, 제어 반납, 공유 종료와 재시도를 검증했다. 좁고 넓은 창에서 첫 실행·영상·복구 화면을 확인했다. 두 실기 간 연결은 미검증이다. macOS·Windows는 네이티브 영상 뷰가 없어 허브에서 화면을 열 수 없다.
