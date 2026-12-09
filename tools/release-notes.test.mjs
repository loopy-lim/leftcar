import { test, expect } from 'vitest';
import { composeReleaseNotes, renderInstallGuidance } from './release-notes.mjs';

const guidance = [
  '## 설치 참고',
  '',
  'intro',
  '',
  '<!-- leftcar:macos notarized -->',
  '### macOS (서명·공증)',
  '',
  '- 바로 실행된다.',
  '<!-- /leftcar:macos -->',
  '<!-- leftcar:macos ad-hoc -->',
  '### macOS (ad-hoc)',
  '',
  '- 차단 알림이 뜨면 "그래도 열기".',
  '<!-- /leftcar:macos -->',
  '',
  '### Windows',
  '',
  '- SmartScreen',
  '',
].join('\n');

test('install guidance keeps only the macOS block of the built signing mode', () => {
  const notarized = renderInstallGuidance(guidance, { macos: 'notarized' });
  expect(notarized).toContain('바로 실행된다.');
  expect(notarized).not.toContain('그래도 열기');
  expect(notarized).not.toContain('leftcar:macos');
  const adhoc = renderInstallGuidance(guidance, { macos: 'ad-hoc' });
  expect(adhoc).toContain('그래도 열기');
  expect(adhoc).not.toContain('바로 실행된다.');
  for (const text of [notarized, adhoc]) {
    expect(text).toContain('intro');
    expect(text).toContain('### Windows');
    expect(text).not.toMatch(/\n{3,}/);
  }
});

test('release notes lead with the tag annotation and reject unknown or missing modes', () => {
  expect(composeReleaseNotes({ tagNotes: 'changes\n', guidance, macos: 'notarized' })).toMatch(/^changes\n\n## 설치 참고\n/);
  expect(() => renderInstallGuidance(guidance, { macos: 'signed' })).toThrow('macos must be one of');
  expect(() => renderInstallGuidance('no blocks', { macos: 'ad-hoc' })).toThrow('no macOS ad-hoc block');
});
