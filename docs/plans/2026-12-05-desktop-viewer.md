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
