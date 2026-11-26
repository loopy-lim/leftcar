export const copy = {
  "ko": {
    "common": {
      "close": "닫기",
      "languageTitle": "언어",
      "open": "열기",
      "refresh": "새로고침",
      "retry": "다시 시도",
      "stop": "정지"
    },
    "viewer": {
      "activeStreamsSection": "현재 공유 중인 화면",
      "btnConnectAction": "연결하기",
      "btnSettings": "설정",
      "connectedHostLabel": "연결된 컴퓨터:",
      "connectingToHost": "연결하는 중…",
      "currentlyStreaming": "스트리밍 중",
      "deviceLabel": "Android 뷰어",
      "displaysSectionTitle": "열어 볼 화면 선택",
      "emptyDisplays": "열 수 있는 화면이 없습니다.",
      "errConnectFailed": "컴퓨터와 연결할 수 없습니다. Leftcar가 실행 중인지 확인해 주세요.",
      "errGeneric": "문제가 발생했습니다. 잠시 후 다시 시도해 주세요.",
      "errHostTimeout": "컴퓨터가 응답하지 않습니다. 같은 네트워크인지 확인한 뒤 다시 시도해 주세요.",
      "errUnauthorized": "컴퓨터의 연결 승인이 필요합니다.",
      "navCatalog": "화면 선택",
      "openingScreen": "화면을 여는 중…",
      "pairingBusy": "컴퓨터와 연결 승인을 진행하는 중입니다…",
      "pairingRequiredDesc": "컴퓨터 화면의 6자리 연결 코드를 입력해 주세요.",
      "pairingRequiredTitle": "연결 승인이 필요해요",
      "primaryDisplay": "주 화면",
      "qrApprovalWaitDesc": "연결 요청을 보냈어요. 컴퓨터 화면의 [허용]을 누르면 자동으로 연결됩니다.",
      "searchingDisplays": "사용할 수 있는 화면을 찾는 중입니다…",
      "secondaryDisplay": "보조 화면",
      "settingsTitle": "스트리밍 및 뷰어 설정",
      "standbyBadge": "연결 안 됨",
      "streamStopFailed": "이 화면을 종료하지 못했습니다. 다시 시도해 주세요."
    },
    "guest": {
      "catalogOnlyNotice": "이 미리보기 빌드는 화면 목록까지만 지원합니다.",
      "grantPendingDesc": "호스트 기기 목록에서 이 기기의 화면 접근을 허용해 주세요. 허용하면 목록이 자동으로 나타납니다.",
      "grantPendingTitle": "화면 접근 대기 중",
      "hostKeyResetNotice": "컴퓨터의 보안 키가 달라 연결 기억을 지웠습니다. 새 연결 코드로 다시 연결해 주세요."
    }
  },
  "en": {
    "common": {
      "close": "Close",
      "languageTitle": "Language",
      "open": "Open",
      "refresh": "Refresh",
      "retry": "Retry",
      "stop": "Stop"
    },
    "viewer": {
      "activeStreamsSection": "Active Screen Streams",
      "btnConnectAction": "Connect",
      "btnSettings": "Settings",
      "connectedHostLabel": "Connected Computer:",
      "connectingToHost": "Connecting…",
      "currentlyStreaming": "Streaming",
      "deviceLabel": "Android Viewer",
      "displaysSectionTitle": "Select Display to View",
      "emptyDisplays": "No displays available.",
      "errConnectFailed": "Cannot connect to the computer. Check that Leftcar is running.",
      "errGeneric": "Something went wrong. Please try again in a moment.",
      "errHostTimeout": "The computer is not responding. Check that both devices are on the same network and try again.",
      "errUnauthorized": "Pairing approval from the computer is required.",
      "navCatalog": "Select Display",
      "openingScreen": "Opening screen…",
      "pairingBusy": "Approving the connection with your computer…",
      "pairingRequiredDesc": "Enter the 6-digit pairing code shown on your computer screen.",
      "pairingRequiredTitle": "Pairing Required",
      "primaryDisplay": "Primary",
      "qrApprovalWaitDesc": "Pairing request sent. Tap Allow on your computer to finish.",
      "searchingDisplays": "Searching for available displays…",
      "secondaryDisplay": "Secondary",
      "settingsTitle": "Streaming & Viewer Settings",
      "standbyBadge": "Not connected",
      "streamStopFailed": "Could not stop this screen. Please retry."
    },
    "guest": {
      "catalogOnlyNotice": "This preview build lists screens only.",
      "grantPendingDesc": "Allow screen access for this device in the host's device list. The screens appear here automatically once allowed.",
      "grantPendingTitle": "Waiting for screen access",
      "hostKeyResetNotice": "The computer's security key changed, so the saved connection was cleared. Pair again with a new code."
    }
  }
} as const;
