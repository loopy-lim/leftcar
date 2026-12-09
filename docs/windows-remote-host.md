# Windows Host 구현과 검증

최초 검토는 2026-08-22, 2026-10-13에 정책을 현재 소스와 맞췄다. 이 문서는 2026-12-09 기준이다.

Windows x64 PC를 Leftcar Host로 써서 Android Viewer에서 화면을 보고 키보드·마우스로 조작하는 경로의 구현 범위와 검증 경계를 적는다. 구현과 CI 빌드는 됐고 물리 수용(아래 8항목)은 하지 않았다.

## 지원 범위

| 영역 | 구현 | 실패 처리 |
| --- | --- | --- |
| Host 앱 | 다른 플랫폼과 같은 Tauri 2 앱. mDNS·QR 페어링·제어 서버 | Windows backend 초기화에 실패하면 테스트 backend로 대체하지 않고 앱 시작을 실패시킨다 |
| 화면 목록 | `EnumDisplayMonitors`의 활성 물리 디스플레이 | 캡처 직전에 승인된 source ID를 다시 찾고 hot-plug나 모호한 식별자는 거절한다 |
| 캡처 | `IGraphicsCaptureItemInterop::CreateForMonitor` + WGC `CreateFreeThreaded` frame pool | 5초 안에 첫 frame이 없거나 resize·recreate에 실패하면 세션 오류 |
| 인코딩 | WGC D3D11 texture → `MFCreateDXGISurfaceBuffer` → `IMFDXGIDeviceManager`에 연결된 Media Foundation 하드웨어 H.264 MFT | `MFT_ENUM_FLAG_HARDWARE`나 ARGB32 texture 입력 경로가 없으면 실패. CPU readback이나 소프트웨어 폴백은 없다 |
| 미디어 | SPS/PPS `CFG`, Annex-B H.264. 사설·루프백·link-local IPv4 평문 예산 1,400B, 나머지 경로 1,200B에 AEAD와 FEC 부가 바이트를 반영한 UDP 또는 USB AOAP 프레임 | 출력이 깨지거나 조각이 넘치면 실패. 송신 큐가 드롭하면 IDR을 요청한다 |
| 입력 | 인증된 UDP → 별도 worker → `SendInput` | 기기별 저장된 허용·명시 거부와 OS 권한을 적용한다. 세션 OFF나 종료 때 눌린 키·버튼을 모두 뗀다 |
| 패키지 | Windows x64 current-user NSIS 설치 파일 | Release 워크플로가 만들어 공개 릴리스에 올린다. `WINDOWS_CERTIFICATE_BASE64` 시크릿이 있을 때만 서명한다. v0.1.16까지는 미서명이다 |

Windows Graphics Capture의 monitor 생성 API는 Windows 10 version 1903부터 있다. 그래서 Leftcar Windows Host의 최소 기준도 Windows 10 1903이다.

## 외부망 피드백과 남은 격차

구현은 LCF1 통계와 LCP1→LCP2 탐침 응답을 처리한다. 인증된 같은 IP의 Viewer 제어 송신 포트에 응답하면서 영상 목적지는 유지하고 AEAD 송신 카운터를 공유한다. 이것만으로 NACK 재전송 링이나 Media Foundation의 동적 비트레이트 조정이 생기지는 않는다. 오디오와 커서의 동등성, 실제 NAT·GPU·장시간 성능은 후속 검증이다. 비교와 수정 근거는 [프로젝트 비교](research/2026-10-13-project-comparison.md)에 있다.

## 입력 지연 정책

- Android Viewer는 포인터 위치를 영상 FPS의 2배로 보낸다. 30fps→60Hz, 60fps→120Hz, 90fps→180Hz이고 범위는 30–240Hz다.
- pointer move는 최신 좌표만 남기고 reliable 큐를 막지 않는다.
- key, button, wheel, release-all은 순서 번호와 인증된 ACK를 쓰고 20ms 간격으로 재시도한다.
- Windows 입력 worker는 WGC·Media Foundation worker와 분리한다. 캡처나 인코더가 늦어져도 UDP 입력이나 USB AOAP 입력의 수신과 ACK가 같은 큐에서 기다리지 않는다.
- absolute pointer 좌표는 선택한 monitor 좌표를 Windows virtual desktop 좌표로 바꾼다. 다중 DPI·회전·배율의 물리 검증은 E6 항목으로 남아 있다.

`SendInput`은 UIPI의 적용을 받는다. 일반 권한 Leftcar Host는 같거나 낮은 무결성 수준의 앱만 조종할 수 있고 관리자 권한 앱에는 입력을 넣을 수 없다. Leftcar는 이 제한을 우회하거나 자동으로 관리자 권한을 요구하지 않는다. `SendInput`은 현재 keyboard state를 초기화하지 않으므로 Leftcar가 실제로 누른 down 전환만 추적하고 Control OFF나 종료 때 그것만 뗀다.

## Viewer와 Host의 capability 협상

`getCatalog` 응답에 아래가 들어간다.

```json
{
  "platform": "windows",
  "captureBackends": [
    {
      "id": "windowsGraphicsCapture",
      "label": "Windows Graphics Capture",
      "hint": "권장 · Media Foundation 하드웨어 H.264"
    }
  ],
  "displays": []
}
```

Viewer는 목록의 첫 backend를 기본으로 쓴다. Windows 연결에서 macOS 전용 `screenCaptureKit` 문자열을 보내지 않는다. 옛 Host에 연결할 때만 ScreenCaptureKit fallback 표시를 쓴다.

## 빌드와 CI

Windows PC에서는 아래와 같이 한다.

```text
bun install --frozen-lockfile
cargo test --manifest-path apps/host-desktop/src-tauri/Cargo.toml
cargo clippy --manifest-path apps/host-desktop/src-tauri/Cargo.toml --all-targets -- -D warnings
bun run --cwd apps/host-desktop tauri build
```

CI의 Windows 잡은 windows-latest에서 같은 테스트와 clippy를 돌린다. 미서명 NSIS `*-setup.exe`는 Release 워크플로(태그 push 또는 수동 실행)가 만든다. 설치 모드는 current-user라 관리자 권한이 필요 없다.

macOS에서 할 수 있는 소스 수준 검증은 아래와 같다.

```text
rustup target add x86_64-pc-windows-msvc
RC=/path/to/x86_64-w64-mingw32-windres \
  cargo check --manifest-path apps/host-desktop/src-tauri/Cargo.toml \
  --target x86_64-pc-windows-msvc --lib
```

이 교차 `cargo check`는 Windows API 심볼과 타입, cfg 경로를 검증할 뿐 WGC frame, GPU 코덱 선택, USB AOAP 물리 링크, 설치 파일 실행은 증명하지 않는다.

## 물리 Windows 수용 기준

1. Intel·AMD·NVIDIA GPU별로 실제 선택된 H.264 MFT identity를 기록하고 소프트웨어 인코더가 아님을 확인한다.
2. 1080p60 단일 스트림과 1080p30 네 스트림에서 첫 화면, FPS, bitrate, drop, CPU·GPU 사용량을 기록한다.
3. display resize, mode change, hot-plug, sleep/wake, source close에서 crash 없이 세션 오류나 재시작으로 수렴해야 한다.
4. Windows→Android 실제 화면 전달, IDR 복구, Viewer 종료의 E6 시나리오를 수행한다.
5. 60fps·90fps에서 포인터 전송률 120·180Hz와 입력 p50·p95를 잰다.
6. 일반 앱과 관리자 앱을 각각 조작해 UIPI 제한이 UI 진단과 맞는지 확인한다.
7. 여러 모니터의 네 모서리, 음수 origin, 서로 다른 DPI 배율, 화면 회전에서 포인터 오차를 잰다.
8. 입력 데이터그램 5% 손실과 500ms 단절 뒤 눌린 키·버튼이 없어야 하고 30분 soak에서 handle과 메모리가 늘지 않아야 한다(2026-09-13 기준).

실제 Windows installer, AOAP 핸드셰이크, WGC frame과 GPU MFT identity, E6·E7 결과는 Windows 머신과 폰을 연결한 뒤에만 달성으로 바꾼다.

## 공식 근거

- [Microsoft: Screen capture](https://learn.microsoft.com/en-us/windows/uwp/audio-video-camera/screen-capture)
- [Microsoft: IGraphicsCaptureItemInterop::CreateForMonitor](https://learn.microsoft.com/en-us/windows/win32/api/windows.graphics.capture.interop/nf-windows-graphics-capture-interop-igraphicscaptureiteminterop-createformonitor)
- [Microsoft: H.264 Video Encoder](https://learn.microsoft.com/en-us/windows/win32/medfound/h-264-video-encoder)
- [Microsoft: MFT enumeration flags](https://learn.microsoft.com/en-us/windows/win32/api/mfapi/ne-mfapi-_mft_enum_flag)
- [Microsoft: SendInput](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-sendinput)
- [Tauri: Platform-specific configuration](https://v2.tauri.app/reference/config/#platform-specific-configuration)
- [Tauri: Windows installer](https://v2.tauri.app/distribute/windows-installer/)
