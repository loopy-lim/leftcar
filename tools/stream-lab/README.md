# Leftcar 스트림 랩 (내부 테스트 환경)

기기 없이 한 머신 안에서 Linux Host → Android Viewer의 1080p60 스트림을 재현 가능하게
돌리고 기준선을 수집한다. 물리 모니터, 헤드셋, 실제 Wi-Fi를 쓰지 않는다. 빌드 성공이나
Host의 순간 FPS만으로 판정하지 않고 `tools/stream-gate.py`와 1Hz 스냅샷을 함께 남긴다.

## 구성

- **화면 소스**: `tools/linux-workspace.sh`가 여는 격리 Sway 작업 공간(`HEADLESS-1`,
  1920×1080@60, pixman 소프트웨어 합성). 그 위에서 60초 테스트 클립을 mpv(`wlshm`)로
  전체화면 반복 재생한다. 앞 30초(A구간)는 `testsrc2`(움직이는 상자·텍스트), 뒤
  30초(B구간)는 `mandelbrot`(세부 묘사)다. 클립은 없으면 ffmpeg로 만든다.
- **Host**: `leftcar-hostd` release 빌드. 페어링·설정은 랩 디렉터리의 작업 공간 상태에
  남으므로 기존 Host 프로필은 건드리지 않는다. 코덱은 작업 공간 기본값(H.264)이고 AMD
  머신에서는 VAAPI Constrained Baseline이 선택된다.
- **Viewer**: Android 에뮬레이터(AVD `leftcar-perf`, API 35 x86_64)에 설치한 실제 Viewer
  APK. GPU는 `swiftshader_indirect`이고, 에뮬레이터 콘솔의 `redir`로 Host UDP 5001을
  게스트 5001으로 넘긴다. 제어 연결은 게스트가 `10.0.2.2:7777`로 건다.
- **수집**: `collect-status.py`가 1Hz로 `leftcar-cli status`를 JSONL로 남기고, 라운드
  시작·끝에 Host 로그의 `linux_media_pacing` 누적 카운터를 스냅샷한다. logcat은 통째로
  저장한다. 라운드마다 `tools/stream-gate.py`를 돌리고 `summarize.py`가 표로 묶는다.

## 준비

1. Host 바이너리

   ```sh
   cargo build --release --locked --manifest-path apps/host-desktop/src-tauri/Cargo.toml --bin leftcar-hostd --bin leftcar-cli
   ```

2. Viewer APK: `bun run build android-internal`. 산출물은
   `apps/viewer-expo/android/app/build/outputs/apk/release/app-release.apk`이고, 다른 경로는
   `LEFTCAR_APK`로 지정한다.

3. sway: 시스템에 없으면 `lab.sh sway-prefix`가 Arch 패키지(sway, wlroots, libliftoff)를
   pacman 동기화 DB의 sha256으로 확인해 랩 디렉터리에 푼다. root 권한은 필요 없다.

4. 에뮬레이터: `ANDROID_HOME`의 SDK(`emulator`, `platform-tools`)와 AVD `leftcar-perf`
   (API 35 google_apis x86_64, 1080×2400, 4코어, 3GB). 다른 AVD는 `LEFTCAR_LAB_AVD`로
   지정한다. KVM이 필요하다. AVD 로캘은 영어(`en`)이어야 한다. 페어링 자동화가 영어 UI
   글자를 누르기 때문이고, 뷰어의 언어 버튼으로 한국어를 골라도 같다.

빌드나 cargo·gradle가 돌고 있는 동안은 실행하지 않는다. `preflight`가 이를 검사한다.

## 실행

```sh
export ANDROID_HOME=$HOME/Android/Sdk
bash tools/stream-lab/lab.sh up
bash tools/stream-lab/lab.sh run --rounds 5 --duration 180
bash tools/stream-lab/lab.sh down
```

| 명령 | 할 일 |
| --- | --- |
| `preflight` | 바이너리·도구·빌드 여부 확인 |
| `sway-prefix` | sway를 랩 디렉터리에 설치 |
| `emulator` | 에뮬레이터만 띄우기 |
| `install-apk` | Viewer APK 설치(에뮬레이터 필요) |
| `up` | 작업 공간 Host, 테스트 클립, 에뮬레이터를 띄우고 페어링·화면 열기까지 |
| `pair` | 페어링 코드로 Viewer와 Host 연결. Host 식별 키가 바뀌면 저장된 주소를 지우고 다시 한다 |
| `run` | 워밍업 뒤 라운드만큼 수집(`--rounds`, `--duration`, `--warmup`, `--output`, `--teardown`) |
| `status` | 실행 상태와 현재 세션 |
| `down` | 에뮬레이터, 클립, 작업 공간 Host 종료 |

처음에는 `emulator` → `install-apk` → `up` 순서로 설치한다. 페어링은 Viewer UI를 adb로
조작하므로 화면 구성이 바뀌면 `pair`의 선택자를 맞춰야 한다. `--output`은 빈 디렉터리를
가리킨다. 이미 라운드 파일이 있으면 거절한다.

## 출력

`run`은 라운드마다 `round-N.status.jsonl`, `round-N.pacing.*.json`, `round-N.gate.json`,
`round-N.meta.json`을 남기고 `summary.txt`·`summary.json`·`logcat.txt`을 더한다. 표의
값은 1Hz 스냅샷의 p50/p95다.

- `host fps` / `viewer fps`: Host가 1초 동안 보낸 AU 수와 Viewer가 피드백한 표시 fps
- `kbps`: 와이어 비트레이트(패리티·헤더 포함)
- `capture ms` / `encode ms` / `send ms`: 마지막 프레임의 캡처 대기, 색 변환+인코딩, 페이싱 배출 시간
- `AU KB`: 마지막 AU 크기
- `gaps`, `idr`, `incomplete`, `nack`, `sendFail`, `floor`: 라운드 동안 각 카운터의 증가분
- `au/s`, `pacedShare`: 초당 AU 수와 캡처 스레드가 배출 sleep에 쓴 시간의 비율
- `newMaxDrainMs`: 그 라운드에서 갱신된 가장 긴 AU 배출 시간
- `gate`: `stream-gate.py` 판정(`--min-short-side 1080 --fps-target 60`)

## 해석

- 캡처 스레드는 한 라운드 프레임마다 캡처 → 변환·인코딩 → 배출을 직렬로 한다. 세 시간의
  p50 합이 16.7ms에 가까워지면 Host fps가 떨어진다. 어느 항목이 커졌는지로 병목을 나눈다.
- VAAPI·NVENC 경로는 CBR이다. A·B구간의 비트레이트와 AU 크기는 비슷하고 화질이 달라진다.
- `render` 게이트는 Linux Host가 `captureFps`를 항상 0으로 보고해 `UNKNOWN`이다. Host
  fps와 viewer fps를 표에서 직접 본다.
- 상태의 `*P95Us` 필드는 실제로는 세션 최댓값이라 분포로 쓰지 않는다.

## 한계

- 에뮬레이터의 MediaCodec(goldfish)과 프레임 페이싱은 Galaxy XR과 다르다. 뷰어 쪽 지연과
  표시 품질 수치는 실기기 실측을 대신하지 않는다.
- pixman 합성이라 실제 Hyprland(GPU) 화면을 캡처할 때 드는 GPU→CPU 읽기 비용이 빠진다.
- 스냅샷은 1Hz 표본이고 시간 값은 "마지막 프레임"이다. 분포가 아니라 흐름을 본다.
- 같은 머신 에뮬레이터라 네트워크 손실·지연이 없다(RTT 0~1ms). 손실·혼잡은
  `tools/network-lab`에서 따로 본다.
