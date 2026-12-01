export interface Feature {
  id: string;
  title: string;
  description: string;
}

export interface SecurityItem {
  id: string;
  title: string;
  description: string;
}

export interface StatusItem {
  id: string;
  title: string;
  status: string;
  highlight: boolean;
}

export interface FooterLink {
  id: string;
  label: string;
  url: string;
}

export const SITE_CONTENT = {
  hero: {
    badge: '오픈 소스 · MIT 라이선스',
    headline: '승인한 PC 화면을, 손안의 여러 창으로',
    subcopy: 'Mac이나 Windows의 화면을 Android에서 여세요. 디스플레이마다 별도 창을 열고, 필요할 때만 키보드와 마우스로 조작할 수 있습니다.',
    cta1: {
      label: '최신 릴리스에서 받기',
      url: 'https://github.com/loopy-lim/leftcar/releases/latest',
    },
    cta2: {
      label: 'GitHub에서 보기',
      url: 'https://github.com/loopy-lim/leftcar',
    },
  },
  features: [
    {
      id: 'f1',
      title: '여러 화면, 여러 창',
      description: '컴퓨터마다 Leftcar를 실행하고, 원하는 디스플레이를 Android에서 독립된 창으로 여세요. 특정 기기 전용 기능이 아니라 Android 표준 다중 창을 사용합니다.',
    },
    {
      id: 'f2',
      title: '같은 네트워크에서 직접 연결',
      description: '같은 로컬 네트워크에 있는 컴퓨터에 연결할 때는 릴레이를 거치지 않습니다.',
    },
    {
      id: 'f3',
      title: '키보드·포인터 조작',
      description: 'Host에서 원격 입력을 허용하면 Android에서 키보드와 포인터로 컴퓨터를 조작할 수 있습니다.',
    },
    {
      id: 'f4',
      title: '파일 전송·클립보드 동기화',
      description: '파일 전송과 클립보드 동기화는 선택 기능입니다. 두 기능 모두 Host와 Viewer 양쪽의 동의 게이트를 거칩니다.',
    },
  ] as Feature[],
  featuresLead: 'PC 화면을 폰에서, 여러 개로.',
  security: {
    lead: '화면을 볼 기기와 원격 입력을 허용할 기기를 Host에서 관리합니다.',
    items: [
      {
        id: 's1',
        title: '기기별 화면 승인',
        description: 'Host 사용자가 각 기기의 화면 접근을 명시적으로 승인해야 합니다.',
      },
      {
        id: 's2',
        title: '원격 입력 제어',
        description: 'Host에서 원격 입력 허용을 변경할 수 있습니다. 화면만 보려면 입력 권한이 필요하지 않습니다.',
      },
      {
        id: 's3',
        title: '암호화된 제어·미디어',
        description: 'QR 코드 또는 연결 코드로 기기를 등록한 뒤 화면과 입력 데이터를 암호화해 주고받습니다.',
      },
      {
        id: 's4',
        title: '로컬 네트워크 우선',
        description: '같은 네트워크에서 연결하는 것이 기본 사용 방식입니다. 외부망 연결은 별도 설정과 지원 여부 확인이 필요합니다.',
      },
    ] as SecurityItem[],
  },
  stack: {
    badges: ['Rust workspace', 'Tauri 2 (macOS/Windows Host)', 'Expo/React Native (Android Viewer)', '네이티브 캡처/디코더', 'CI'],
    description: '앱 로직은 TypeScript와 Rust로 작성합니다. 영상 캡처와 디코딩은 각 플랫폼의 네이티브 기능을 사용합니다.',
  },
  status: {
    lead: '설치 전에 사용하는 플랫폼의 지원 범위를 확인하세요.',
    items: [
      { id: 'st1', title: 'macOS Host', status: '우선 대상', highlight: true },
      { id: 'st2', title: 'Windows Host', status: 'x64 설치 파일 제공, 실기기 검증 별도', highlight: false },
      { id: 'st3', title: 'Linux Host', status: 'Wayland 개발 후보', highlight: false },
      { id: 'st4', title: 'Android Viewer', status: 'arm64 APK 제공', highlight: false },
      { id: 'st5', title: '앱 창 단독 캡처', status: '미지원', highlight: false },
    ] as StatusItem[],
    supportLink: {
      label: '지원 범위와 검증 상태 보기',
      url: 'https://github.com/loopy-lim/leftcar/blob/main/docs/completion-and-support.md',
    },
  },
  footer: {
    links: [
      { id: 'fl1', label: 'GitHub 저장소', url: 'https://github.com/loopy-lim/leftcar' },
      { id: 'fl2', label: '릴리스', url: 'https://github.com/loopy-lim/leftcar/releases' },
      { id: 'fl3', label: '문서', url: 'https://github.com/loopy-lim/leftcar/blob/main/docs/README.md' },
      { id: 'fl4', label: 'MIT License', url: 'https://github.com/loopy-lim/leftcar/blob/main/LICENSE' },
    ] as FooterLink[],
    copyright: 'Leftcar — 로컬 네트워크 기반 PC→Android 다중 화면 뷰어',
  },
};
