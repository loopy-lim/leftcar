# Linux Host 미디어 경로: 복구·적응·코덱 개선 (2026-12-05)

작성일: 2026-12-05. 기준 소스: `ec22ff2` 위의 작업 트리. 범위는 Linux Host의
`linux_backend`(NVENC/OpenH264 인코더, UDP 미디어 전송)와 Android 뷰어의 단일
세션 손실 정책이다. Windows 경로(`windows_backend`)는 같은 모듈을 쓰지만 이
머신에서 컴파일할 수 없어 손대지 않았다. **실기기(Fold 8 포함) 수용은 아직
하지 않았다.** 여기의 숫자는 모두 이 워크스테이션(RTX 4070 Ti SUPER, 드라이버
615.78.08, 1080p 출력)에서 얻은 것이다.

## 코드에서 확인한 문제

| # | 문제 | 근거 |
| --- | --- | --- |
| 1 | Linux/Windows 공용 경로에 ABR·NACK 재전송 링·intra-refresh가 없다. 수신 피드백(LCF1)은 통계로만 저장되고 비트레이트는 `w*h*fps/10`으로 고정이다. 뷰어는 이미 `NAK`을 보내지만 호스트가 버린다. | `linux_backend/mod.rs` `process_authenticated_message`, 10/13 비교 문서의 Windows 항목 |
| 2 | 복구 키프레임이 IDR가 아니다. NVENC에 `FORCEINTRA`(non-IDR I 프레임)를 걸었고, 뷰어의 복구 게이트(`is_keyframe`)는 H.264 **IDR NAL(5)**·HEVC IRAP(19–21)만 키 프레임으로 인정한다. 뷰어가 `IDR`을 요청해도 풀리지 않아 다음 세션 재시작까지 멈춘다. 소프트웨어 OpenH264는 진짜 IDR를 내므로 하드웨어 경로에서만 생긴다. | `nvenc.rs` `encode()`, `native/android-viewer/src/media_datagram.rs` `is_keyframe` |
| 3 | NVENC HEVC를 쓰지 않는다. macOS Host는 2026-09-15부터 모든 해상도에서 HEVC 우선이고 뷰어 HEVC 수신 경로는 그때부터 쓰이고 있다. | `EncoderSessionSelection.swift`, 커밋 93844d6 |
| 4 | NVENC HEVC는 그대로 두면 쓸 수 없다. 프리셋 RC로는 IDR가 프레임 예산의 70배(0.9 MB)이고, 1프레임 VBV로는 상세 화면에서 목표보다 약 50% 초과한다. | 아래 측정 |

## 변경

호스트(`apps/host-desktop/src-tauri/src`):

- `wire.rs` — `VideoCodec`(CF2 코덱 id), `codec_config_datagram`(H.264는 기존 `CFG`,
  HEVC는 `CF2|2`), `random_access`(IDR/IRAP 판정), `parse_nack_request`,
  `session_info_datagram`(`LSI1|flags`).
- `linux_backend/nvenc.rs` — HEVC 세션(`NV_ENC_CONFIG_HEVC` ABI, C 헤더 오프셋 테스트),
  `FORCEIDR` 복구, `nvEncReconfigureEncoder` 비트레이트 변경, 순환 intra-refresh,
  코덱별 세션 튜닝(`NvencOptions`).
- `linux_backend/encoder.rs` — 코덱 자동 선택(HEVC → H.264 → OpenH264), `set_bitrate`,
  `LEFTCAR_LINUX_CODEC`·`LEFTCAR_LINUX_INTRA_REFRESH`.
- `media_retransmit.rs`(새 파일) — macOS `MediaRetransmitRing`과 같은 한도의 NACK 링
  (32 AU, 250 ms, 6 MiB, AU당 최대 2회).
- `media_adaptive.rs`(새 파일) — 손실·지연·전송 실패 신호로 비트레이트와 FEC 패리티를
  정하는 창(1초) 컨트롤러. 컷은 −40%/−20%로 즉시, 상승은 깨끗한 3창마다 +6%로 느리게.
- `fec.rs`·`media_pacing.rs` — 전체 그룹 패리티 2→3→4, 페이서 예산 재조정(`retune`).
- `linux_backend/mod.rs` — `NAK` 응답, 적응 창마다 인코더·페이서 적용, 복구 IDR
  카운트, 세션 능력 패킷.

뷰어(`native/android-viewer`):

- `LSI1` 수신(`RendererControl.intra_refresh`), 손실 구간 피드 정책
  (`should_feed_frame`/`should_freeze_after_network_loss`). 호스트가 순환
  intra-refresh를 켤 때만 멈춤 대신 계속 디코딩한다.

## 측정

### 코덱 행렬 (같은 합성 클립, 1080p60, 180프레임, ffmpeg SSIM)

| 구성 | 목표 | 실제 | 첫/복구 IDR | SSIM 평균 | SSIM 최저 |
| --- | --- | --- | --- | --- | --- |
| H.264 Baseline CAVLC(기존 기본값) | 12.4 Mbps | 11.3 | 87 / 100 KB | 0.9792 | 0.8905 |
| H.264 High CABAC | 12.4 | 10.5 | 57 / 65 | 0.9832 | 0.8909 |
| **HEVC (min intra QP 28, VBV 2f)** | 12.4 | 12.4 | 110 / 112 | 0.9884 | 0.9706 |
| H.264 Baseline CAVLC | 8.7 | 8.2 | 78 / 90 | 0.9728 | 0.8884 |
| H.264 High CABAC | 8.7 | 7.6 | 49 / 58 | 0.9769 | 0.8884 |
| **HEVC** | 8.7 | 8.65 | 110 / 112 | 0.9847 | 0.9706 |
| H.264 High CABAC | 6.2 | 5.3 | 43 / 50 | 0.9695 | 0.8860 |
| **HEVC** | 6.2 | 6.16 | 110 / 112 | 0.9811 | 0.9706 |
| H.264 High CABAC | 4.4 | 3.6 | 42 / 45 | 0.9585 | 0.8854 |
| **HEVC** | 4.4 | 4.34 | 110 / 111 | 0.9768 | 0.9700 |

- HEVC 8.7 Mbps가 기존 기본값(H.264 Baseline 11.3 Mbps)보다 평균·최프레임 모두
  좋다: **같은 화질에 약 25–35% 적은 비트**. 새 기본 시작 비트레이트는 H.264의 70%다
  (1080p60 12.4 → 8.9 Mbps).
- HEVC 튜닝의 근거: 프리셋 RC + 1프레임 VBV → IDR 907 KB·복구 IDR 574 KB·실제 6.8 Mbps
  (목표 6.2); intra QP 하한 28 → IDR 110 KB지만 실제 9.1 Mbps; 여기에 2프레임 VBV →
  실제 5.8 Mbps. H.264 High/CABAC은 Baseline/CAVLC보다 모든 행에서 작은 IDR·낮은
  비트레이트·높은 SSIM이다. `nvenc::rate_diagnostics`에 기록돼 있다.
- 인코딩 시간(릴리스 프로파일, 1080p60, 변환 포함): H.264 High avg 2.96 ms / p95
  3.10 ms, HEVC avg 3.34 ms / p95 3.47 ms. 예산 16.7 ms.

### 라이브 컴포지터 스모크 (`recovery_smoke`, Hyprland 출력 캡처 + 루프백 뷰어)

HEVC(기본값), H.264 고정, HEVC + intra-refresh 세 가지로 각각 통과:

- 첫 AU는 random access이고 설정 패킷(`CF2`/`CFG`)이 먼저 도착한다. 첫 AU 크기는
  튜닝 전 151 KB → 튜닝 후 35 KB(HEVC), H.264 High 27 KB.
- `NAK`(과거 AU 0번 조각) → 호스트가 같은 평문을 재전송(뷰어 중복 수신 확인).
- `IDR` 요청 → 실제 IDR 1개 + 설정 패킷 재전송.
- 손실 피드백 2창마다 −20%: 8.89 → 7.11 → 5.69 Mbps, 패리티 2 → 3 → 4.
- `BYE`로 정상 종료.

기존 `stream_smoke`도 통과(HEVC). 단위 테스트: 호스트 457개 통과·5개 ignored
(기준 433·2), 뷰어 299개 통과, `cargo clippy -D warnings` 양쪽 통과. NVENC 하드웨어 테스트는 한 번에
하나씩만 돈다(`hardware_guard`; 병행 시 `cuCtxCreate`가 가끔 OOM으로 실패했다).

## 검증 경계 (하지 않은 것)

- 실기기: Fold 8을 포함한 어떤 Android 기기에서도 새 Linux Host를 받아 보지 않았다.
  HEVC 디코더 경로 자체는 macOS Host가 9월부터 같은 뷰어 앱에 보내는 것이지만,
  Linux가 보내는 HEVC(`c2.qti.hevc.decoder.low_latency`, High/CABAC H.264)의
  복구·발열·접힘 전환은 기기에서 봐야 한다.
- Windows Host는 같은 결함(1·2번)을 갖지만 이 환경에서 컴파일·테스트할 수 없어
  그대로다. `media_retransmit`·`media_adaptive`·`fec`·`media_pacing`은 공용 모듈이라
  연결만 남는다.
- macOS의 11/24 혼잡 붕괴 수정은 Swift 툴체인 없는 머신이라 여전히 미컴파일이다.
- intra-refresh + 뷰어 피드스루는 기본 꺼짐이다. 켜려면 호스트에서
  `LEFTCAR_LINUX_INTRA_REFRESH=1`과 새 뷰어 APK가 같이 필요하다(아래).

## Android 폴더블 에뮬레이터 후속 검증

API 35의 7.6인치 폴더블 프로필에서 내부용 APK와 합성 화면을 사용했다. Linux Host는 Wayland 캡처 입력만 합성 프레임으로 바꾼 루프백 시험용 빌드다. 페어링, 화면 승인, NVENC 인코딩, 암호화된 UDP 전송, Android 렌더러는 제품 경로를 탔다. 실제 모니터나 로컬 데스크톱을 캡처하지 않았다.

| 검사 | 관찰 |
| --- | --- |
| 화면 승인 | 코드로 페어링한 뒤에도 화면은 보이지 않았다. Host에서 승인하고 목록을 새로고침하니 합성 화면을 열 수 있었다. |
| H.264 접힘·펼침 | 접힘(폭 884px 강제), 펼침(1768px), 다시 접힘에서 움직이는 패턴을 확인했다. 폭 강제는 커버 레이아웃을 재현한 것이며 Fold 8 패널 전환을 검증한 것은 아니다. |
| H.264 영상 UDP 일시 차단 | 에뮬레이터 안에서 영상 포트만 차단했다. 마지막 프레임을 유지했고 차단을 풀자 같은 Activity에서 화면 움직임이 돌아왔다. 실제 WAN, NAT 통과, 망 전환은 검증하지 않았다. |
| HEVC 코덱 설정 | Host가 인코딩한 합성 영상 180장을 NDK Surface 프로브로 재생했다. VPS·SPS·PPS를 세 버퍼로 넘기면 `-10000`과 출력 0장, Annex-B 순서대로 `csd-0`에 넣으면 180장과 EOS였다. 앱의 Android 디코더도 `csd-0` 하나로 바꾸고 NDK 호출 경계에 회귀 테스트를 추가했다. |
| HEVC 앱 스트림 | 수정 APK에서도 Goldfish HEVC 디코더의 초기 입력 슬롯 부족과 렌더 복구 반복으로 지속 재생에 실패했다. 임시 시작 대기 확대는 일부 프레임만 표시했다. 대기 시간은 제품 코드에서 바꾸지 않았으며, 에뮬레이터 전체 경로는 H.264로 검증했다. |

현재 Viewer의 «내 작업 공간» 탭은 별도 로그인 세션을 열지 않는다. Linux에서 로컬 화면을 쓰지 않는 작업 공간은 전용 Wayland 컴포지터와 그 세션 안의 Host로 구성하는 편이 맞다. 계정과 파일도 분리하려면 원격 전용 OS 계정을 추가한다. macOS의 현재 `CGVirtualDisplay`는 같은 로그인 세션의 확장 화면이다. 로컬 데스크톱과 세션 자체를 나누려면 별도 macOS VM 안에서 Host를 실행하는 경로부터 검증한다. 이번 검증에서 계정이나 가상 디스플레이를 생성하지 않았다.

## 운영 변수

| 변수 | 값 | 뜻 |
| --- | --- | --- |
| `LEFTCAR_LINUX_CODEC` | `auto`(기본) | NVENC HEVC → NVENC H.264 High → OpenH264 H.264 |
| | `h264` / `hevc` | 코덱 고정. `hevc`가 실패하면 세션 오류 |
| `LEFTCAR_LINUX_ENCODER` | `auto`(기본) / `hardware` / `software` | 기존. `software`는 항상 H.264 Baseline |
| `LEFTCAR_LINUX_INTRA_REFRESH` | `0`(기본) / `1` | 순환 intra-refresh + `LSI1` 통지. 새 뷰어는 손실에 멈추지 않고 계속 디코딩 |

결과는 stats의 `encoder_id`(`nvenc-hevc`/`nvenc`/`openh264`), `encoder_profile`,
`current_bitrate`, `udp_send_retries`, `recovery_requests_suppressed`,
`recovery_keyframes`와 `linux_encoder_selected`·`linux_media_adaptive` 로그로 본다.

## 다음에 할 검증 (Fold 8)

1. adb로 모델·패널·주사율·코덱 목록 확인(`getprop ro.product.model`, `wm size`,
   `dumpsys display`, `dumpsys media.player`의 `c2.qti.hevc.decoder`).
2. 새 Linux Host + 기존 APK로 1080p60 HEVC 세션: `adb logcat -s Leftcar LeftcarStream`에서
   `Creating Hevc AndroidDecoder`, IDR 수신, NACK heal 로그.
3. 커버 ↔ 내부 화면 전환 중 Surface 크기 변화와 프레임 지속 여부.
4. `LEFTCAR_LINUX_INTRA_REFRESH=1` + 새 APK로 손실 구간의 체감(멈춤 없음 vs 일시적
   아티팩트)을 A/B.
