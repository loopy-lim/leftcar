# Leftcar 문서 인덱스

기준일: 2026-12-09. 기준 커밋은 30e020e(v0.1.16 릴리스 줄기를 main에 합침)다.

문서는 세 묶음이다. 지금 상태가 궁금하면 첫 번째 묶음만 읽으면 된다.

| 묶음 | 내용 | 읽는 법 |
| --- | --- | --- |
| 지금 상태 | 제품이 무엇을 하고 어디까지 검증됐는지 | 사실이 바뀌면 같이 고친다 |
| 설계 문서 | 프로젝트 시작 때의 목표와 구조 | 원래 계획으로 읽는다. 바뀐 결정은 ADR과 지금 상태 문서에 있다 |
| 작업 기록 | 날짜별 계획·조사·실측 | 당시 기록이다. 과거 실측을 현재의 완료 증거로 옮기지 않는다 |

## 지금 상태

| 문서 | 답하는 질문 |
| --- | --- |
| [지원 범위와 완료 기준](completion-and-support.md) | 플랫폼별로 무엇이 구현됐고 무엇을 검증했나. 공개 전에 무엇을 닫아야 하나 |
| [구현 증거](EVIDENCE.md) | 최근에 무엇을 실측하고 확인했나(날짜별) |
| [버전·업데이트 안내](versioning.md) | 버전 문자열은 어디에 있고 어떻게 맞추나. 빌드 전에 무엇을 확인하나 |
| [플랫폼 권한과 남은 검증](platform-permissions-audit.md) | 운영체제별로 어떤 권한이 필요하고 무엇이 남았나 |
| [화면 안내](screen-guide/README.md) | 사용자가 Host와 Viewer를 어떤 순서로 쓰나(그림) |
| [개발 환경 노트](dev-environment.md) | 개발 머신별로 무엇을 조심해야 하나. 빌드 패키지, 세션 제약, `leftcar-cli` |
| [원격 테스트 환경 세팅](remote-testing-setup.md) | 기기가 없는 단계부터 어떤 순서로 검증 환경을 갖추나 |
| [Windows Host 구현과 검증](windows-remote-host.md) | Windows Host는 어떻게 동작하고 무엇을 실기기로 확인해야 하나 |
| [macOS 지속 전체 화면 캡처](macos-persistent-capture.md) | macOS에서 선택기 없이 전체 화면을 캡처하려면 무엇이 필요한가 |
| [USB 물리 검증](usb-physical-validation.md) | USB(AOAP) 연결을 실기기로 어떻게 검증하나 |
| [키보드·마우스 공유 설정](input-sharing-setup.md) | Mac과 Android 사이의 입력 공유는 어떻게 설치하고 쓰나 |
| [Linux 작업 공간](linux-workspace.md) | 물리 모니터를 쓰지 않는 별도 Linux 작업 공간은 어떻게 여나 |
| [스트림 랩](../tools/stream-lab/README.md) | 기기 없이 Linux Host → Android Viewer 1080p60 스트림을 어떻게 돌리고 기준선을 남기나 |

시작하는 분은 [지원 범위와 완료 기준](completion-and-support.md)과 [화면 안내](screen-guide/README.md)를 먼저 읽는다.

## 제품 한눈에 보기

- Android Viewer는 멀티 인스턴스 일반 앱이다. 원격 화면 하나가 `StreamActivity` 창 하나다. Galaxy XR의 Home Space는 이 창들을 각각 옮기고 크기를 바꿀 수 있는 창으로 보여 준다([ADR-0001](decisions/0001-home-space-multi-instance-viewer.md)).
- 제어 경로와 영상 경로가 나뉘어 있다([ADR-0002](decisions/0002-separate-control-and-video-planes.md)). 명령·상태·오류 계약은 Rust와 TypeScript 사이의 브리지(`unikit-bridge`, 옛 이름 Rustra)를 쓰고, 압축 영상과 입력은 네이티브 경로로 보낸다.
- 캡처 대상은 디스플레이다. 앱 창 단독 캡처는 아직 구현하지 않은 후속 목표다([ADR-0003](decisions/0003-window-streams-before-virtual-displays.md)).
- 데스크톱 앱은 Tauri 2다. 2026-12-06부터 뷰어가 같은 앱 안에 들어간다. Linux는 화면마다 창을 열고, macOS·Windows는 컴퓨터와 화면 목록까지만 보여 준다([계획과 근거](plans/2026-12-05-desktop-viewer.md)).
- Linux Host는 2026-11-01부터 Wayland(wlroots 계열)를 대상으로 만들었고, v0.1.16에 미서명 프리뷰로 포함됐다([계획](plans/2026-11-01-linux-host.md), [NVENC](plans/2026-11-02-linux-nvenc-60fps.md)). 2026-12-05에는 IDR 복구, NACK 재전송, 적응 비트레이트, NVENC HEVC가 더해졌다([연구](research/2026-12-05-linux-media-recovery-adaptive.md)). 실기기 수용은 아직이다.
- 물리 모니터를 쓰지 않는 [Linux 작업 공간](linux-workspace.md) 런처가 있다.
- 원격 제어용 릴레이([Cloudflare Workers](../apps/relay-cloudflare/README.md))가 2026-11-25에 MVP로 들어왔다. 계정·가입·컴퓨터 목록 동기화는 없다.
- 앱 창 캡처, XR Full Space, iOS Viewer, Android 백그라운드 수신은 지원 범위 밖이다.

## 용어

| 용어 | 뜻 |
| --- | --- |
| Host | 화면을 캡처해 보내는 쪽. macOS·Windows·Linux 데스크톱 앱 |
| Viewer | 화면을 받아 보는 쪽. Android 앱, 또는 데스크톱 앱에 내장된 뷰어 |
| source | 승인해 캡처하는 디스플레이 |
| stream window | source 하나를 보여 주는 독립 창 |
| Hub | Viewer의 컴퓨터·화면 목록 화면 |
| control plane | 검색·페어링·세션·품질·상태처럼 낮은 빈도로 오가는 메시지 경로 |
| video plane | 압축 영상을 보내는 경로. UDP |
| input plane | 포인터·키·버튼 입력을 보내는 경로 |
| relay | 인터넷을 건너는 제어 평면을 중계하는 서버. 암호문만 옮긴다 |
| 확장 화면 | macOS에서 실제 모니터처럼 보이는 가상 디스플레이 |
| KM | 키보드·마우스 공유. Mac과 Android 사이에 포인터와 키를 주고받는 기능 |

## 검증 수준

문서와 보고서는 아래 수준을 섞지 않는다.

| 수준 | 증거 | 주장할 수 있는 것 |
| --- | --- | --- |
| E0 | 설계 문서 | 의도와 가설이 정리돼 있다 |
| E1 | 단위 테스트 | 순수 로직과 상태 전이가 명세대로다 |
| E2 | 통합 테스트 | 프로세스나 FFI 경계가 테스트 환경에서 연결된다 |
| E3 | 빌드와 패키지 | 대상 플랫폼 산출물이 만들어진다 |
| E4 | 에뮬레이터 | Android 앱과 일부 디코더 경로가 가상 환경에서 동작한다 |
| E5 | Galaxy XR 실기기 | 실제 코덱·Surface·발열 조건에서 동작한다 |
| E6 | 실제 Host와 실기기의 종단간 연결 | 캡처한 픽셀이 실제 화면에 보인다 |
| E7 | 계측한 장시간 실험 | 지연·드롭·발열·메모리 목표를 재현 가능하게 만족한다 |

`cargo test` 통과, APK 설치, 검은 화면이 아닌 UI 표시는 E6나 E7의 증거가 아니다.

## 문서 쓰는 규칙

1. 짧은 문장으로 쓴다. 한 문장에 생각 하나다.
2. 날짜와 근거를 적는다. "요구 목표", "관측값", "상한 추정"을 구분한다.
3. 벤치마크에는 장치·OS·빌드·코덱·해상도·네트워크·전원·온도를 함께 쓴다.
4. 과거 실측을 현재의 완료 증거로 옮기지 않는다. 공개 릴리스 결과와 개발 소스 결과를 섞지 않는다.
5. 영상 프레임이나 페어링 비밀을 로그와 테스트 fixture에 넣지 않는다.
6. `docs/`에 파일을 추가하면 이 인덱스에 한 줄을 더한다.

## 설계 문서

2026-08-17에 작성한 목표와 구조다. 원래 계획을 이해할 때 읽는다.

| 문서 | 답하는 질문 |
| --- | --- |
| [제품 요구사항](01-product-requirements.md) | 무엇을 만들고 무엇을 만들지 않는가 |
| [기술 타당성 조사](02-feasibility-research.md) | Galaxy XR과 각 데스크톱 OS에서 실제로 가능한가 |
| [시스템 아키텍처](03-system-architecture.md) | 캡처부터 화면 표시까지 어떻게 나누는가 |
| [Rustra 제어 계약](04-rustra-control-contracts.md) | 브리지가 담당할 명령·상태·오류는 무엇인가 |
| [TDD와 품질 전략](05-tdd-quality-strategy.md) | 어떤 순서로 테스트를 먼저 쓰고 무엇을 증명하는가 |
| [성능 측정 계획](06-benchmark-device-validation.md) | 빠르다는 주장을 어떻게 재현 가능하게 재는가 |
| [24주 구현 계획](08-implementation-roadmap.md) | 어떤 순서와 완료 기준으로 구현하는가 |
| [위험과 미결정 사항](09-risk-register.md) | 어떤 가설이 실패할 수 있고 언제 방향을 바꾸는가 |
| [공식 근거 자료](10-references.md) | 플랫폼 근거는 어디에서 확인하는가 |
| [저지연 스트리밍 병목 조사](11-low-latency-investigation.md) | 병목을 어떻게 판정하고 무엇을 개선하는가 |
| [보안과 개인정보 보호](07-security-privacy.md) | 화면 데이터·페어링·권한을 어떻게 지키나. §1–19는 원래 설계고 §20–22는 날짜별 보강이다 |
| [Apple 화면 공유 비교 기준](apple-screen-sharing-baseline.md) | Apple의 화면 공유 UX와 비교하면 무엇이 다른가 |

결정 기록은 아래와 같다. 상태가 "제안"인 기록도 구현은 그 결정을 따르고 있다.

| 기록 | 결정 | 상태 |
| --- | --- | --- |
| [ADR-0001](decisions/0001-home-space-multi-instance-viewer.md) | Home Space의 멀티 인스턴스 일반 Android 앱 | 제안대로 구현 |
| [ADR-0002](decisions/0002-separate-control-and-video-planes.md) | 제어 경로와 영상 경로 분리 | 제안대로 구현 |
| [ADR-0003](decisions/0003-window-streams-before-virtual-displays.md) | 가상 디스플레이보다 앱 창 스트림 우선 | 디스플레이 캡처만 구현. 앱 창은 미구현 |
| [ADR-0004](decisions/0004-transport-bakeoff-before-commitment.md) | 전송 방식은 실기기 비교 뒤에 확정 | 제안 |
| [ADR-0005](decisions/0005-virtual-display-via-betterdisplay-cli.md) | BetterDisplay CLI로 가상 디스플레이 제공 | 폐기(2026-09-08). 이후 macOS 네이티브 확장 화면 경로가 다시 들어왔다 |
| [ADR-0006](decisions/0006-thermal-aware-viewer-resource-policy.md) | 열 상태를 반영한 뷰어 자원 정책은 뷰어 TS 정책 계층이 판단 | 제안(실기 데이터 뒤 수용 전환) |

## 작업 기록

당시의 계획·조사·실측이다. 글을 다시 쓰지 않고 기록 그대로 둔다.

### 실측·검증 기록(날짜순)

| 날짜 | 문서 | 주제 |
| --- | --- | --- |
| 2026-09-07 | [2026-09-07-streaming-handoff.md](2026-09-07-streaming-handoff.md) | 태블릿 반응성 작업 마무리 및 남은 작업 |
| 2026-09-08 | [2026-09-08-two-display-lag-research.md](2026-09-08-two-display-lag-research.md) | 2디스플레이(splitVertical) 구간 렉 연구 |
| 2026-09-08 | [2026-09-08-usability-review.md](2026-09-08-usability-review.md) | 사용성 개선 조사 결과와 이번 작업 범위 |
| 2026-09-09 | [2026-09-09-xr-support-gap-review.md](2026-09-09-xr-support-gap-review.md) | XR 대응 미흡 체감 원인 조사 |
| 2026-09-11 | [2026-09-11-design-review.md](2026-09-11-design-review.md) | 디자인 리뷰 2026-09-11 애매함 제거와 적용 결과 |
| 2026-09-11 | [2026-09-11-performance-review.md](2026-09-11-performance-review.md) | 성능 전면 검토 지연 최소화·60fps 유지·멀티디스플레이 구독 |
| 2026-09-13 | [2026-09-13-audit-remediation-validation.md](2026-09-13-audit-remediation-validation.md) | Leftcar 감사 개선 검증 현황 |
| 2026-09-13 | [2026-09-13-completion-followup-validation.md](2026-09-13-completion-followup-validation.md) | 마무리 후속 작업 검증 |
| 2026-09-14 | [2026-09-14-completion-followup-validation.md](2026-09-14-completion-followup-validation.md) | 추가 마무리와 30분 검사 준비 |
| 2026-09-14 | [2026-09-14-existing-display-validation.md](2026-09-14-existing-display-validation.md) | 기존 디스플레이 검증 정책과 소스 확인 |
| 2026-09-14 | [2026-09-14-original-app-stream-validation.md](2026-09-14-original-app-stream-validation.md) | 원래 Leftcar 앱의 스트림 수정과 실기기 검사 |
| 2026-09-14 | [2026-09-14-parsec-gap-baseline.md](2026-09-14-parsec-gap-baseline.md) | Parsec 격차 프로젝트 기준선 |
| 2026-09-16 | [2026-09-16-adb-acceptance-followup.md](2026-09-16-adb-acceptance-followup.md) | ADB 실기 검증 및 재연결 개선 |
| 2026-09-16 | [2026-09-16-final-test-followup.md](2026-09-16-final-test-followup.md) | 남은 검증 실행 결과 |
| 2026-09-16 | [2026-09-16-ime-remote-access-audit.md](2026-09-16-ime-remote-access-audit.md) | IME 전환과 Tailscale 직접 접속 |
| 2026-09-16 | [2026-09-16-input-performance-validation.md](2026-09-16-input-performance-validation.md) | Lenovo 입력과 성능 후속 검증 |
| 2026-09-16 | [2026-09-16-input-window-validation.md](2026-09-16-input-window-validation.md) | Lenovo 입력·창 유지 및 성능 검증 |
| 2026-09-16 | [2026-09-16-latency-improvement-research.md](2026-09-16-latency-improvement-research.md) | 1440p60 저지연 개선 조사 |
| 2026-09-16 | [2026-09-16-latency-remediation.md](2026-09-16-latency-remediation.md) | 1440p60 전송 지연 수정과 실기 비교 |
| 2026-09-16 | [2026-09-16-offline-followup.md](2026-09-16-offline-followup.md) | 태블릿 실기 보류 중 진행한 작업 |
| 2026-09-16 | [2026-09-16-performance-acceptance.md](2026-09-16-performance-acceptance.md) | Lenovo 입력·영상 성능 검증 |
| 2026-09-16 | [2026-09-16-pointer-clarity-validation.md](2026-09-16-pointer-clarity-validation.md) | 트랙패드·가운데 클릭·선명한 화면 후속 검증 |
| 2026-09-16 | [2026-09-16-udp-frame-budget-improvement.md](2026-09-16-udp-frame-budget-improvement.md) | 전송 시간 예산 수정: 기기 없이 진행한 개선과 Host 적용 |
| 2026-09-16 | [2026-09-16-window-recovery-followup.md](2026-09-16-window-recovery-followup.md) | 창 독립성 수정과 1440p 성능 재측정 |
| 2026-09-17 | [2026-09-17-interactive-pacing-plan.md](2026-09-17-interactive-pacing-plan.md) | 인터랙티브 프레임 페이싱 개선 계획 1440p60 단일 스트림 |
| 2026-09-18 | [2026-09-18-extended-display-design.md](2026-09-18-extended-display-design.md) | macOS 확장 디스플레이(네이티브 가상 디스플레이) 설계 기존 구조 대조와 최소 변경안 |
| 2026-09-18 | [2026-09-18-mature-streamer-comparison.md](2026-09-18-mature-streamer-comparison.md) | 성숙 스트리머(Parsec/Moonlight/Sunshine/RDP) 구조 비교와 가설 판정 |
| 2026-09-19 | [2026-09-19-extended-display-adaptive-requirements.md](2026-09-19-extended-display-adaptive-requirements.md) | 확장 디스플레이 적응형 요구사항 사용자 요청 전달 |
| 2026-11-18 | [2026-11-18-macos-promotion-idle-capture-cadence.md](2026-11-18-macos-promotion-idle-capture-cadence.md) | macOS(ProMotion) 정적 화면 캡처 cadence 저하 60fps 미달 원인 규명 |

### 날짜 없는 검증 기록

| 날짜 | 문서 | 주제 |
| --- | --- | --- |
|  | [apple-screen-sharing-baseline.md](apple-screen-sharing-baseline.md) | Apple 화면 공유 비교 기준 |
|  | [capture-backend-ab.md](capture-backend-ab.md) | Capture backend A/B |
|  | [responsive-streaming-validation.md](responsive-streaming-validation.md) | 반응성 우선 스트리밍 검증 |
|  | [sidecar-quality-validation.md](sidecar-quality-validation.md) | Sidecar 품질 개선 검증 기록 |
|  | [tablet-cursor-streaming-validation.md](tablet-cursor-streaming-validation.md) | 커서 분리 실기 검증 (E3 → E6 격상 대상) |
|  | [tablet-display-physical-validation.md](tablet-display-physical-validation.md) | 태블릿 화면 확장 실기 검증 절차 |
|  | [tablet-input-response-validation.md](tablet-input-response-validation.md) | 태블릿 입력과 화면 반응 후속 검증 |
|  | [viewer-display-resize-fix-validation.md](viewer-display-resize-fix-validation.md) | 태블릿 반응 지연 및 화면 크기 변경 검증 |
|  | [viewer-display-sizing-validation.md](viewer-display-sizing-validation.md) | 뷰어 주도 화면 크기 검증 기록 |
|  | [virtual-display-removal-validation.md](virtual-display-removal-validation.md) | 가상 화면 기능 제거 및 장시간 사용 느려짐 수정 검증 |

### 계획

| 날짜 | 문서 | 주제 |
| --- | --- | --- |
| 2026-08-17 | [2026-08-17-leftcar-v1-implementation.md](plans/2026-08-17-leftcar-v1-implementation.md) | Leftcar v1 Implementation Plan |
| 2026-08-18 | [2026-08-18-rn-tauri-rebuild-design.md](plans/2026-08-18-rn-tauri-rebuild-design.md) | Leftcar 재구축 설계 RN 멀티윈도우 뷰어 + Tauri 호스트 |
| 2026-08-18 | [2026-08-18-rn-tauri-rebuild.md](plans/2026-08-18-rn-tauri-rebuild.md) | RN 멀티윈도우 뷰어 + Tauri 호스트 재구축 Implementation Plan |
| 2026-08-20 | [2026-08-20-public-release-prep-design.md](plans/2026-08-20-public-release-prep-design.md) | Leftcar Public 전환 준비 설계 |
| 2026-08-20 | [2026-08-20-public-release-prep.md](plans/2026-08-20-public-release-prep.md) | Leftcar Public 전환 준비 구현 계획 |
| 2026-08-25 | [2026-08-25-v0.2-hardening.md](plans/2026-08-25-v0.2-hardening.md) | Leftcar v0.2 하드닝 구현 계획 (보안·검증·릴리스·아키텍처) |
| 2026-08-26 | [2026-08-26-recovery-fec-abr-zerocopy-design.md](plans/2026-08-26-recovery-fec-abr-zerocopy-design.md) | 설계: 프레임 드랍 원인 제거 회복 정책 재설계 + FEC/ABR + Windows 제로카피 |
| 2026-08-26 | [2026-08-26-recovery-fec-abr-zerocopy.md](plans/2026-08-26-recovery-fec-abr-zerocopy.md) | 회복 정책 재설계·FEC·ABR·Windows 제로카피 구현 계획 |
| 2026-08-26 | [2026-08-26-usb-aoap-transport-design.md](plans/2026-08-26-usb-aoap-transport-design.md) | USB(AOAP) 전송 경로 설계 USB 우선 + Wi-Fi 보조 |
| 2026-08-26 | [2026-08-26-usb-aoap-transport.md](plans/2026-08-26-usb-aoap-transport.md) | USB(AOAP) 전송 경로 구현 계획 |
| 2026-09-01 | [2026-09-01-usb-display-extension-design.md](plans/2026-09-01-usb-display-extension-design.md) | USB 화면 확장 3종 설계 연결 상태 가시성 · 가상 디스플레이 · USB 물리 검증 |
| 2026-09-01 | [2026-09-01-usb-display-extension.md](plans/2026-09-01-usb-display-extension.md) | USB 화면 확장 3종 구현 계획 |
| 2026-09-03 | [2026-09-03-cursor-separation-design.md](plans/2026-09-03-cursor-separation-design.md) | 설계: 커서 분리 위치 스트림 옵트인 (LCD1) |
| 2026-09-03 | [2026-09-03-cursor-separation.md](plans/2026-09-03-cursor-separation.md) | 커서 분리 (LCD1 위치 스트림) Implementation Plan |
| 2026-09-03 | [2026-09-03-tablet-display-extension-design.md](plans/2026-09-03-tablet-display-extension-design.md) | 설계: 태블릿 화면 확장 (덮개 닫힘 유일 화면 모드 포함) |
| 2026-09-03 | [2026-09-03-tablet-display-extension.md](plans/2026-09-03-tablet-display-extension.md) | 태블릿 화면 확장 구현 계획 (Tablet Display Extension) |
| 2026-09-05 | [2026-09-05-sidecar-quality-proposal.md](plans/2026-09-05-sidecar-quality-proposal.md) | Sidecar 사용성·전송 품질 개선 제안 |
| 2026-09-06 | [2026-09-06-viewer-display-sizing-design.md](plans/2026-09-06-viewer-display-sizing-design.md) | 뷰어 주도 가상 화면 크기 설계 (안 A) |
| 2026-09-06 | [2026-09-06-viewer-display-sizing.md](plans/2026-09-06-viewer-display-sizing.md) | Viewer-Driven Display Sizing Implementation Plan |
| 2026-09-07 | [2026-09-07-responsive-streaming.md](plans/2026-09-07-responsive-streaming.md) | Response-first streaming implementation plan |
| 2026-09-09 | [2026-09-09-xr-gap-development.md](plans/2026-09-09-xr-gap-development.md) | XR 갭 리뷰 개발 계획 |
| 2026-10-13 | [2026-10-13-performance-security.md](plans/2026-10-13-performance-security.md) | 성능·안전성·외부망 전면 개선 |
| 2026-10-19 | [2026-10-19-viewer-diagnostics.md](plans/2026-10-19-viewer-diagnostics.md) | Viewer Diagnostics Capture + Export Implementation Plan |
| 2026-10-20 | [2026-10-20-thermal-cadence-rendezvous-plan.md](plans/2026-10-20-thermal-cadence-rendezvous-plan.md) | Thermal 자원 상한·표시 cadence 계측·랑데부 실험 1·UI/UX 구현 계획 |
| 2026-11-01 | [2026-11-01-linux-host.md](plans/2026-11-01-linux-host.md) | Linux Host 구현 계획 |
| 2026-11-01 | [2026-11-01-typing-pinch-click-suppression.md](plans/2026-11-01-typing-pinch-click-suppression.md) | 타이핑 중 핀치 오클릭 억제 (GXR 손 추적 포인터) |
| 2026-11-02 | [2026-11-02-linux-nvenc-60fps.md](plans/2026-11-02-linux-nvenc-60fps.md) | Linux Host 하드웨어 인코딩(NVENC)과 60fps 계획 |
| 2026-11-06 | [2026-11-06-gpui-rustra-migration-design.md](plans/2026-11-06-gpui-rustra-migration-design.md) | GPUI + Rustra 마이그레이션 설계 (host GPUI 전환 + viewer 코어 Rust 공유) |
| 2026-11-06 | [2026-11-06-gpui-rustra-migration.md](plans/2026-11-06-gpui-rustra-migration.md) | GPUI + Rustra 마이그레이션 계획 (host GPUI 전환 + viewer 코어 Rust 공유) |
| 2026-11-09 | [2026-11-09-ci-windows-km-architecture.md](plans/2026-11-09-ci-windows-km-architecture.md) | CI 차단 해제: Windows virtual_display cfg + KM architecture 32 |
| 2026-11-12 | [2026-11-12-unikit-migration-cleanup.md](plans/2026-11-12-unikit-migration-cleanup.md) | unikit-bridge 마이그레이션 부채 정리 |
| 2026-11-12 | [2026-11-12-windows-host-exe.md](plans/2026-11-12-windows-host-exe.md) | Windows Host exe 산출과 빌드 회복 계획 |
| 2026-12-05 | [2026-12-05-desktop-viewer.md](plans/2026-12-05-desktop-viewer.md) | 데스크톱 설치·데스크톱 뷰어 계획 |

### 조사

| 날짜 | 문서 | 주제 |
| --- | --- | --- |
| 2026-08-25 | [2026-08-25_remote-screen-display-pipelines.md](research/2026-08-25_remote-screen-display-pipelines.md) | 다른 원격 프로그램들은 화면을 어떻게 보여주는가 |
| 2026-09-03 | [2026-09-03_cgvd-spark-results.md](research/2026-09-03_cgvd-spark-results.md) | CGVirtualDisplay 스파크 실측 결과 |
| 2026-09-03 | [2026-09-03_next-work-candidates.md](research/2026-09-03_next-work-candidates.md) | 다음 작업 후보 다방면 조사 |
| 2026-09-03 | [2026-09-03_opendisplay-comparison.md](research/2026-09-03_opendisplay-comparison.md) | OpenDisplay(opendisplay.app) vs Leftcar 무엇을 배울 것인가 |
| 2026-09-13 | [2026-09-13-completion-readiness.md](research/2026-09-13-completion-readiness.md) | Leftcar 마무리 조사: 후보 통합부터 실사용·출시까지 |
| 2026-09-13 | [2026-09-13-dependency-readiness.md](research/2026-09-13-dependency-readiness.md) | 의존성 배포 준비 조사와 수정 |
| 2026-09-14 | [2026-09-14-dependency-license-review-fix.md](research/2026-09-14-dependency-license-review-fix.md) | 라이선스 수집기 리뷰 수정 |
| 2026-09-14 | [2026-09-14-dependency-readiness.md](research/2026-09-14-dependency-readiness.md) | 의존성 후속 검증 |
| 2026-09-20 | [2026-09-20-two-display-status-report.md](research/2026-09-20-two-display-status-report.md) | 2디스플레이(splitVertical) 상태 보고서 2026-09-20 |
| 2026-09-22 | [2026-09-22-virtual-display-shutdown-audit.md](research/2026-09-22-virtual-display-shutdown-audit.md) | 가상(확장) 화면 종료 수명주기 감사 |
| 2026-09-24 | [2026-09-24-cgvd-deactivate-investigation.md](research/2026-09-24-cgvd-deactivate-investigation.md) | CGVirtualDisplay deactivate 계열 비공개 API 조사 |
| 2026-09-24 | [2026-09-24-ui-regression-runtime-diagnosis.md](research/2026-09-24-ui-regression-runtime-diagnosis.md) | UI 회귀 런타임 실패 진단 `useState` null pageerror 근본 원인 |
| 2026-09-24 | [2026-09-24-wifi-km-android-feasibility.md](research/2026-09-24-wifi-km-android-feasibility.md) | Wi-Fi 기반 Android 전역 KM(키보드·마우스) 타당성 조사 |
| 2026-09-25 | [2026-09-25-wifi-km-full-parity-gap.md](research/2026-09-25-wifi-km-full-parity-gap.md) | Wi-Fi 양방향 KM 완전 패리티 격차 조사 (full-parity-gap) |
| 2026-09-25 | [2026-09-25-wifi-km-macos-feasibility.md](research/2026-09-25-wifi-km-macos-feasibility.md) | Wi-Fi 양방향 KM macOS 측 타당성 조사 (mac-feasibility) |
| 2026-10-03 | [2026-10-03-adb-leftcar-live-connection-validation.md](research/2026-10-03-adb-leftcar-live-connection-validation.md) | ADB Leftcar 라이브 연결 검증 |
| 2026-10-03 | [2026-10-03-usb-adb-leftcar-connection-validation.md](research/2026-10-03-usb-adb-leftcar-connection-validation.md) | USB ADB 진단 및 태블릿 Leftcar 세션 복원 검증 |
| 2026-10-03 | [2026-10-03-wifi-km-connected-device-validation.md](research/2026-10-03-wifi-km-connected-device-validation.md) | 연결 기기 실측 태블릿·Mac 직접 Wi-Fi (무선 ADB 미사용) |
| 2026-10-03 | [2026-10-03-wifi-km-end-to-end-implementation-result.md](research/2026-10-03-wifi-km-end-to-end-implementation-result.md) | Full KM implementation status: BLOCKED |
| 2026-10-04 | [2026-10-04-input-sharing-existing-implementations.md](research/2026-10-04-input-sharing-existing-implementations.md) | 기존 Mac–Android 입력 공유 구현 비교 |
| 2026-10-04 | [2026-10-04-wifi-km-foundation-validation.md](research/2026-10-04-wifi-km-foundation-validation.md) | Wi-Fi KM 기반 통합 검증 안전 계약 정렬과 전체 목표 격차 (foundation-integration) |
| 2026-10-05 | [2026-10-05-tailscale-remote-access.md](research/2026-10-05-tailscale-remote-access.md) | Tailscale 원격 접속 현황 조사 및 실행 구현 계획 |
| 2026-10-05 | [2026-10-05-tailscale-viewer-failure-modes.md](research/2026-10-05-tailscale-viewer-failure-modes.md) | Tailscale 뷰어 접속 실패 모드 진단 |
| 2026-10-13 | [2026-10-13-project-comparison.md](research/2026-10-13-project-comparison.md) | Leftcar 외부 접속·성능·안전성 비교 |
| 2026-11-22 | [2026-11-22-udp-stability-auto-simplification.md](research/2026-11-22-udp-stability-auto-simplification.md) | GXR 34fps dip 원인 규명과 UDP 안정성 자동화 단순화 |
| 2026-11-24 | [2026-11-24-host-4k-congestion-collapse.md](research/2026-11-24-host-4k-congestion-collapse.md) | Host 4K 혼잡 붕괴로 인한 세션 종료 진단 |
| 2026-12-05 | [2026-12-05-linux-media-recovery-adaptive.md](research/2026-12-05-linux-media-recovery-adaptive.md) | Linux Host 미디어 경로: 복구·적응·코덱 개선 |
| 2027-01-02 | [2027-01-02-stream-lab-1080p60-baseline.md](research/2027-01-02-stream-lab-1080p60-baseline.md) | 스트림 랩 1080p60 내부 기준선(에뮬레이터 수준) |

### 그 밖의 디렉터리

- [templates/](templates/): [작업 인계 템플릿](templates/task-handoff.md), [벤치마크 결과 템플릿](templates/benchmark-result.md)
- [evidence/](evidence/README.md): 2026-09-16 검증의 텍스트 증거 파일. 개인 정보를 가린 뒤 넣었다
- [screen-guide/](screen-guide/): [화면 안내](screen-guide/README.md), 캡처 이미지, [화면 크기 검토](screen-guide/size-review.md)
- [research/2026-10-03-input-sharing-review/](research/2026-10-03-input-sharing-review/README.md): 입력 공유 작업의 리뷰·패치·증거 파일
- [superpowers/](superpowers/): 2026-08~10의 계획·설계·증거 파일
- [decisions/](decisions/): 위의 결정 기록
