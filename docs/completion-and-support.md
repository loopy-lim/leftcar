# 지원 범위와 완료 기준

기준일: 2026-12-09. 기준 소스는 30e020e(v0.1.16 릴리스 줄기를 main에 합침)다.

이 문서는 세 가지를 구분해서 답한다. 공개 파일, 개발 소스, 로컬 패키지와 실기기 결과는 각각 다른 대상이다. 과거 실측을 현재 소스의 완료 증거로 옮기지 않는다. 날짜별 실측은 [구현 증거](EVIDENCE.md)에 있다.

## 첫 안정화 대상

첫 안정화 대상은 **macOS arm64 Host + Android arm64 Viewer + 같은 LAN + 승인한 디스플레이 + H.264 단일 화면**이다. 1080p60에서 실제 영상 연결·정지·재연결을 세 번 확인한 다음 1440p·4K·다중 창과 장시간 조건으로 넓힌다. 이는 검증을 시작할 조합이고 현재 실기기 합격 선언이 아니다.

## 완료 단계

| 단계 | 닫아야 할 조건 | 현재(2026-12-09) |
| --- | --- | --- |
| 코드 통합 | 회귀·타입·구조·React Doctor·플랫폼 CI | 로컬 검증 통과. 타입 검사, Vitest 89개 파일 1,078개, 계약 4개, 구조 검사(TS·Kotlin·Rust), React Doctor 100/100, UI 회귀 전부, Rust 워크스페이스 720개와 Host crate 480개, clippy. NVENC·NVDEC 하드웨어 테스트는 라이브러리를 가린 상태에서 건너뛰었다. Android JVM 테스트는 로컬에서 돌리지 않았고 CI `android` 잡이 실행한다. 30e020e의 원격 CI는 아직 돌지 않았다 |
| 내부 패키지 | 같은 source snapshot의 Host·Viewer, 내장 shim·JS·native·ABI·서명 검사 | v0.1.16 파일을 GitHub Actions가 같은 커밋으로 만들었다. 기기 설치와 덮어쓰기는 이번에 검증하지 않았다 |
| 실사용 수용 | 그 패키지로 제어·미디어·입력·복구·장시간 시험 | 최신 후보의 실제 영상 연결과 10분·30분 검사는 끝나지 않았다 |
| 공개 릴리스 | 검증한 지원 조합, 배포용 서명·업데이트·복구·문서 | v0.1.16 공개. macOS는 서명·공증, Windows·Linux는 미서명, Android는 내부 디버그 키다 |

## 플랫폼별 상태

| 항목 | 구현 | 검증 |
| --- | --- | --- |
| 디스플레이 캡처 | macOS(ScreenCaptureKit, `CGDisplayStream`), Windows(WGC + Media Foundation H.264), Linux(wlr-screencopy + NVENC 또는 OpenH264) | 최신 패키지에서 승인한 화면만 전달되는지 확인해야 한다 |
| 앱 창 단독 캡처 | 없음. 후속 목표 | 지원하지 않는다 |
| 데스크톱 뷰어(데스크톱 앱에 내장) | Linux는 허브에서 화면마다 스트림 창을 연다. macOS·Windows는 허브(컴퓨터·화면 목록)까지고 화면 열기는 아직 지원하지 않는다 | 2026-12-06에 같은 Linux 머신의 격리된 Host와 페어링·영상·입력·제어 반납을 확인했다([기록](EVIDENCE.md#tauri-내장-데스크톱-뷰어--2026-12-06)). 서로 다른 두 컴퓨터 사이와 macOS·Windows 실행은 미검증이다 |
| Linux Host | Wayland(wlroots 계열) 전용. 코덱 자동 선택(NVENC HEVC, NVENC H.264 High, OpenH264 순서), IDR 복구, NACK 재전송 링, 적응 비트레이트·FEC, wlr 가상 포인터·키보드. USB·오디오·확장 화면은 없다([계획](plans/2026-11-01-linux-host.md), [NVENC](plans/2026-11-02-linux-nvenc-60fps.md), [미디어 연구](research/2026-12-05-linux-media-recovery-adaptive.md)) | Hyprland 0.56에서 1080p60 인코더 스루풋 평균 5.4ms를 측정했다. 복구·적응·HEVC는 합성 클립, 루프백 스모크, 폴더블 에뮬레이터의 H.264까지만 확인했다. 실제 Android 기기로 페어링·영상·입력과 HEVC 재생은 받지 않았다. 2026-12-06 빌드는 XRGB8888만 내놓는 sway 출력을 캡처하지 못했고, 작업 공간 검증에서는 Sway의 HEADLESS-1을 열었다 |
| Linux 작업 공간 런처 | `tools/linux-workspace.sh`가 물리 모니터를 캡처하지 않는 Sway 세션과 그 세션 전용 Host를 띄운다([문서](linux-workspace.md)) | Sway 방식은 API 35 폴더블 에뮬레이터에서 H.264 합성 화면까지 확인했다. `--hyprland`는 실물 Mac에서 H.264 테스트 영상 수신까지 확인했다. Fold 8과 공용 인터넷 경로는 미검증이다 |
| Linux Host 패키지 | `bun run build host-linux-internal`으로 x64 deb과 AppImage를 만든다. Host·내장 뷰어·`leftcar-cli`가 한 패키지다 | v0.1.16에 미서명 프리뷰로 공개했다. GNOME(Mutter)·X11은 지원하지 않고 소프트웨어 폴백에는 시스템 `openh264`가 필요하다 |
| Windows Host | WGC·Media Foundation·`SendInput` 구현. CI가 테스트·clippy·설치 파일을 만든다 | GPU·DPI·회전·UIPI·설치·영상 수용은 [물리 수용 기준](windows-remote-host.md)으로 별도 검증한다. 미완료 |
| 입력 | 검토한 기기는 명시 거부가 없으면 입력을 자동 허용한다. 세션 OFF는 기기별 거부로 저장한다. OS 권한은 따로 필요하다 | 포인터·키·한글 IME·철회·전체 해제의 물리 수용이 남아 있다 |
| 시스템 오디오 | 선택 기능 | 실제 재생·권한·A/V 동기는 별도 검증이다 |
| 파일·클립보드 | 선택 기능. Host·Viewer 동의 경계 유지 | 영상 성능 통과가 데이터 전송·취소·권한 수용을 대신하지 않는다 |
| HEVC·4K split | 코드와 과거 일부 실측 | 새 후보의 4K60·장시간 보장이 아니다 |
| Opus·balanced | 실험 선택 기능, 기본 OFF | 기준선에서 이득과 회귀를 확인한 뒤 승격한다 |
| 확장 화면(macOS 가상 디스플레이) | 생성·제거·크기·배치 관리와 제어 명령 | 이번 후보에서 생성·제거·주 화면 보존은 미검증이다 |
| 외부망 | Tailscale 주소·별칭, 명시적 WAN UPnP, 제어 평면 릴레이([Cloudflare Workers](../apps/relay-cloudflare/README.md)) | 릴레이는 2026-11-26에 임시 프리뷰 배포로 hostd→node 뷰어를 실증했다. 앱과 wss 실기기, 실제 NAT·CGNAT·망 전환·장시간은 미실행이다 |
| 뷰어 진단 기록·내보내기 | 배터리·열 상태 15초 샘플과 세션·크래시 이벤트를 앱 안에 기록하고 Downloads로 내보낸다([계획](plans/2026-10-19-viewer-diagnostics.md)) | 내부 빌드 전용. 실기기 수집·회수는 미실행이다 |
| 지원 밖 | iOS Viewer, XR Full Space, Android 백그라운드·화면 OFF 수신, GNOME·X11 화면 공유 | 추가하지 않는다 |

KM(키보드·마우스 공유)의 설치와 검증 범위는 [입력 공유 설정](input-sharing-setup.md)에 있다.

## Host와 Viewer 조합

| Host / Viewer | 전송·프로필 | 현재 후보의 실제 수용 |
| --- | --- | --- |
| macOS arm64 / Android arm64(Lenovo TB710FU) | LAN UDP, H.264 1080p60 단일 | 주 검증 경로. 이전 후보에 직접 TCP timeout과 ADB 제어 뒤 loopback UDP 실패 기록이 있다. 새 후보 수용이 필요하다 |
| macOS arm64 / TB710FU | LAN UDP, 1440p·4K split | 과거 180초·621초 관측. 같은 패키지의 반복·10분·30분·광학 지연은 미완료 |
| macOS / Android | AOAP USB 단일 스트림 | 네이티브 mux·proxy는 구현. 실제 케이블·분리·재연결·입력 확인이 필요하다([USB 검증](usb-physical-validation.md)) |
| macOS / Android | `adbTcp` | 개발용 경로. ADB 자체가 Wi-Fi일 수 있어 유선 성공으로 표기하지 않는다 |
| macOS / Galaxy XR | Home Space 다중 Activity | 과거 재연결 관측. 최신 후보의 네 창·비초점 갱신·30분·실제 입력은 미완료 |
| Linux / Linux 데스크톱 뷰어 | LAN, H.264 | 같은 머신의 격리된 Host에서 확인. 두 컴퓨터 사이는 미검증 |
| Linux / Android | LAN UDP | 미실행 |
| Windows x64 / Android | WGC/MFT/H.264/`SendInput` | GPU·드라이버·DPI·회전·UIPI·설치·영상 수용이 별도다 |
| 그 밖의 Android OEM / 최소 API | arm64 | 컴파일과 정책 시험은 기기 호환성 증거가 아니다. 코덱 이름·최대 인스턴스·열 상태별로 조합을 더한다 |

과거 관측은 [responsive 전환](responsive-streaming-validation.md), [디스플레이 크기·4K 관측](viewer-display-resize-fix-validation.md), [가상 화면 제거와 XR 후속 관측](virtual-display-removal-validation.md)에 있다.

## 검증할 때 지킬 것

- 개인 화면이나 기존 프로필을 시험 데이터로 바꾸지 않는다. 선택한 Host·Viewer 패키지와 **이미 존재하며 사용자가 캡처를 승인한 시험 디스플레이**를 명시하고 기존 장치·연결·설정은 보존한다.
- 새 디스플레이를 만들거나 기존 디스플레이의 모드·배율·배치·활성 상태를 바꾸지 않는다. BetterDisplay·CGVirtualDisplay 같은 외부 도구도 같은 제한을 따른다. 자동 복구나 정리 단계에서 우회 실행하지 않는다. 정책의 근거는 [기존 디스플레이 검증 정책](2026-09-14-existing-display-validation.md)에 있다.
- 스트림 인코딩 해상도와 Viewer 창 비율 변경은 Host 디스플레이 자체의 변경과 구분한다.

## 처음 사용하는 사람이 실행할 검사

1. Host와 APK의 build manifest를 `bun run release:manifest -- verify <manifest>`로 확인한다. source snapshot, native ABI, 내장 JS, 서명 종류, 설치 파일의 SHA-256을 기록한다.
2. Host를 실행하고 화면 기록 권한을 허용한다. Viewer를 페어링한 뒤 Host에서 **시험 디스플레이만** 해당 기기에 승인한다. 오디오와 입력은 시험하기로 한 단계에서만 켠다.
3. 같은 LAN이면 Host의 LAN 주소와 제어 listener의 bind 주소·도달성을 먼저 확인한다. VPN·방화벽·OS 권한은 원인이 확인되기 전까지 가설로 둔다.
4. 제어가 연결된 뒤 Viewer의 실제 미디어 후보와 UDP 왕복 증명 성공, native decoder·render 카운터 증가를 확인한다. `127.0.0.1` 제어 연결만으로 원격 Viewer의 UDP 도달성이 보장되지 않는다.
5. 변화하는 시험 화면으로 1080p60 시작→정지→재연결을 세 번 반복한다. 실제 출력이 없으면 그 실행을 미디어 실패로 남기고 장시간 검사로 넘어가지 않는다.
6. 10분, 30분을 순서대로 진행한다. 소스·패키지·네트워크·프로필이 바뀌면 별도 실행으로 기록한다.

수집 명령은 `bun tools/perf-matrix/collect.mjs --help`로 확인한다.

| 단계 | 수행 내용 | 완료 기준 |
| --- | --- | --- |
| 기본 영상 | 단일 1080p60 세 번 | 실제 화면 변화, decoder·render 증가, 종료 뒤 자원 반납 |
| 전환 | 같은 세션에서 1440p→4K split→1440p→4K, Viewer 창 비율, 반복 열기·닫기 | Host 디스플레이 모드 유지. 잘못된 포트·Surface 재사용·timeout·누수 없음 |
| 제어·권한 | 입력 OFF, 허용 뒤 포인터·휠·드래그·수식키·한글 IME, 철회 | 승인 전 입력 없음, 종료·초점 이탈 뒤 눌린 입력 해제 |
| 복구 | 네트워크 단절, Host 종료, sleep/wake, background 30초 | 네트워크 회복 뒤 첫 표시 1초 이내, background 복구 3초 이내 |
| 다중 창 | 1→2→4개 서로 다른 source, 비초점 갱신, Hub 종료, 한 창 오류 | 자원 초과는 시작 전 설명, 창별 격리·예약 반납 |
| K1 | 3840×2160@60 입력 10분, 고변화 workload | 유효 encoder 출력·표시 평균 각 59fps 이상 |
| 30분 | 같은 조건 장시간과 다중 창 | 초기 대비 지연 p50 증가 16ms 이내, 메모리 지속 증가·반복 crash 없음 |
| 광학 | 240fps 카메라, 200표본 이상 | p50 50ms, p95 80ms 이내 |

10분 통과는 30분 통과가 아니다. Surface release 시각은 물리 표시 시각이 아니다. TB710FU 물리 패널 3200×2000과 3840×2160 인코딩 입력을 구분한다.

## 첫 사용·업데이트·개인정보 확인

- 개발자 shell 없이 설치→권한 안내→페어링→화면 승인→첫 영상이 이어지는지 관찰한다. 첫 영상 5분 이내는 권장 목표고 측정값이 아니다.
- 잘못된 코드, 카메라 영구 거부, 오프라인 Host, 승인 철회, 저장 실패에서 다음 행동이 보이는지 확인한다. 한국어·영어, 큰 글자, TalkBack, 외부 키보드, 종료 칩을 포함한다. 화면 흐름은 [화면 안내](screen-guide/README.md)에 있다.
- 프로필·FPS·커서·오디오·클립보드를 저장하고 앱을 재시작해 확인한다. 백업 복원과 정상 업데이트는 다른 시나리오다. 복원된 SecureStore 자격은 재페어링한다.
- 원격 화면 Activity의 recents·스크린샷 정책은 [플랫폼 권한 문서](platform-permissions-audit.md)를 따른다.
- 새 설치, 기존 APK 업데이트, debug→배포 키 전환, Host 서명 변경을 각각 시험한다. 원본 데이터 삭제나 uninstall을 첫 복구 단계로 쓰지 않는다. 상세는 [버전·업데이트 안내](versioning.md)에 있다.

## 공개 릴리스를 멈추는 조건

아래가 열려 있으면 내부 후보와 공개 안정판을 구분한다.

- 배포할 조합에서 실제 영상, 권한 철회, 입력 정리, 요구한 장시간 조건이 실패하거나 미실행이다.
- source·패키지·서명·ABI·내장 JS의 출처가 맞지 않는다.
- Android 배포 서명과 기존 설치의 업데이트 경로가 정해지지 않았다.
- Windows·Linux 서명이나 설치 지원 정책이 정해지지 않았다.
- 해결되지 않은 취약점·라이선스 검토, 사용자 정보가 담긴 진단 export 검토가 남아 있다.

불완료한 조합을 보장 목록에 넣지 않고 검증된 조합부터 공개한다. 의존성 목록에 미수집 범위를 표시하고, 목록 생성만으로 라이선스·취약점 검토나 공급망 attestation이 끝났다고 하지 않는다.
