# Leftcar network throughput lab

실제 Host 전송 정책(`media_pacing`, `media_adaptive`, `media_retransmit`, `fec`, `wire`)과
Viewer 복구 경로(`android-viewer`의 `media_datagram`)를 합성 링크에 연결해
네트워크 처리량별 동작을 반복 실행하는 로컬 테스트 환경이다. 기기, Mac, CI 없이
실행되며 카메라·인코더·디코더·화면 표시는 합성으로 대체한다.

## 실행

```bash
cargo run --release --manifest-path tools/network-lab/Cargo.toml -- \
  --rates 2,3,5,8,12,20,50 --rtt-ms 40 --duration 25
```

단일 링크와 손실·지터 조건:

```bash
cargo run --release --manifest-path tools/network-lab/Cargo.toml -- \
  --rate-mbps 5 --rtt-ms 80 --jitter-ms 10 --loss-ppt 1 --buffer-ms 120 --duration 30
```

전체 지표를 JSON으로 받으려면 `--json`을 붙인다.

| 옵션 | 기본값 | 의미 |
| --- | --- | --- |
| `--rates` | `3,5,8,12,20,50` | 쉼표로 구분한 링크 처리량 목록(Mbps) |
| `--rate-mbps` | — | 단일 링크 처리량(Mbps). `--rates`보다 우선 |
| `--rtt-ms` | `40` | 왕복 지연(ms). 매체 단방향 지연은 절반 |
| `--jitter-ms` | `0` | 패킷마다 추가되는 0..N ms 지터 |
| `--loss-ppt` | `0` | 패킷 손실률(%). 1이면 1% |
| `--buffer-ms` | `120` | 링크 버퍼가 허용하는 최대 대기 지연. 초과 패킷은 tail drop |
| `--duration` | `20` | 시뮬레이션 시간(초) |
| `--fps` | `60` | 스트림 목표 fps |
| `--width` / `--height` | `1920` / `1080` | 인코더 해상도. 시작 비트레이트 계산에 사용 |
| `--codec` | `h264` | `h264` 또는 `hevc` |
| `--gop` | `120` | 주기적 키프레임 간격(프레임) |

## 출력

기본 표의 각 열:

- `link`: 링크 처리량(Mbps)
- `initMb` / `finalMb` / `steadyMb`: 시작 비트레이트, 종료 비트레이트, 마지막 구간(기본 25%, 최대 10초) 평균 비트레이트
- `goodput`: 마지막 구간에서 뷰어까지 실제 도착한 와이어 처리량(Mbps)
- `fps` / `steady`: 전체 평균과 마지막 구간 평균 렌더 fps
- `freeze`: 마지막 구간에서 키프레임을 기다리며 멈춘 시간(ms)
- `zero`: 마지막 구간 중 렌더 프레임이 0이었던 초 수
- `gapMs`: 가장 길게 렌더 프레임이 끊긴 시간(ms)
- `gaps`: 네트워크 손실로 기록된 프레임 갭 수
- `nack` / `heal`: 보낸 NACK 메시지 수와 재전송으로 복구된 AU 수
- `idr`: 요청이 수락되어 전송된 복구 키프레임 수

JSON은 링크 큐/손실 드롭, FEC 복구 조각, NACK 미스, 완성되지 못한 AU, 최대 큐 대기 시간을 포함한다.

## 모델

- 합성 프레임은 현재 적응 비트레이트에 맞춘 크기로 목표 fps에 맞춰 생성하며 `--gop`마다 키프레임이 크다.
- 패킷은 원격 MTU(1,200바이트 평문)로 분할하고 실제 FEC 패리티·재전송 링 버퍼·페이서를 사용한다.
- 링크는 용량별 직렬화 시간을 계산하는 단일 병목 큐이며, `--buffer-ms`를 넘는 대기는 고정 tail drop이고 `--loss-ppt`로 임의 손실을 추가한다. 암호화는 계산하지 않고 AEAD 24바이트 길이만 반영한다.
- Viewer는 패킷 재조립, FEC 복구, 프레임 갭/고정, NACK 재요청, IDR 요청, 1초 피드백을 실제 정책 코드로 처리한다. 역방향 제어 패킷은 대역폭 제한 없이 절반 RTT 지연만 받는다.
- 난수 시드는 고정되어 같은 인자에서 같은 결과가 나온다.

## 해석 예시

링크 2~3Mbps에서는 시작 비트레이트와 적응 하한(1080p60 H.264 기준 약 3.1Mbps)이 링크보다 커서 0fps 구간이 남는다. 5Mbps 이상에서는 손실·지연 조건에 따라 적응 비트레이트와 NACK/FEC 복구가 수렴하는지 비교한다. 이 도구는 Rust Host/공용 Viewer 정책을 검증하며 macOS Swift shim의 실제 캡처·인코더·디스플레이 지연은 별도 실기 검증 대상이다.
