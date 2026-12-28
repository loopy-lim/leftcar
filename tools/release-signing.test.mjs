import { test, expect } from 'vitest';
import { mkdtemp, mkdir, rm, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { ciSigningMode, hostSigningConfig, machOFiles, parseCodesignVerbose, resolveSigningIdentity, signShim, verifyBundleSignatures } from './release-signing.mjs';

const TEAM = '2N2W3H99B2';
const IDENTITY = `Developer ID Application: Fixture (${TEAM})`;
const seal = (path, { team = TEAM, flags = '0x0(none)', timestamp = true, authority = IDENTITY } = {}) => [
  `Executable=${path}`,
  `CodeDirectory v=20600 size=10 flags=${flags} hashes=1+0 location=embedded`,
  ...(authority ? [`Authority=${authority}`, 'Authority=Developer ID Certification Authority'] : []),
  ...(timestamp ? ['Timestamp=Dec 5, 2026 at 14:05:21'] : []),
  `TeamIdentifier=${team ?? 'not set'}`,
].join('\n');

const fakeRun = (signatures, { plist = 'main', sealFails = false } = {}) => (command, args) => {
  if (args[0] === '--verify') return { status: sealFails ? 1 : 0, stdout: '', stderr: sealFails ? 'code has no resources but signature indicates they must be present' : '' };
  if (args[0] === '-extract') return { status: 0, stdout: `${plist}\n`, stderr: '' };
  if (args[0] === '-dvv') return { status: 0, stdout: '', stderr: signatures[args[1]] };
  throw new Error(`Unexpected command ${command} ${args.join(' ')}`);
};

async function fixtureBundle() {
  const app = join(await mkdtemp(join(tmpdir(), 'leftcar-signing-')), 'Fixture.app');
  for (const directory of ['Contents/MacOS', 'Contents/Resources', 'Contents/_CodeSignature']) await mkdir(join(app, directory), { recursive: true });
  const machO = async path => writeFile(path, Buffer.concat([Buffer.from([0xcf, 0xfa, 0xed, 0xfe]), Buffer.alloc(8)]));
  await machO(join(app, 'Contents/MacOS/main'));
  await machO(join(app, 'Contents/MacOS/helper'));
  await machO(join(app, 'Contents/Resources/libshim.dylib'));
  await writeFile(join(app, 'Contents/Resources/icon.icns'), 'not code');
  await writeFile(join(app, 'Contents/Info.plist'), 'plist');
  await writeFile(join(app, 'Contents/_CodeSignature/CodeResources'), 'seal');
  const path = name => join(app, 'Contents', name);
  const good = {
    [path('MacOS/main')]: seal('main', { flags: '0x10000(runtime)' }),
    [path('MacOS/helper')]: seal('helper', { flags: '0x10000(runtime)' }),
    [path('Resources/libshim.dylib')]: seal('libshim.dylib'),
  };
  return { app, path, good, cleanup: () => rm(app, { recursive: true, force: true }) };
}

test('parseCodesignVerbose reads team, authorities, flags and timestamp', () => {
  const signed = parseCodesignVerbose(seal('x'));
  expect(signed).toMatchObject({ teamIdentifier: TEAM, flags: ['none'], timestamp: true, authorities: [IDENTITY, 'Developer ID Certification Authority'] });
  const adhoc = parseCodesignVerbose(seal('y', { team: null, flags: '0x20002(adhoc,linker-signed)', timestamp: false, authority: null }));
  expect(adhoc).toMatchObject({ teamIdentifier: null, flags: ['adhoc', 'linker-signed'], timestamp: false, authorities: [] });
});

test('machOFiles lists only Mach-O files in a bundle in stable order', async () => {
  const { app, cleanup } = await fixtureBundle();
  try {
    expect((await machOFiles(app)).map(file => file.slice(app.length + 1))).toEqual([
      'Contents/MacOS/helper', 'Contents/MacOS/main', 'Contents/Resources/libshim.dylib',
    ]);
  } finally { await cleanup(); }
});

test('distribution-grade bundle passes and records every signed component', async () => {
  const { app, path, good, cleanup } = await fixtureBundle();
  try {
    const result = await verifyBundleSignatures(app, { identity: IDENTITY, run: fakeRun(good) });
    expect(result.teamIdentifier).toBe(TEAM);
    expect(result.files.map(file => file.path)).toEqual(['Contents/MacOS/helper', 'Contents/MacOS/main', 'Contents/Resources/libshim.dylib']);
    expect(result.files.every(file => file.authorities[0] === IDENTITY && file.timestamp)).toBe(true);
  } finally { await cleanup(); }
});

test('ad-hoc nested shim, mixed teams, missing timestamp, soft runtime and wrong identity are rejected', async () => {
  const { app, path, good, cleanup } = await fixtureBundle();
  const cases = [
    [{ [path('Resources/libshim.dylib')]: seal('libshim.dylib', { team: null, flags: '0x20002(adhoc,linker-signed)', timestamp: false, authority: null }) }, 'Contents/Resources/libshim.dylib: ad-hoc or linker signature'],
    [{ [path('MacOS/helper')]: seal('helper', { team: 'OTHERTEAM01', flags: '0x10000(runtime)' }) }, 'Contents/MacOS/helper: TeamIdentifier OTHERTEAM01, expected 2N2W3H99B2'],
    [{ [path('Resources/libshim.dylib')]: seal('libshim.dylib', { timestamp: false }) }, 'no secure timestamp'],
    [{ [path('MacOS/main')]: seal('main', { flags: '0x0(none)' }) }, 'Contents/MacOS/main: hardened runtime is off'],
    [{ [path('MacOS/helper')]: seal('helper', { flags: '0x10000(runtime)', authority: 'Apple Development: Someone (2N2W3H99B2)' }) }, 'Contents/MacOS/helper: signed by Apple Development'],
  ];
  try {
    for (const [override, message] of cases) {
      await expect(verifyBundleSignatures(app, { identity: IDENTITY, run: fakeRun({ ...good, ...override }) })).rejects.toThrow(message);
    }
    await expect(verifyBundleSignatures(app, { run: fakeRun(good, { sealFails: true }) })).rejects.toThrow('Strict seal verification failed');
    await expect(verifyBundleSignatures(app, { run: fakeRun(good, { plist: 'elsewhere' }) })).rejects.toThrow('Main executable is not a sealed Mach-O');
  } finally { await cleanup(); }
});

test('signShim is a no-op for ad-hoc builds and signs with a secure timestamp otherwise', () => {
  expect(signShim('/tmp/shim.dylib', { identity: '-' })).toBe(false);
  expect(signShim('/tmp/shim.dylib', { identity: '' })).toBe(false);
  const calls = [];
  const run = (command, args) => { calls.push([command, args]); return { status: 0, stdout: '', stderr: '' }; };
  expect(signShim('/tmp/shim.dylib', { identity: IDENTITY, run })).toBe(true);
  expect(calls).toEqual([['/usr/bin/codesign', ['--force', '--timestamp', '--sign', IDENTITY, '/tmp/shim.dylib']]]);
  expect(() => signShim('/tmp/shim.dylib', { identity: IDENTITY, run: () => ({ status: 1, stderr: 'no identity found' }) })).toThrow('no identity found');
});

test('resolveSigningIdentity follows the installed app team and prefers Developer ID', () => {
  const identities = [
    '  1) AAAA "Apple Development: Fixture (2N2W3H99B2)"',
    '  2) BBBB "Developer ID Application: Fixture (2N2W3H99B2)"',
    '  3) CCCC "Developer ID Application: Someone (OTHERTEAM1)"',
    '     3 valid identities found',
  ].join('\n');
  const requirement = text => (command, args) => args.includes('-r-')
    ? { status: 0, stdout: '', stderr: `designated => ${text}` }
    : { status: 0, stdout: identities, stderr: '' };
  const teamRequirement = 'identifier "leftcar.ll3.kr" and anchor apple generic and certificate leaf[subject.OU] = "2N2W3H99B2"';
  const installedApp = '/Applications/Fixture.app';
  expect(resolveSigningIdentity({ requested: IDENTITY, installedApp, run: requirement(teamRequirement) })).toBe(IDENTITY);
  expect(resolveSigningIdentity({ requested: null, installedApp, run: requirement(teamRequirement) })).toBe('Developer ID Application: Fixture (2N2W3H99B2)');
  expect(resolveSigningIdentity({ requested: null, installedApp, run: requirement('cdhash H"218091278a065c906bbb9c4b85346237c1fbf52a"') })).toBe('-');
  expect(resolveSigningIdentity({ requested: null, installedApp: null, run: requirement(teamRequirement) })).toBe('-');
  expect(resolveSigningIdentity({ requested: '-', installedApp, run: requirement(teamRequirement) })).toBe('-');
});

test('ciSigningMode accepts the owner keychain, or the certificate plus one notary credential set, and reports partial input', () => {
  expect(ciSigningMode({})).toEqual({ mode: 'ad-hoc', source: 'none', missing: [] });
  expect(ciSigningMode({ APPLE_SIGNING_IDENTITY: IDENTITY, APPLE_KEYCHAIN_PROFILE: 'll3-notary' })).toEqual({ mode: 'notarized', source: 'keychain', missing: [] });
  const certificate = { APPLE_CERTIFICATE_BASE64: 'x', APPLE_CERTIFICATE_PASSWORD: 'y', APPLE_SIGNING_IDENTITY: IDENTITY };
  expect(ciSigningMode({ ...certificate, APPLE_API_KEY_BASE64: 'k', APPLE_API_KEY_ID: 'i', APPLE_API_ISSUER: 's' })).toEqual({ mode: 'notarized', source: 'secrets', missing: [] });
  expect(ciSigningMode({ ...certificate, APPLE_ID: 'a', APPLE_PASSWORD: 'p', APPLE_TEAM_ID: TEAM })).toEqual({ mode: 'notarized', source: 'secrets', missing: [] });
  // The identity serves both paths, so a certificate without notarization is one step from either.
  expect(ciSigningMode({ ...certificate })).toEqual({ mode: 'invalid', source: 'incomplete', missing: ['APPLE_KEYCHAIN_PROFILE (keychain path)', 'APPLE_API_KEY_BASE64+APPLE_API_KEY_ID+APPLE_API_ISSUER or APPLE_ID+APPLE_PASSWORD+APPLE_TEAM_ID (secrets path)'] });
  // A lone certificate blob is two variables from the keychain path and four secrets from the hosted one.
  expect(ciSigningMode({ APPLE_CERTIFICATE_BASE64: 'x' })).toEqual({ mode: 'invalid', source: 'incomplete', missing: ['APPLE_SIGNING_IDENTITY (keychain path)', 'APPLE_KEYCHAIN_PROFILE (keychain path)'] });
  // A profile without an identity is one step from the keychain path, not four from the secrets path.
  expect(ciSigningMode({ APPLE_KEYCHAIN_PROFILE: 'll3-notary' })).toEqual({ mode: 'invalid', source: 'incomplete', missing: ['APPLE_SIGNING_IDENTITY (keychain path)'] });
});

test('hostSigningConfig overrides only the Tauri signing identity', () => {
  expect(hostSigningConfig('-')).toEqual({ bundle: { macOS: { signingIdentity: '-' } } });
  expect(hostSigningConfig('')).toEqual({ bundle: { macOS: { signingIdentity: '-' } } });
  expect(hostSigningConfig(IDENTITY)).toEqual({ bundle: { macOS: { signingIdentity: IDENTITY } } });
});
