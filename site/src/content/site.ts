const repo = 'https://github.com/loopy-lim/leftcar';

export const SITE_CONTENT = {
  hero: {
    headline: ['컴퓨터 화면을', '내 태블릿에.'],
    subcopy: 'Android 폰과 태블릿에서 모니터마다 새 창을 여세요.',
    cta1: { label: '설치 파일 받기', url: `${repo}/releases/latest` },
    cta2: { label: '연결 방법', url: '#start' },
  },
  status: {
    items: [
      { title: 'Mac', status: 'Apple Silicon · Host ZIP' },
      { title: 'Windows', status: 'x64 · Host EXE (실기기 검증 별도)' },
      { title: 'Linux', status: 'x64 · Host deb/AppImage (Wayland, 미서명 프리뷰)' },
      { title: 'Android', status: 'arm64 · Viewer APK' },
    ],
    supportLink: { label: '지원 범위와 검증 상태 보기', url: `${repo}/blob/main/docs/completion-and-support.md` },
  },
  footer: {
    links: [
      { id: 'repo', label: 'GitHub', url: repo },
      { id: 'docs', label: '사용 문서', url: `${repo}/blob/main/docs/README.md` },
      { id: 'privacy', label: '보안과 권한', url: `${repo}/blob/main/docs/07-security-privacy.md` },
    ],
    copyright: 'Leftcar',
  },
};
