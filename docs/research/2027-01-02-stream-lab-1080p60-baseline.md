# 스트림 랩 1080p60 내부 기준선 (2027-01-02)

작성일: 2027-01-02. 기준 소스는 `ebf7b7b` 위의 작업 트리다(미커밋 변경 포함, Host crate는 HEAD와 같다).
측정에는 같은 날 추가한 [스트림 랩](../../tools/stream-lab/README.md)을 썼다. 기기 없이 한 머신
안에서 Linux Host → Android Viewer 스트림을 돌린 결과라서 **에뮬레이터 수준(E4)** 이다. Galaxy XR
실기기 실측이 아니다.

## 환경

| 항목 | 값 |
| --- | --- |
| 머신 | AMD Ryzen 9 9950X(16코어 32스레드), 60GB, Arch, 커널 7.2.8-9-omarchy |
| GPU | Radeon AI PRO R9700(Navi 48) + Radeon 610M, mesa 26.2.5. NVIDIA 드라이버 없음 |
| 배경 부하 | macOS KVM 게스트(8vCPU, 10GB, 약 145% CPU) 상주. R9700을 쓰는 컨테이너 2개(`llm-radiance-r9700`, `llm-r9700-swap-muse`) 상주. 측정 중 LLM 호출은 없었다 |
| 화면 소스 | 격리 Sway 작업 공간 `HEADLESS-1` 1920×1080@60(pixman 합성). mpv `wlshm` 전체화면 60초 클립 반복. A구간(0–30초) `testsrc2`, B구간(30–60초) `mandelbrot` |
| Host | `leftcar-hostd` release, sha256 `5390bad7…`. `vaapi` `constrained_baseline` `lowLatency`, `wlrootsScreencopy` |
| Viewer | APK 0.1.16(versionCode 20), sha256 `06fd9134…`, 소스 스냅샷 `77eac396…`. 에뮬레이터 `leftcar-perf`(API 35 x86_64, ARM 변환), GPU `swiftshader_indirect` |
| 네트워크 | 에뮬레이터 NAT(콘솔 `redir udp:5001`). 수신 RTT 0–1ms(최대 3ms). 손실·지연 주입 없음 |

전력과 온도는 기록하지 않았다.

## 절차

- `bash tools/stream-lab/lab.sh run --rounds 5 --duration 180 --warmup 30`
- 라운드마다 클립을 0초부터 다시 재생하고 1Hz로 `leftcar-cli status`를 180표본 남겼다. 라운드 시작과
  끝에 Host 로그의 `linux_media_pacing` 누적 카운터를 스냅샷했다.
- 판정은 `tools/stream-gate.py --min-short-side 1080 --fps-target 60`이다.
- 원시 파일은 `~/.local/share/leftcar-stream-lab/runs/baseline-1080p60-20270102-125132/`에 있다.

## 결과

5라운드 모두 세션이 끊기지 않았다(표본 900/900, 오류 0). 5라운드 동안 46,558 AU를 보냈다.

| 구간(450표본) | Host fps p50/p95 | Viewer fps p50/p95 | kbps p50/p95 | 캡처 ms p50/p95 | 변환·인코딩 ms p50/p95 | 배출 ms p50/p95 | AU KB p50/p95 |
| --- | --- | --- | --- | --- | --- | --- | --- |
| A `testsrc2` | 54 / 58 | 54 / 58 | 21,675 / 22,786 | 3.0 / 17.6 | 5.9 / 7.0 | 6.1 / 8.1 | 48.7 / 60.8 |
| B `mandelbrot` | 52 / 55 | 52 / 55 | 20,831 / 21,951 | 3.3 / 17.5 | 5.8 / 6.8 | 6.1 / 13.4 | 48.9 / 92.2 |

값은 1Hz 스냅샷의 분위수다. 시간 값은 그 초의 "마지막 프레임"이다.

| 라운드 | AU/s | 배출 sleep 비율 | 프레임 갭 | 복구 IDR | 미완성 AU | NACK 재전송 | 송신 실패 | 새 최대 AU 배출 | gate |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| 1 | 51.7 | 29.9% | 1 | 1 | 2 | 42 | 0 | – | FAIL(loss, recovery-budget) |
| 2 | 51.9 | 29.9% | 0 | 0 | 0 | 0 | 0 | – | UNKNOWN(render) |
| 3 | 51.6 | 29.8% | 0 | 0 | 0 | 0 | 0 | 38.1ms | UNKNOWN(render) |
| 4 | 51.8 | 29.9% | 1 | 1 | 0 | 78 | 0 | – | FAIL(loss, recovery-budget) |
| 5 | 51.7 | 29.8% | 0 | 0 | 0 | 0 | 0 | – | UNKNOWN(render) |

- 적응 비트레이트는 18.66Mbps에서 멈춰 있었다(900표본 모두 같음). 와이어 21Mbps는 패리티·헤더를 더한 값이다.
- Viewer는 Host를 그대로 따라갔다. viewer fps가 host fps와 같고 logcat의 `outputDrops`·`staleInputDrops`는 0이었다.
- 세션 최댓값(5라운드 끝): 배출 38.1ms, 캡처 대기 19.8ms, 변환·인코딩 12.6ms.
- `render` 게이트는 모든 라운드 `UNKNOWN`이다. Linux Host가 `captureFps`를 항상 0으로 보고해서
  움직임 표본이 0개가 된다.

## 읽은 것

- **캡처 스레드 한 프레임이 예산에 꽉 찼다.** 캡처 → 변환·인코딩 → 배출이 한 스레드에서 직렬이고,
  p50 합이 3.0 + 5.9 + 6.1 = 15.0ms다(예산 16.7ms). 그래서 60fps가 아니라 52–54fps다.
- **배출이 가장 크다.** 배출 sleep이 벽시계의 29.8%다. AU가 49KB(조각 29개, 패리티 7개)라
  8패킷 버스트 사이의 1ms 쉼과 신용 대기가 프레임마다 6ms가 된다. B구간은 AU p95가 92KB(최대
  170KB)라 배출 p95가 13.4ms까지 벌어진다.
- **캡처 대기 p95가 17.5ms다.** 자유 주행 캡처가 컴포저 주기와 위상이 어긋나면 한 주기 전체를
  기다리는 프레임이 있다.
- **에뮬레이터 경로에서 손실이 가끔 난다.** 라운드 1과 4에 프레임 갭이 1건씩 있었다. NACK 재전송이
  42·78패킷 뒤따랐고 복구 IDR이 1회씩 있었다. 원인은 밝히지 않았다(에뮬레이터 NAT나 수신 소켓
  버퍼가 후보).

## 검증 경계 (하지 않은 것)

- Galaxy XR에서 재지 않았다. 에뮬레이터의 MediaCodec(goldfish)과 프레임 페이싱은 다르다.
- 실제 Hyprland(GPU) 화면을 캡처하지 않았다. pixman 합성이라 GPU→CPU 읽기 비용이 빠져 있다.
- 1080p60 한 가지고, 다중 창·HEVC·손실 주입은 돌리지 않았다.
- 스냅샷은 1Hz 표본이다. 프레임별 분포가 아니다.

## 다음에 할 검증

이 랩에서 같은 절차로 A/B한다. 후보는 송신 스레드 분리, VAAPI HEVC·High 프로필, `*P95Us` 통계를
실제 분위수로 바꾸는 작업이다. 실기기 기준선은 헤드셋을 연결할 수 있을 때 `tools/stream-lab`의
수집기와 `tools/stream-gate.py`를 그대로 쓴다.
