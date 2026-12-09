import { readFileSync } from 'node:fs';

export const MACOS_SIGNING_MODES = ['notarized', 'ad-hoc'];
const BLOCK = /<!-- leftcar:macos (notarized|ad-hoc) -->\n([\s\S]*?)<!-- \/leftcar:macos -->\n?/g;

export function renderInstallGuidance(text, { macos }) {
  if (!MACOS_SIGNING_MODES.includes(macos)) throw new Error(`macos must be one of ${MACOS_SIGNING_MODES.join(', ')}`);
  let rendered = false;
  const output = text.replace(BLOCK, (whole, mode, body) => {
    if (mode !== macos) return '';
    rendered = true;
    return body;
  });
  if (!rendered) throw new Error(`Install guidance has no macOS ${macos} block`);
  return output.replace(/\n{3,}/g, '\n\n');
}

export function composeReleaseNotes({ tagNotes = '', guidance, macos }) {
  const notes = tagNotes.trim();
  return `${notes ? `${notes}\n\n` : ''}${renderInstallGuidance(guidance, { macos })}`;
}

if (process.argv[1] === new URL(import.meta.url).pathname) {
  const args = process.argv.slice(2);
  const options = {};
  const positionals = [];
  for (let index = 0; index < args.length; index += 1) {
    const token = args[index];
    if (!token.startsWith('--')) { positionals.push(token); continue; }
    const value = args[index + 1];
    options[token] = value !== undefined && !value.startsWith('--') ? args[++index] : true;
  }
  const [guidance] = positionals;
  const macos = options['--macos'];
  if (!guidance || typeof macos !== 'string') throw new Error('Usage: node tools/release-notes.mjs <install-guidance.md> --macos <notarized|ad-hoc> [--tag-notes-file <file>]');
  const tagNotes = options['--tag-notes-file'] ? readFileSync(options['--tag-notes-file'], 'utf8') : '';
  process.stdout.write(composeReleaseNotes({ tagNotes, guidance: readFileSync(guidance, 'utf8'), macos }));
}
