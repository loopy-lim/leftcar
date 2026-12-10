# Linux에서 로컬 화면과 별도의 작업 공간 열기

`tools/linux-workspace.sh`는 물리 모니터나 기존 Wayland 세션을 사용하지 않는 데스크톱을 열고 별도의 Leftcar Host를 연결한다. 기본값은 Sway(`HEADLESS-1`)이고, 실험용 `--hyprland` 옵션은 독립 Hyprland 세션의 `LEFTCAR-1`을 연다. 뷰어에서는 일반 컴퓨터를 추가하듯 페어링한다. 「내 작업 공간」 탭에서 생성하거나 종료하는 기능은 아직 없다.

## 시작

1. Linux에 Sway, Foot, D-Bus, util-linux(`flock`, `setsid`)와 `leftcar-hostd`, `leftcar-cli`를 준비한다. Host 바이너리는 [개발 환경](dev-environment.md#호스트-cli-leftcar-cli-2026-11-12)과 같은 Rust 매니페스트로 빌드한다.
2. 사용자 계정에서 아래 명령을 실행한다. 기존 데스크톱을 중지할 필요는 없다. 경로는 작업 공간의 페어링, 승인, 설정을 보존하는 전용 디렉터리다. 명령을 실행한 터미널의 `Ctrl+C`로 Host와 컴포지터를 종료한다.

   ```sh
   bash tools/linux-workspace.sh "$HOME/.local/share/leftcar-remote-workspace"
   ```

   Host 바이너리가 `PATH`에 없으면 스크립트 두 번째 인자에 그 경로를 넘긴다. 이 Host는 일반 Host처럼 LAN에서 발견될 수 있다. 공유기 포트를 열 필요는 없고, UPnP WAN은 초기 상태에서 꺼져 있다. Tailscale로 접속할 때는 로그의 제어 포트를 사용한다. 기존 Host가 포트를 사용 중이면 새 Host는 다른 포트에 바인딩한다.

3. 시작 로그의 `Workspace panel files` 경로를 `panel_dir`에 넣고, 같은 Linux 계정의 다른 터미널에서 실행한다.

   ```sh
   workspace() {
     leftcar-cli --token-file "$panel_dir/panel-token" --port-file "$panel_dir/panel-port" "$@"
   }
   workspace sources
   workspace pair begin
   ```

   `workspace sources`에 작업 공간의 출력(`HEADLESS-1` 또는 `LEFTCAR-1`) 하나만 있는지 확인한다. **신뢰하는 기기만 승인한다.** 새 기기에 화면 접근을 허용하면 기본 설정에 따라 원격 입력까지 자동으로 켜질 수 있다. QR이나 페어링 코드를 외부에 게시하지 않는다.

   - QR로 추가하면 `workspace pair pending`으로 요청을 확인하고 `workspace pair approve OFFER_ID`로 승인한다. `OFFER_ID` 자리에 요청 ID를 넣는다. 새 기기는 이 단계에서 화면 접근도 허용된다.
   - 6자리 코드와 주소를 직접 입력해 추가하면 `workspace devices`로 기기를 확인한 뒤 `workspace devices grant`로 화면 접근을 승인한다. 승인 대기 기기가 여러 대면 `grant` 뒤에 기기 ID를 명시한다.

## 별도 Hyprland 작업 공간 (실험용)

Hyprland 0.56의 Lua 설정, Weston 15의 headless GL 백엔드, `bwrap`, `jq`가 필요하다. GPU 렌더 노드가 하나면 자동으로 고른다. 여럿이면 이 세션에서 사용할 `/dev/dri/renderD…`를 지정한다.

```sh
LEFTCAR_WORKSPACE_RENDER_NODE=/dev/dri/renderD130 \
  bash tools/linux-workspace.sh --hyprland "$HOME/.local/share/leftcar-hypr-workspace"
```

Weston은 물리 화면에 창을 띄우지 않는 렌더링 기반만 제공한다. 별도 Hyprland가 `LEFTCAR-1`을 만들고, 런처는 내부 출력 `WAYLAND-1`을 끈 뒤 `LEFTCAR-1`만 있는지 확인한다. 기존 Hyprland 인스턴스, KMS 디스플레이 장치와 물리 입력 장치는 새 컴포지터에 연결하지 않는다.

**현재 제한:** 기본 Aquamarine 0.15.1은 중첩 Wayland에서 부모가 제공하는 것보다 높은 `wl_compositor` 버전을 요청해 Weston 연결에 실패했다. 검증은 [Aquamarine 0.15.1의 Wayland 백엔드](https://github.com/hyprwm/aquamarine/blob/v0.15.1/src/backend/Wayland.cpp)에서 `wl_seat`, `xdg_wm_base`, `wl_compositor`, `wl_shm`의 요청 버전을 부모가 광고한 버전 이하로 제한한 빌드로 했다. 수정한 라이브러리 디렉터리를 런처 실행 시 `LD_LIBRARY_PATH`로 지정했고, 시스템 라이브러리는 교체하지 않았다. 호환 라이브러리가 없다면 기본 Sway 방식을 사용한다.

## 화면 보기와 원격 입력

뷰어에서 해당 작업 공간의 출력을 연다. 원격 입력이 꺼져 있으면 **제어 요청**을 눌러 요청을 보낸다. Linux 터미널에서 세션 번호를 확인한 뒤 입력을 승인하거나 해제한다.

```sh
workspace session requests
workspace session input 1 on
workspace session input 1 off
workspace session stop 1
```

`1` 대신 `workspace status` 또는 요청 목록에 표시된 세션 번호를 사용한다. 뷰어가 제어 요청 실패를 표시하면 요청 목록이 아니라 `workspace status`에서 현재 세션과 기기를 확인한다. 입력 변경은 현재 세션과 그 기기의 다음 연결에 적용된다. 입력만 해제하면 화면 보기는 유지된다. 입력을 승인하면 Foot 터미널에서 명령을 실행하거나 다른 Wayland 앱을 열 수 있다. 세션을 종료하면 해당 뷰어 스트림이 닫힌다.

## 격리 범위

- 같은 계정으로 실행할 때는 화면, 입력 경로, Leftcar 상태가 나뉜다. 파일 권한은 그 Linux 계정의 권한 그대로다. 다른 사람과 공유하거나 파일 접근까지 격리해야 하면 원격 전용 OS 계정이나 게스트 VM에서 실행한다. 이 스크립트는 계정을 만들지 않는다.
- 작업 공간은 영상 호환성을 위해 H.264가 기본이다. `LEFTCAR_LINUX_CODEC=auto`로 실행하면 일반 Linux Host의 코덱 선택을 쓴다.
- macOS의 Leftcar 확장 화면은 별도 로그인 세션이 아니다. Mac 로컬 화면과 분리하려면 macOS 게스트에서 Host를 실행한다. 이 Linux 런처는 macOS에서 사용할 수 없다.

## 확인한 동작

Sway 1.12의 `HEADLESS-1`을 Android API 35 x86_64 폴더블에서 H.264로 열었다. 코드 페어링 뒤 화면 승인 전에는 소스가 보이지 않았다. CLI로 입력을 켜면 테스트 문자열이 작업 공간 터미널에 입력되고, 끄면 문자가 추가되지 않았다. 좁은 화면과 넓은 화면을 오가도 같은 터미널이 유지됐다. 기존 물리 화면은 캡처하지 않았다.

뷰어의 제어 요청 버튼은 이 테스트에서 요청 확인에 실패했다. CLI에서 기기와 세션을 확인하고 직접 승인하는 경로를 검증했다. HEVC는 x86_64에서도 디코더 복구가 반복됐다. 실제 Fold 8, 공용 인터넷 경로의 영상, macOS 게스트는 이 검사에 포함하지 않았다.

Hyprland 0.56.2와 Weston 15.0.1 조합에서는 작업 공간 Host가 `LEFTCAR-1`(1920×1080)만 열거했다. 실물 Mac에서 Tailscale로 H.264 테스트 영상을 받아 임시 AppKit 창에 표시했다. 기존 Hyprland와 기존 Host는 유지됐다. 배포용 뷰어와 Hyprland 원격 입력은 이 테스트에서 검증하지 않았다.
