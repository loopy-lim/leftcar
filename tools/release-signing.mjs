import { spawnSync } from 'node:child_process';
import { lstat, open, readdir } from 'node:fs/promises';
import { join, relative, sep } from 'node:path';

const runDefault = (command, args) => spawnSync(command, args, { encoding: 'utf8' });
const output = result => `${result.stdout ?? ''}${result.stderr ?? ''}`;
const MACHO_MAGIC = new Set(['feedface', 'feedfacf', 'cefaedfe', 'cffaedfe', 'cafebabe', 'bebafeca']);

export function parseCodesignVerbose(text) {
  const value = key => text.split('\n').find(line => line.startsWith(`${key}=`))?.slice(key.length + 1) ?? null;
  const codeDirectory = text.split('\n').find(line => line.startsWith('CodeDirectory ')) ?? '';
  const teamIdentifier = value('TeamIdentifier');
  return {
    identifier: value('Identifier'),
    teamIdentifier: teamIdentifier && teamIdentifier !== 'not set' ? teamIdentifier : null,
    authorities: text.split('\n').filter(line => line.startsWith('Authority=')).map(line => line.slice('Authority='.length)),
    flags: (codeDirectory.match(/\(([^)]*)\)/)?.[1] ?? '').split(',').filter(Boolean),
    timestamp: text.split('\n').some(line => line.startsWith('Timestamp=')),
  };
}

export async function isMachO(path) {
  const handle = await open(path, 'r');
  try {
    const bytes = Buffer.alloc(4);
    const { bytesRead } = await handle.read(bytes, 0, 4, 0);
    return bytesRead === 4 && MACHO_MAGIC.has(bytes.toString('hex'));
  } finally {
    await handle.close();
  }
}

export async function machOFiles(directory) {
  const files = [];
  for (const name of (await readdir(directory)).sort()) {
    const path = join(directory, name);
    const stat = await lstat(path);
    if (stat.isDirectory()) files.push(...await machOFiles(path));
    else if (stat.isFile() && stat.size >= 4 && await isMachO(path)) files.push(path);
  }
  return files;
}

export function signatureProblems(file, signature, { executable, team, identity }) {
  const problems = [];
  if (signature.flags.includes('adhoc') || signature.flags.includes('linker-signed')) problems.push(`${file}: ad-hoc or linker signature`);
  if (!signature.timestamp) problems.push(`${file}: no secure timestamp`);
  if (!signature.teamIdentifier) problems.push(`${file}: no TeamIdentifier`);
  else if (team && signature.teamIdentifier !== team) problems.push(`${file}: TeamIdentifier ${signature.teamIdentifier}, expected ${team}`);
  if (executable && !signature.flags.includes('runtime')) problems.push(`${file}: hardened runtime is off`);
  if (identity && signature.authorities[0] !== identity) problems.push(`${file}: signed by ${signature.authorities[0] ?? 'no recorded authority'}`);
  return problems;
}

export async function verifyBundleSignatures(app, { identity = null, run = runDefault } = {}) {
  const seal = run('/usr/bin/codesign', ['--verify', '--deep', '--strict', app]);
  if (seal.status !== 0) throw new Error(`Strict seal verification failed for ${app}: ${output(seal).trim()}`);
  const files = await machOFiles(app);
  const executableName = run('/usr/bin/plutil', ['-extract', 'CFBundleExecutable', 'raw', '-o', '-', join(app, 'Contents/Info.plist')]).stdout?.trim();
  const main = join(app, 'Contents/MacOS', executableName ?? '');
  if (!executableName || !files.includes(main)) throw new Error(`Main executable is not a sealed Mach-O file: ${main}`);
  const signatures = new Map();
  for (const file of files) {
    const detail = run('/usr/bin/codesign', ['-dvv', file]);
    if (detail.status !== 0) throw new Error(`Cannot inspect the signature of ${file}: ${output(detail).trim()}`);
    signatures.set(file, parseCodesignVerbose(output(detail)));
  }
  const team = signatures.get(main).teamIdentifier;
  const macos = join(app, 'Contents/MacOS') + sep;
  const problems = files.flatMap(file => signatureProblems(relative(app, file), signatures.get(file), { executable: file.startsWith(macos), team, identity }));
  if (problems.length) throw new Error(`Bundle signing is not distribution grade:\n  ${problems.join('\n  ')}`);
  return {
    teamIdentifier: team,
    identity: signatures.get(main).authorities[0] ?? null,
    files: files.map(file => ({ path: relative(app, file), ...signatures.get(file) })),
  };
}

export function signShim(path, { identity, run = runDefault } = {}) {
  if (!identity || identity === '-') return false;
  const result = run('/usr/bin/codesign', ['--force', '--timestamp', '--sign', identity, path]);
  if (result.status !== 0) throw new Error(`Signing ${path} with ${identity} failed: ${output(result).trim()}`);
  return true;
}

export function resolveSigningIdentity({ requested = process.env.LEFTCAR_HOST_SIGNING_IDENTITY, installedApp = null, run = runDefault } = {}) {
  if (requested) return requested;
  const installed = installedApp ? run('/usr/bin/codesign', ['-d', '-r-', installedApp]) : null;
  if (!installed || installed.status !== 0) return '-';
  const team = output(installed).match(/certificate leaf\[subject\.OU\] = "([A-Z0-9]+)"/)?.[1];
  if (!team) return '-';
  const names = run('/usr/bin/security', ['find-identity', '-v', '-p', 'codesigning']).stdout.match(/"[^"]+"/g) ?? [];
  const candidates = names.filter(name => name.endsWith(`(${team})"`));
  return (candidates.find(name => name.startsWith('"Developer ID Application:')) ?? candidates[0])?.slice(1, -1) ?? '-';
}

// A self-hosted Mac signs with the identity and notarytool profile already in the
// owner's login keychain (repository variables). A hosted runner needs the same
// key material as secrets: a Developer ID .p12 plus one notary credential set.
const CI_KEYCHAIN = ['APPLE_SIGNING_IDENTITY', 'APPLE_KEYCHAIN_PROFILE'];
const CI_CERTIFICATE = ['APPLE_CERTIFICATE_BASE64', 'APPLE_CERTIFICATE_PASSWORD', 'APPLE_SIGNING_IDENTITY'];
const CI_NOTARY = [['APPLE_API_KEY_BASE64', 'APPLE_API_KEY_ID', 'APPLE_API_ISSUER'], ['APPLE_ID', 'APPLE_PASSWORD', 'APPLE_TEAM_ID']];
const NOTARY_SETS = 'APPLE_API_KEY_BASE64+APPLE_API_KEY_ID+APPLE_API_ISSUER or APPLE_ID+APPLE_PASSWORD+APPLE_TEAM_ID';

export function ciSigningMode(env) {
  const absent = names => names.filter(name => !env[name]);
  const notary = CI_NOTARY.some(group => group.every(name => env[name]));
  if (absent(CI_KEYCHAIN).length === 0) return { mode: 'notarized', source: 'keychain', missing: [] };
  const certificateMissing = absent(CI_CERTIFICATE);
  const secretsMissing = [...certificateMissing, ...(notary ? [] : [NOTARY_SETS])];
  if (secretsMissing.length === 0) return { mode: 'notarized', source: 'secrets', missing: [] };
  const keychainMissing = absent(CI_KEYCHAIN);
  const touched = [...CI_KEYCHAIN, ...CI_CERTIFICATE, ...CI_NOTARY.flat()].some(name => env[name]);
  if (!touched) return { mode: 'ad-hoc', source: 'none', missing: [] };
  // Name what the closer configuration still needs; a tie spells out both paths.
  const incomplete = (names, path) => ({ mode: 'invalid', source: 'incomplete', missing: names.map(name => `${name} (${path} path)`) });
  if (keychainMissing.length < secretsMissing.length) return incomplete(keychainMissing, 'keychain');
  if (secretsMissing.length < keychainMissing.length) return incomplete(secretsMissing, 'secrets');
  return { mode: 'invalid', source: 'incomplete', missing: [...incomplete(keychainMissing, 'keychain').missing, ...incomplete(secretsMissing, 'secrets').missing] };
}

export function hostSigningConfig(identity) {
  if (!identity || identity === '-') return { bundle: { macOS: { signingIdentity: '-' } } };
  return { bundle: { macOS: { signingIdentity: identity } } };
}

if (import.meta.main) {
  const [command, ...rest] = process.argv.slice(2);
  const options = {};
  const positionals = [];
  for (let index = 0; index < rest.length; index += 1) {
    const token = rest[index];
    if (!token.startsWith('--')) { positionals.push(token); continue; }
    const value = rest[index + 1];
    options[token] = value !== undefined && !value.startsWith('--') ? rest[++index] : true;
  }
  const [target] = positionals;
  const usage = 'Usage: release-signing.mjs <verify <app> [--identity <name>]|sign-shim <dylib> --identity <name>|resolve-identity [--installed-app <app>]|signing-config (--identity <name>|--adhoc)|ci-mode>';
  if (command === 'verify' && target) {
    console.log(JSON.stringify(await verifyBundleSignatures(target, { identity: options['--identity'] ?? null }), null, 2));
  } else if (command === 'sign-shim' && target && options['--identity']) {
    signShim(target, { identity: options['--identity'] });
  } else if (command === 'resolve-identity' && !options['--adhoc']) {
    console.log(resolveSigningIdentity({ requested: options['--identity'] ?? process.env.LEFTCAR_HOST_SIGNING_IDENTITY, installedApp: options['--installed-app'] ?? null }));
  } else if (command === 'signing-config' && (options['--identity'] || options['--adhoc'])) {
    console.log(JSON.stringify(hostSigningConfig(options['--adhoc'] ? '-' : options['--identity'])));
  } else if (command === 'ci-mode') {
    const { mode, source, missing } = ciSigningMode(process.env);
    if (mode === 'invalid') {
      console.error(`::error::Incomplete Apple distribution signing. Missing: ${missing.join(', ')}`);
      process.exitCode = 1;
    }
    console.log(`mode=${mode}\nsource=${source}`);
  } else {
    throw new Error(usage);
  }
}
