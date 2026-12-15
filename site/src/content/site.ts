const repo = 'https://github.com/loopy-lim/leftcar';

export interface NavItem {
  id: string;
  label: string;
  href: string;
  external?: boolean;
}

export interface StepItem {
  number: string;
  title: string;
  description: string;
}

export interface FeatureItem {
  id: string;
  title: string;
  description: string;
}

export interface SecurityItem {
  id: string;
  title: string;
  description: string;
}

export interface PlatformItem {
  id: string;
  platform: string;
  target: string;
  packageLabel: string;
  statusNote: string;
  primary?: boolean;
}

export interface DemoMonitor {
  id: 'editor' | 'logs' | 'notes';
  shortLabel: string;
  windowTitle: string;
  resolution: string;
  mbps: number;
}

export const SITE_CONTENT = {
  brand: {
    name: 'Leftcar',
    tagline: '왼손에 들어 둘 작은 보조 화면',
    releaseVersion: 'v0.1.16',
  },
  nav: [
    { id: 'start', label: '연결 방법', href: '#start' },
    { id: 'features', label: '주요 기능', href: '#features' },
    { id: 'security', label: '보안', href: '#security' },
    { id: 'status', label: '설치 파일', href: '#status' },
    { id: 'github', label: 'GitHub', href: repo, external: true },
  ] as NavItem[],
  hero: {
    eyebrow: 'Mac, Windows, Linux(프리뷰) → Android · 오픈 소스 MIT',
    headline: ['컴퓨터 화면을', '내 태블릿에.'],
    subcopy:
      'Android 폰, 태블릿, 대화면 기기에서 승인한 모니터마다 새 창을 엽니다. 계정 없이 같은 네트워크에서 직접 연결하고, 키보드와 포인터는 필요할 때만 넘겨주세요.',
    ctaPrimary: { label: '설치 파일 받기', url: `${repo}/releases/latest` },
    ctaSecondary: { label: '연결 방법 보기', url: '#start' },
    releaseFact: '최신 공개 릴리스 v0.1.16 · 계정·클라우드 서버 없음',
  },
  demo: {
    caption: 'Android 태블릿 다중 창과 Host 제어 미리보기',
    deviceLabel: 'Galaxy Tab S9 · LAN 직접 연결',
    hostLabel: 'Leftcar Host',
    monitors: [
      {
        id: 'editor',
        shortLabel: '모니터 1',
        windowTitle: '모니터 1 · 코드 편집기',
        resolution: '2560×1600',
        mbps: 12.4,
      },
      {
        id: 'logs',
        shortLabel: '모니터 2',
        windowTitle: '모니터 2 · 실행 로그',
        resolution: '1920×1080',
        mbps: 9.2,
      },
      {
        id: 'notes',
        shortLabel: '모니터 3',
        windowTitle: '모니터 3 · 발표 메모',
        resolution: '1920×1080',
        mbps: 7.6,
      },
    ] as DemoMonitor[],
  },
  steps: {
    title: '처음 연결하기',
    lead: '별도 회원가입이나 중계 서버 설정 없이 세 단계로 시작합니다.',
    items: [
      {
        number: '01',
        title: '두 기기에 설치',
        description: '컴퓨터에는 Host를, Android 폰이나 태블릿에는 Viewer를 설치합니다.',
      },
      {
        number: '02',
        title: 'QR로 연결하고 화면 승인',
        description: '같은 네트워크에서 QR이나 6자리 연결 코드로 기기를 묶고, Host에서 보여 줄 모니터만 직접 승인합니다.',
      },
      {
        number: '03',
        title: '모니터마다 새 창으로 열기',
        description: '승인한 화면을 원하는 만큼 독립 창으로 띄웁니다. 원격 조작도 Host가 허용한 세션에서만 동작합니다.',
      },
    ] as StepItem[],
  },
  features: {
    title: '주요 기능',
    lead: 'PC 화면을 Android에서, 여러 창으로.',
    items: [
      {
        id: 'multi-window',
        title: '모니터 하나가 독립된 창 하나로',
        description:
          '별도 전용 기술이 아니라 Android 표준 다중 창을 씁니다. 태블릿 분할 화면이나 대화면 XR 공간에서 창마다 따로 옮기고 크기를 바꾸세요. 한 창을 닫아도 나머지는 그대로 남습니다.',
      },
      {
        id: 'native-path',
        title: '영상을 가리지 않는 네이티브 경로',
        description:
          '압축 영상과 입력 데이터는 UI 레이어를 거치지 않고 네이티브 캡처·인코더·디코더로 곧장 오갑니다. 잘 나오는 원격 화면 위를 상태창이나 팁으로 덮지 않습니다.',
      },
      {
        id: 'remote-input',
        title: '키보드와 포인터, 필요할 때만',
        description:
          '화면 보기가 기본입니다. 입력을 허용하면 포인터는 영상 주사율에 맞춰 매끄럽게 따르고 키와 클릭은 누락 없이 전달됩니다. 창에서 초점이 벗어나면 눌린 키를 자동으로 풀어 줍니다.',
      },
      {
        id: 'network-paths',
        title: '로컬 직접 연결 우선, 유연한 확장',
        description:
          '같은 LAN의 직접 연결을 성능 기준선으로 삼습니다. 작업 환경에 맞춰 Tailscale 주소, USB(AOAP), 선택적 WAN UPnP나 릴레이 경로로 연결 범위를 넓힐 수 있습니다.',
      },
    ] as FeatureItem[],
  },
  security: {
    title: '화면은 민감합니다.',
    lead: '승인한 기기에만 보여 주고, 공유 중단과 입력 제어 권한은 늘 컴퓨터에 남겨 둡니다.',
    items: [
      {
        id: 'encrypted',
        title: 'QR 검증 뒤 전 구간 암호화',
        description:
          '첫 연결에서 QR 코드나 일회용 코드로 컴퓨터를 확인하고, 그 뒤로 오가는 화면과 입력 데이터는 모두 암호화해 주고받습니다.',
      },
      {
        id: 'per-display',
        title: '기기별 디스플레이 명시적 승인',
        description:
          '페어링만으로는 화면이 열리지 않습니다. Host에서 기기마다 어떤 모니터를 볼 수 있는지 직접 고르고, 원할 때 승인 목록에서 바로 뺄 수 있습니다.',
      },
      {
        id: 'host-visible',
        title: '항상 보이는 공유 상태와 즉시 중단',
        description:
          '화면을 보내는 동안 Host 창에 연결 기기와 공유 상태가 분명히 표시됩니다. 버튼 한 번으로 개별 세션이나 전체 공유를 바로 멈춥니다.',
      },
      {
        id: 'no-account',
        title: '계정·클라우드 강제 없음',
        description:
          '중앙 로그인 서버나 외부 계정 없이 내 기기끼리 직접 통신합니다. 페어링 자격은 각 운영체제의 보안 저장소에만 보관됩니다.',
      },
    ] as SecurityItem[],
    docLink: {
      label: '보안 설계와 권한 구조 자세히 보기',
      url: `${repo}/blob/main/docs/07-security-privacy.md`,
    },
  },
  status: {
    title: '지원 플랫폼과 설치 파일',
    lead: '공개 저장소의 같은 커밋 소스로 빌드한 Host와 Viewer 파일을 GitHub Releases에서 제공합니다.',
    items: [
      {
        id: 'macos',
        platform: 'macOS',
        target: 'Apple Silicon (arm64)',
        packageLabel: 'Host ZIP',
        statusNote: '주 검증 대상',
        primary: true,
      },
      {
        id: 'android',
        platform: 'Android',
        target: 'arm64 폰 · 태블릿 · 대화면·XR',
        packageLabel: 'Viewer APK',
        statusNote: '공개 릴리스',
      },
      {
        id: 'windows',
        platform: 'Windows',
        target: 'x64 PC',
        packageLabel: 'Host EXE (NSIS)',
        statusNote: '실기기 검증 별도',
      },
      {
        id: 'linux',
        platform: 'Linux',
        target: 'x64 Wayland (wlroots 계열)',
        packageLabel: 'Host deb / AppImage',
        statusNote: '미서명 프리뷰',
      },
    ] as PlatformItem[],
    signingNotice: {
      title: 'Windows·Linux는 첫 실행 시 운영체제 경고가 뜰 수 있습니다',
      description:
        'macOS는 v0.1.15부터 Developer ID 서명과 Apple 공증을 받습니다. Windows와 Linux 파일은 아직 미서명이라 첫 실행 때 운영체제 경고가 뜰 수 있습니다. 파일 변조가 아닌 표준 절차이며, 릴리스마다 함께 올리는 SHA256SUMS.txt로 무결성을 확인할 수 있습니다.',
    },
    releaseLink: {
      label: '최신 릴리스 내려받기 (v0.1.16)',
      url: `${repo}/releases/latest`,
    },
    supportLink: {
      label: '지원 범위와 검증 상태 보기',
      url: `${repo}/blob/main/docs/completion-and-support.md`,
    },
  },
  stack: {
    title: '열린 구조, MIT 라이선스',
    items: 'Rust workspace, Native Shell, Expo / React Native, Rustra 계약, 네이티브 캡처·디코더',
    description:
      '명령·상태·오류의 경계는 Rustra가 관리하는 계약(Rust↔TypeScript)으로 정의하고, 제품 로직은 TypeScript와 Rust로 작성합니다.',
  },
  footer: {
    links: [
      { id: 'repo', label: 'GitHub', url: repo },
      { id: 'releases', label: '릴리스', url: `${repo}/releases/latest` },
      { id: 'docs', label: '사용 문서', url: `${repo}/blob/main/docs/README.md` },
      { id: 'support', label: '지원 범위', url: `${repo}/blob/main/docs/completion-and-support.md` },
      { id: 'privacy', label: '보안과 권한', url: `${repo}/blob/main/docs/07-security-privacy.md` },
    ],
    copyright: 'Leftcar · MIT License',
  },
};
