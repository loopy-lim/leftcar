const repo = 'https://github.com/loopy-lim/leftcar';
const releases = `${repo}/releases/latest`;
const support = `${repo}/blob/main/docs/completion-and-support.md`;
const privacy = `${repo}/blob/main/docs/07-security-privacy.md`;

export const SITE_CONTENT = {
  nav: [
    { label: '기능', href: '#features' },
    { label: '연결 방법', href: '#start' },
    { label: '보안', href: '#security' },
    { label: '설치 파일', href: '#status' },
    { label: 'GitHub', href: repo },
  ],
  releases,
  features: [
    { title: '모니터마다 따로 열기', description: 'Android에서 화면별로 창을 열고 크기를 조절하세요. 한 창을 닫아도 다른 창은 그대로 남습니다.' },
    { title: '영상에 집중하기', description: '기기의 네이티브 디코더로 영상을 재생합니다. 연결 상태나 사용 팁이 작업 화면을 가리지 않습니다.' },
    { title: '필요할 때만 제어하기', description: '화면을 보다가 제어를 요청하세요. 컴퓨터에서 입력을 허용하면 키보드와 마우스를 쓸 수 있습니다.' },
    { title: '가까운 컴퓨터 찾기', description: '같은 네트워크에서는 컴퓨터를 목록에서 고르세요. 자동 검색이 안 되면 주소를 직접 입력할 수 있습니다.' },
  ],
  steps: {
    title: '처음 연결하기',
    lead: '두 기기를 같은 네트워크에 연결하세요.',
    items: [
      {
        number: '01', title: '두 기기에 설치하기',
        description: '화면을 보낼 컴퓨터에는 Host를, Android 폰이나 태블릿에는 Viewer를 설치하세요. Linux에서 볼 때는 데스크톱 앱의 Viewer를 여세요.',
      },
      {
        number: '02', title: '컴퓨터 추가하기',
        description: 'Viewer에서 컴퓨터를 고르고 Host에 표시된 QR을 스캔하세요. 6자리 코드를 입력해도 됩니다.',
      },
      {
        number: '03', title: '모니터 열기',
        description: 'Host에서 기기 이름을 확인하고 공유할 화면을 승인하세요. Viewer에서 모니터별로 ‘열기’를 누르면 됩니다.',
      },
    ],
  },
  security: {
    title: '공유 범위는 컴퓨터에서 결정하세요.',
    items: [
      { title: '화면별 승인', description: '기기를 연결한 뒤에도 Host에서 승인한 모니터만 열 수 있습니다.' },
      { title: '암호화된 연결', description: '화면과 키보드·마우스 입력은 세션마다 새 키로 암호화해 전송합니다.' },
      { title: '입력과 공유 중단', description: 'Host에서 연결된 기기를 확인하고 원격 입력만 끄거나 화면 공유를 끝낼 수 있습니다.' },
    ],
    privacy,
  },
  status: {
    title: '기기별 설치 파일',
    lead: 'GitHub 릴리스에서 두 기기에 맞는 같은 버전의 파일을 받으세요. v0.1.16의 데스크톱 Viewer는 Linux에서만 원격 화면을 재생합니다. macOS와 Windows에서는 컴퓨터와 화면 목록까지 볼 수 있습니다.',
    items: [
      { platform: 'macOS', target: 'Apple Silicon', packageLabel: 'Host ZIP', statusNote: 'Apple 공증' },
      { platform: 'Windows', target: 'Windows 10 1903 이상 · x64', packageLabel: 'Host EXE', statusNote: '미서명 · 실기기 검증 전' },
      { platform: 'Linux', target: 'Hyprland · sway · x64', packageLabel: 'Host deb / AppImage', statusNote: '미서명 프리뷰' },
      { platform: 'Android', target: 'arm64 폰 · 태블릿', packageLabel: 'Viewer APK', statusNote: '내부 디버그 키 서명' },
    ],
    support,
  },
  footer: {
    links: [
      { id: 'repo', label: 'GitHub', url: repo },
      { id: 'releases', label: '릴리스', url: releases },
      { id: 'docs', label: '사용 문서', url: `${repo}/blob/main/docs/README.md` },
      { id: 'support', label: '지원 범위', url: support },
      { id: 'privacy', label: '보안과 권한', url: privacy },
    ],
    copyright: 'Leftcar · MIT License',
  },
};
