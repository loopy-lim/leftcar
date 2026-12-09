# Leftcar 지원 범위와 완료 기준

기준일: 2026-10-13. 공개 파일, 개발 소스, 로컬 패키지와 실기기 결과는 각각 다른 대상이다. 9월 작업에서 안정성 시간은 **30분**으로 정했고 새 디스플레이 생성 실험을 제외했다. 이번 작업은 성능·안전성 코드 개선, Rustra 업데이트와 문서·소스 푸시이며 기기나 디스플레이 설정을 변경하지 않았다. 4K·XR·광학 지연 목표와 아래의 실기기 수용 조건은 남아 있다.

2026-10-13 소스 보완: LAN 외에 Tailscale 직접 주소/별칭 및 명시적 WAN UPnP가 구현되어 있다. 가상 디스플레이 관리 코드도 현재 소스에 존재하므로 9월의 제거·실험 중단 기록을 현재 기능 부재로 해석하지 않는다. 이번 작업에서 가상 화면 생성이나 장치 설정 변경은 실행하지 않았다. 구현 경로의 존재는 외부망·Windows 성능 수용을 의미하지 않는다. 최신 비교·로컬 개선은 [프로젝트 비교](research/2026-10-13-project-comparison.md)를 따른다. 아래 과거 패키지·실측 결과는 이번 후보로 승계하지 않는다.

## 이번 마감선

첫 안정화 대상은 **macOS arm64 Host + Android arm64 Viewer + 같은 신뢰 LAN + 승인한 디스플레이 + H.264 단일 화면**이다. 1080p60에서 실제 영상 연결·정지·재연결을 세 번 확인한 다음 1440p·4K·다중 창과 장시간 조건으로 넓힌다. 이는 검증을 시작할 조합이며 현재 실기기 합격 선언이 아니다.

완료 단계는 다음과 같다.

| 단계 | 닫아야 할 조건 | 현재 증거 해석 |
| --- | --- | --- |
| 코드 통합 | 정확한 소스에서 회귀·타입·구조·React Doctor·플랫폼 CI 확인 | React Doctor 100, TS 1,072개·JVM 252개·Rust/Host 검사 통과. 기존 구조 실패 32개·의존성 경고 유지. 원격 CI는 해당 SHA 결과로 별도 판정 |
| 내부 패키지 | 같은 source snapshot의 Host/APK, 내장 shim·JS·native·ABI·서명 검사 | 이번에는 Android debug APK와 새 Rustra 브리지 포함 확인. 독립 배포용 Host/APK 한 쌍·기기 설치는 미검증 |
| 실사용 수용 | 그 패키지의 제어·미디어·입력·복구·장시간 시험 | 최신 후보의 실제 장치·WAN·30분 검사는 미실행 |
| 공개 릴리스 | 검증한 지원 조합, 배포용 서명·업데이트·복구·문서 | 내부 debug/ad-hoc 패키지와 구분 |

이번 로컬 산출물·해시·검사 결과는 [2026-10-13 작업 기록](plans/2026-10-13-performance-security.md)을 따른다. [9월 후속 검증](2026-09-13-completion-followup-validation.md)의 Host/APK 해시는 당시 후보의 기록이다. 공개 v0.1.10 파일 목록과 현재 소스 버전 차이는 [버전 안내](versioning.md)에 보관한다.

실행 배경과 기준 소스는 [마무리 조사](research/2026-09-13-completion-readiness.md), 앞선 구현·실기기 시도의 상세는 [감사 개선 검증](2026-09-13-audit-remediation-validation.md)에 보관한다. 이전 패키지의 성공/실패를 새 소스에 소급하지 않는다.

## 기능과 지원 조합

| 항목 | 현재 코드 범위 | 배포·실기기 판정 |
| --- | --- | --- |
| 디스플레이 캡처 | Host에 보이는 디스플레이를 기기별로 승인 | 새 패키지에서 승인한 화면만 실제 전달되는지 확인 |
| 앱 창 단독 캡처 | 도메인 모델의 목표만 있음 | 현재 지원하지 않음; display-only 후보와 원래 목표를 구분 |
| 가상 화면 생성·관리 | 현재 macOS의 생성·제거·크기·배치 관리 및 제어 명령 구현 | 이번 후보에서 생성·제거·주 화면 보존은 미검증. 기존 장치 설정을 바꾸는 실험은 수행하지 않음 |
| 입력 | 검토된 기기는 명시 거부가 없으면 입력 자동 허용, 세션 OFF는 기기별 거부로 저장; OS 권한 필요 | 포인터·키·한글 IME·철회·전체 해제의 물리 수용 대기 |
| 기본 시스템 오디오 | 구현된 선택 기능 | 실제 재생·권한·A/V 동기 검증 별도 |
| 파일·클립보드 | 구현된 선택 기능, 기존 Host·Viewer 동의 경계 유지 | 영상 성능 통과로 데이터 전송·취소·권한 수용을 대신하지 않음 |
| Opus·balanced 표시 | 실험 선택 기능, 기본 OFF | 기준선에서 이득·회귀를 확인한 뒤 승격 |
| HEVC·4K split | 코드와 과거 일부 실측 존재 | 새 후보 4K60·장시간 보장 아님; split 전송은 UDP |
| 외부망 | Tailscale 주소·별칭, 명시적 WAN UPnP, 경로별 패킷 예산과 제한된 진단 도구 | 실제 NAT·CGNAT·릴레이 오버레이·망 전환·장시간 수용 미실행 |
| 뷰어 진단 기록·내보내기(2026-10-19) | 배터리·thermal 15초 샘플과 세션·크래시 이벤트를 앱 내부에 기록([보안 문서 §16](07-security-privacy.md)), 설정 화면에서 요약 확인 후 Downloads로 사용자 내보내기. Galaxy XR 기기 꺼짐 원인 규명용([구현 계획](plans/2026-10-19-viewer-diagnostics.md)). 2026-10-20 확장: 표면 릴리스 간격(`release_gap_*`)·thermal 인지 자원 상한 이벤트([계획](plans/2026-10-20-thermal-cadence-rendezvous-plan.md)) | 내부 빌드 전용. 실기기 수집·내보내기·파일 회수는 미실행 |
| Linux Host(2026-11-01 개발 후보) | Wayland(wlroots 계열) 전용: wlr-screencopy 캡처, NVENC 하드웨어 H.264(2026-11-02, OpenH264 소프트웨어 자동 폴백), wlr 가상 포인터/키보드 입력, UDP 미디어만. USB/AOAP·오디오·가상 디스플레이·커튼·NAK 링은 미구현([계획](plans/2026-11-01-linux-host.md), [NVENC](plans/2026-11-02-linux-nvenc-60fps.md)) | 컴파일·단위·호스트 측 스트림 스모크(HW/SW/auto)·1080p60 인코더 스루풋은 Hyprland 0.56 실측 통과. 실제 Android Viewer 페어링·영상·입력 수용은 미실행 |
| Linux·iOS·자체 인터넷 relay·Full Space | iOS·relay·Full Space는 현재 안정화 범위 밖 | 이번 작업에서 추가하지 않음 |
| 데스크톱 뷰어(2026-12-06 내부 후보) | Linux에서 Tauri 허브 → 디스플레이별 스트림 창. 제어는 원격 Host 승인 후에만 가능하다. macOS·Windows는 허브까지 구현됐으며 화면 열기는 `not supported on this platform yet`를 반환한다 | 같은 Linux 머신의 격리된 Host 간 영상·입력 확인([검증 기록](EVIDENCE.md#tauri-내장-데스크톱-뷰어--2026-12-06)). macOS·Windows 실행, 별도 두 실기 간 수용은 미검증 |
| Linux Host 패키지(2026-12-05 내부 후보) | `bun run build host-linux-internal` → x64 deb + AppImage + manifest(패키지 안 주 바이너리·AppImage 런타임 ELF 대상 검사). `ci.yml` `linux-host` 잡이 Linux 백엔드 테스트·clippy를 실행하고 패키지는 `release.yml` `build-linux` 잡이 태그 또는 수동 실행 때 만든다. 공개 릴리스 게시는 저장소 변수 `LEFTCAR_RELEASE_LINUX=true`로 옵트인 | 미서명. 실제 뷰어 영상·입력 수용(아래 Linux Host 행)이 끝나기 전에는 공개 안정판이 아니다 |

| Host / Viewer | 전송·프로필 | 소스·빌드 수준 | 현재 후보의 실제 수용 |
| --- | --- | --- | --- |
| macOS arm64 / TB710FU Android arm64 | LAN UDP, H.264 1080p60 단일 | 주 검증 경로 | 이전 후보의 직접 TCP timeout 및 ADB 제어 뒤 loopback UDP 실패 기록. 새 후보 수용 필요 |
| macOS arm64 / TB710FU | LAN UDP, 1440p·4K split | 구현 및 과거 180초/621초 관측 | 같은 패키지의 반복·10/30분·광학 지연 미완료 |
| macOS / Android | AOAP USB 단일 스트림 | 네이티브 mux·proxy 구현 | 실제 데이터 케이블·분리/재연결·미디어 바이트·입력 확인 필요 |
| macOS / Android | `adbTcp` | 개발용 별도 제어/미디어 연결 경로 | ADB 자체가 Wi-Fi일 수 있음. AOAP 또는 유선 성공으로 표기 금지 |
| macOS / Galaxy XR | Home Space 다중 Activity | XR 선언·IME·비율·자원 예약 코드, 과거 재연결 관측 | 최신 후보 네 창·비초점 갱신·30분·실제 입력 미완료 |
| Windows x64 / Android | WGC/MFT/H.264/SendInput | 코드 및 Windows CI 대상 | GPU/드라이버·DPI·회전·UIPI·설치·영상 수용 별도 |
| 기타 Android OEM / 최소 API | arm64 | 컴파일·정책 시험은 기기 호환성 증거가 아님 | codec 이름·최대 인스턴스·열 상태별로 조합 추가 |

과거 관측은 [responsive 전환](responsive-streaming-validation.md), [디스플레이 크기·4K 관측](viewer-display-resize-fix-validation.md), [가상 화면 제거와 XR 후속 관측](virtual-display-removal-validation.md)에 남아 있다. 과거 XR 사용 자체가 없었다고 단정하지 않는다.

## 사용자가 실행할 첫 검사

개인 화면이나 기존 프로필을 시험용 데이터로 바꾸지 않는다. 선택한 Host·Viewer 패키지와 **이미 존재하며 사용자가 캡처를 승인한 시험 디스플레이**를 명시하고 기존 장치·연결·설정은 보존한다.

현재 검사에서는 새 디스플레이를 만들거나 기존 디스플레이의 모드·배율·배치·활성 상태를 바꾸지 않는다. BetterDisplay·CGVirtualDisplay 등 외부 도구를 이용한 가상 화면 생성·크기 변경도 같은 제한을 따른다. 자동 복구나 정리 단계에서 해당 작업을 우회 실행하지 않는다. 필요한 해상도나 기존 source 수가 부족하면 그 조합은 미검증으로 남긴다. 재개에는 사용자의 새 명시적 승인이 필요하다. 스트림 인코딩 해상도와 Viewer 창 비율의 변경은 Host 디스플레이 자체의 변경과 구분한다. 소스 근거와 적용 범위는 [기존 디스플레이 검증 정책](2026-09-14-existing-display-validation.md)을 따른다.

1. Host와 APK의 build manifest를 `bun run release:manifest -- verify <manifest>`로 각각 확인한다. source snapshot, native ABI, 내장 JS, 서명 종류와 설치한 파일의 SHA-256을 기록한다.
2. Host를 실행하고 화면 기록 권한을 허용한다. Viewer를 페어링한 뒤 Host에서 **시험 디스플레이만** 해당 기기에 승인한다. 오디오·입력은 시험하기로 한 단계에서만 켠다.
3. 같은 LAN이라면 실제 Host LAN 주소와 제어 listener의 bind 주소·도달성을 먼저 확인한다. VPN·방화벽·OS 권한은 원인이 확인되기 전까지 가설로 둔다.
4. 제어가 연결된 뒤 Viewer의 실제 미디어 후보와 UDP 왕복 증명 성공, native decoder/render 카운터 증가를 확인한다. `127.0.0.1`의 제어 연결만으로 원격 Viewer의 UDP 도달성을 보장하지 않는다.
5. 변화하는 시험 화면으로 1080p60 시작→정지→재연결을 세 번 반복한다. 실제 출력이 없으면 그 실행은 미디어 실패로 남기고 장시간 검사로 넘어가지 않는다.
6. 10분, 30분을 순서대로 진행한다. 소스·패키지·네트워크·프로필이 바뀌면 별도 실행으로 기록한다.

현재 수집 명령은 `bun tools/perf-matrix/collect.mjs --help`로 확인한다. 입력 context에는 선택한 기기 serial·package·Host PID, 실제 workload, source/Host/Android manifest가 필요하다. 로그 버퍼 초기화나 자동 설정 변경을 검사 준비로 사용하지 않는다.

| 단계 | 수행 내용 | 완료 기준 / 기록 |
| --- | --- | --- |
| 기본 영상 | 단일 1080p60 세 번 | 실제 변화, decoder/render 증가, 종료 후 자원 반납 |
| 전환 | 같은 세션 1440p→4K split→1440p→4K 인코딩 해상도 전환, Viewer 창 비율, 반복 열기/닫기 | Host 디스플레이 모드는 유지. 잘못된 포트/Surface 재사용·timeout·누수 없음, 전송은 실제 지원 조합 |
| 제어·권한 | 입력 OFF, 허용 후 포인터/휠/드래그/수식키/한글 IME, 철회 | 승인 전 입력 없음, 종료·초점 이탈 후 눌린 입력 해제, 다른 화면 자동 대체 없음 |
| 복구 | 네트워크 단절, source 소실(디스플레이 제거 실험은 현재 제외), Host 종료, sleep/wake, background 30초 | 네트워크 회복 후 첫 표시 ≤1초, background 복구 ≤3초. 각 장애의 실제 복구 시점 기록 |
| 다중 창 | 1→2→4개 서로 다른 source, 비초점 갱신, Hub 종료, 한 창 오류 | 자원 초과는 시작 전 설명, 창별 격리·예약 반납, 실제 codec 인스턴스 기록 |
| K1 | 실제 3840×2160@60 입력 10분, 고변화 workload | 유효 encoder output·표시 평균 각각 ≥59fps. 평균 외 최장 정지·드롭 기록 |
| 30분 | 동일 조건 장시간 및 M4 다중 창 | 초기 대비 지연 p50 증가 ≤16ms, 메모리 지속 증가·반복 crash 없음, thermal severe 지속 여부 및 열·출력·복구 통계 보존 |
| 광학 | S1 glass-to-glass, 240fps 카메라 권장·200표본 이상 | p50≤50ms / p95≤80ms. 물리 입력 지연과 별도 분포 |

10분의 유효 수집은 30분 통과가 아니다. 과거 문서의 60분은 이전 목표이며 현재 마감 기준으로 요구하지 않는다. Surface release 시각은 물리 표시 시각이 아니며, collector의 stage 통계만으로 광학 지연이나 전체 4K 수용을 통과시키지 않는다. 충전 중 배터리 변화로 전력 개선을 주장하지 않는다. TB710FU 물리 패널 3200×2000과 3840×2160 인코딩 입력을 구분한다.

세부 절차: [성능 기준](06-benchmark-device-validation.md), [USB](usb-physical-validation.md), [Windows](windows-remote-host.md).

## 첫 사용·업데이트·프라이버시 확인

- 새 사용자가 개발자 shell 없이 설치→권한 안내→페어링→화면 승인→첫 영상을 진행하는지 관찰한다. 첫 영상 5분 이내는 권장 UX 실험 목표이며 측정 결과가 아니다.
- 잘못된 코드·카메라 영구 거부·오프라인 Host·승인 철회·저장 실패에서 다음 행동이 보이는지 확인한다. 한국어/영어·큰 글자·TalkBack·외부 키보드·종료 칩을 포함한다.
- 프로필/FPS/커서/오디오/클립보드를 저장하고 앱 재시작 뒤 확인한다. 백업 복원과 정상 앱 업데이트는 다른 시나리오다. 복원된 SecureStore 자격은 재페어링하며 기존 설정이 유지된다고 가정하지 않는다.
- 원격 화면 Activity의 recents·스크린샷 정책은 [플랫폼 권한 문서](platform-permissions-audit.md)를 따른다. FLAG_SECURE의 XR/Home Space 호환성은 실기기 게이트다.
- 새 설치·기존 공개 APK 업데이트·debug→배포 키 전환·Host 서명 변경을 각각 시험한다. 원본 데이터 삭제나 uninstall을 첫 복구 단계로 쓰지 않는다. 상세는 [버전·업데이트 안내](versioning.md).

## 공개 릴리스 중단 조건

아래가 열려 있으면 내부 후보와 공개 안정판을 구분한다.

- 배포할 조합에서 실제 영상, 권한 철회, 입력 정리 또는 요구한 장시간 조건 실패/미실행
- source·패키지·서명·ABI·내장 JS의 출처 불일치
- Android 배포 서명·기존 설치와의 업데이트 경로 미확정
- macOS Developer ID·hardened runtime·공증 또는 Windows 서명/설치 지원 정책 미확정
- 미해결 취약점·라이선스 검토 또는 사용자 정보가 포함된 진단 export 검토

불완전한 조합을 보장 목록에 넣지 않고 검증된 조합부터 공개한다. 릴리스 의존성 목록은 포함한 생태계와 미수집 범위를 표시하며, 목록 생성만으로 모든 라이선스/취약점 또는 공급망 attestation이 완료됐다고 하지 않는다.
