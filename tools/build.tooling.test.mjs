import { test, expect, vi } from 'vitest';
import { chmod, mkdtemp, mkdir, writeFile, readFile, rm, readdir, realpath } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { replaceBundle, signingRequirementFromOutputs } from './build.bundle.mjs';

// These tests spawn cargo, tar, ar and shell scripts; hosted two-core runners exceed the 5s default.
vi.setConfig({ testTimeout: 120_000 });

test('codesign requirement is accepted when Bun returns it on stdout', () => {
  expect(signingRequirementFromOutputs(
    'designated => identifier "leftcar.ll3.kr" and anchor apple generic\n',
    'Executable=/Applications/Leftcar Host.app/Contents/MacOS/leftcar-host-desktop\n',
  )).toBe('designated => identifier "leftcar.ll3.kr" and anchor apple generic');
});

test('bundle staging failure preserves the previous installed bundle', async () => {
  const dir = await mkdtemp(join(tmpdir(), 'leftcar-bundle-'));
  try {
    const old = join(dir, 'app'); await mkdir(old); await writeFile(join(old, 'seal'), 'old');
    await expect(replaceBundle(join(dir, 'missing-source'), old, async p => { await readFile(join(p, 'seal')); })).rejects.toThrow();
    expect(await readFile(join(old, 'seal'), 'utf8')).toBe('old');
    expect(await readdir(dir)).toEqual(['app']);
  } finally { await rm(dir, {recursive:true, force:true}); }
});
test('post-replacement verification failure rolls back and successful update retains backup', async () => {
  const dir = await mkdtemp(join(tmpdir(), 'leftcar-bundle-'));
  try {
    const old = join(dir, 'app'); const fresh = join(dir, 'fresh');
    for (const [p, seal] of [[old, 'old'], [fresh, 'new']]) { await mkdir(p); await writeFile(join(p, 'seal'), seal); }
    await expect(replaceBundle(fresh, old, async p => {
      if (p === old && await readFile(join(p, 'seal'), 'utf8') === 'new') throw new Error('post-copy verification failed');
    })).rejects.toThrow('post-copy verification failed');
    expect(await readFile(join(old, 'seal'), 'utf8')).toBe('old');
    const result = await replaceBundle(fresh, old, async p => { await readFile(join(p, 'seal')); });
    expect(await readFile(join(old, 'seal'), 'utf8')).toBe('new');
    expect(await readFile(join(result.backup, 'seal'), 'utf8')).toBe('old');
  } finally { await rm(dir, {recursive:true, force:true}); }
});
import { createManifest, sourceSnapshot, verifyManifest, inspectTargetArtifact, sha256, debControl } from './release-manifest.mjs';
import { root } from './doctor.mjs';
import { execFileSync } from 'node:child_process';
test('manifest binds dirty build inputs, ignores result docs and detects artifact tampering', async () => {
  const dir = await mkdtemp(join(tmpdir(), 'leftcar-manifest-'));
  try {
    execFileSync('git', ['init', dir], {stdio:'ignore'});
    await writeFile(join(dir, 'source.ts'), 'export const x=1');
    execFileSync('git', ['-C', dir, 'add', 'source.ts']);
    execFileSync('git', ['-C', dir, '-c','user.name=Fixture','-c','user.email=fixture@example.invalid','commit','-m','fixture'], {stdio:'ignore'});
    const artifact = join(dir, 'output.bin'); await writeFile(artifact, 'artifact');
    const before = await sourceSnapshot(dir);
    await mkdir(join(dir, 'docs')); await writeFile(join(dir, 'docs', 'results.md'), 'result');
    const manifest = await createManifest({root:dir, before, artifacts:[{role:'fixture',path:artifact}], versions:{fixture:'1'}, signing:{classification:'fixture-unsigned'}});
    expect(manifest.source.dirty).toBe(true);
    expect(await verifyManifest(JSON.parse(JSON.stringify(manifest)))).toBe(true);
    await writeFile(artifact, 'tampered');
    await expect(verifyManifest(manifest)).rejects.toThrow('Artifact hash mismatch');
    await writeFile(join(dir, 'source.ts'), 'changed');
    await expect(createManifest({root:dir, before, artifacts:[], versions:{}, signing:{classification:'fixture'}})).rejects.toThrow('Build source changed');
  } finally { await rm(dir, {recursive:true, force:true}); }
});
import { requirePerfectReactDoctor } from './verify.mjs';
test('React Doctor exit success cannot hide a lower or missing score', () => {
  expect(() => requirePerfectReactDoctor('Score: 99 / 100 Great')).toThrow();
  expect(() => requirePerfectReactDoctor('success')).toThrow();
  expect(() => requirePerfectReactDoctor('Score: 100 / 100 Great')).not.toThrow();
  expect(() => requirePerfectReactDoctor('Score: 100 / 100\nScore: 70 / 100')).toThrow();
});
import { benchmarkProfile } from './benchmark-profile.mjs';
test('benchmark tooling preserves default identity and rejects partial Host profiles', () => {
  expect(benchmarkProfile({})).toBeNull();
  expect(() => benchmarkProfile({LEFTCAR_BENCHMARK_ROOT:'/tmp/test'})).toThrow();
  expect(() => benchmarkProfile({LEFTCAR_BENCHMARK_PROFILE:'baseline068'}, {requireRoot:true})).toThrow();
  expect(() => benchmarkProfile({LEFTCAR_BENCHMARK_PROFILE:'../bad'})).toThrow();
  const profile=benchmarkProfile({LEFTCAR_BENCHMARK_PROFILE:'baseline-068',LEFTCAR_BENCHMARK_ROOT:'/tmp/dedicated'},{requireRoot:true});
  expect(profile.viewerPackage).toBe('leftcar.ll3.kr.benchmark.baseline_068');
  expect(profile.credentialService).toBe('leftcar-host.benchmark.baseline-068');
});
test('source snapshot includes tracked build-named source folders and manifest rejects missing outputs', async () => {
  const dir=await mkdtemp(join(tmpdir(),'leftcar-source-scope-'));
  try {
    execFileSync('git',['init',dir],{stdio:'ignore'});
    await mkdir(join(dir,'tools/build'),{recursive:true});
    await writeFile(join(dir,'tools/build/logic.mjs'),'source');
    execFileSync('git',['-C',dir,'add','tools/build/logic.mjs']);
    execFileSync('git',['-C',dir,'-c','user.name=Fixture','-c','user.email=fixture@example.invalid','commit','-m','fixture'],{stdio:'ignore'});
    const source=await sourceSnapshot(dir);
    expect(source.files.some(file=>file.path==='tools/build/logic.mjs')).toBe(true);
    await expect(verifyManifest({schema:1,source,artifacts:[]})).rejects.toThrow();
  } finally {await rm(dir,{recursive:true,force:true});}
});
import { cargoTargetDirectory, checkAppImageViewer, checkDebViewer, hostBuildPlan, hostBuildArguments } from './build.host-plan.mjs';
test('Host packaging resolves Cargo-config output and explicitly binds its native target subtree', async () => {
  const dir=await mkdtemp(join(tmpdir(),'leftcar-host-output-'));
  try {
    await mkdir(join(dir,'src'));await mkdir(join(dir,'.cargo'));
    await writeFile(join(dir,'Cargo.toml'),'[package]\nname="host-output-fixture"\nversion="0.0.0"\nedition="2021"\n\n[workspace]\n');
    await writeFile(join(dir,'src/lib.rs'),'');
    await writeFile(join(dir,'.cargo/config.toml'),'[build]\ntarget-dir="configured-output"\ntarget="x86_64-unknown-linux-gnu"\n');
    const env={...process.env,CARGO_BUILD_TARGET:'x86_64-unknown-linux-gnu'};delete env.CARGO_TARGET_DIR;
    execFileSync('cargo',['generate-lockfile','--offline'],{cwd:dir,env,stdio:'pipe'});
    const target=cargoTargetDirectory(dir,env);
    expect(target).toBe(join(await realpath(dir),'configured-output'));
    const plan=hostBuildPlan(target,'rustc fixture\nhost: aarch64-apple-darwin\n','Leftcar Benchmark task5');
    expect(plan.targetArguments).toEqual(['--target','aarch64-apple-darwin']);
    expect(plan.bundlePath).toBe(join(target,'aarch64-apple-darwin/release/bundle/macos/Leftcar Benchmark task5.app'));
  } finally {await rm(dir,{recursive:true,force:true});}
});
test('non-macOS compiler receipts remain rejected by the pure Host plan', () => {
  for (const triple of ['x86_64-unknown-linux-gnu', 'x86_64-pc-windows-msvc']) {
    expect(() => hostBuildPlan('/tmp/output', `rustc fixture\nhost: ${triple}\n`, 'Leftcar Host'))
      .toThrow('macOS internal packaging requires a native macOS Rust host compiler');
  }
});
test('Linux Host packaging plan binds the deb/AppImage bundle directory of the native target subtree', () => {
  const plan = hostBuildPlan('/tmp/output', 'rustc fixture\nhost: x86_64-unknown-linux-gnu\n', 'Leftcar Host', 'linux');
  expect(plan).toEqual({
    platform: 'linux', targetDirectory: '/tmp/output', targetTriple: 'x86_64-unknown-linux-gnu', architecture: 'x64',
    targetArguments: ['--target', 'x86_64-unknown-linux-gnu'],
    releaseDirectory: '/tmp/output/x86_64-unknown-linux-gnu/release',
    bundleDirectory: '/tmp/output/x86_64-unknown-linux-gnu/release/bundle',
  });
  expect(hostBuildPlan('/tmp/output', 'rustc fixture\nhost: aarch64-unknown-linux-gnu\n', 'Leftcar Host', 'linux').architecture).toBe('arm64');
  expect(() => hostBuildPlan('/tmp/output', 'rustc fixture\nhost: aarch64-apple-darwin\n', 'Leftcar Host', 'linux'))
    .toThrow('Linux internal packaging requires a native Linux Rust host compiler');
  expect(() => hostBuildPlan('/tmp/output', 'rustc fixture\nhost: x86_64-pc-windows-msvc\n', 'Leftcar Host', 'windows')).toThrow('Host packaging supports macOS and Linux only');
});
test('Linux packages require both helpers and reject a separate viewer', async () => {
  const dir = await mkdtemp(join(tmpdir(),'leftcar-package-members-'));
  try {
    const image = join(dir,'host.AppImage');
    const deb = join(dir,'host.deb');
    const tar = join(dir,'data.tar.gz');
    await mkdir(join(dir,'usr/bin'),{recursive:true});
    await writeFile(join(dir,'usr/bin/leftcar-host-desktop'),'ELF fixture',{mode:0o755});
    for (const binary of ['leftcar-cli','leftcar-hostd','leftcar-viewer']) {
      await writeFile(join(dir,'usr/bin',binary),'ELF fixture',{mode:0o755});
      execFileSync('tar',['-czf',tar,'./usr'],{cwd:dir});
      execFileSync('ar',['rcs',deb,tar]);
      await writeFile(image,`#!/bin/sh\nset -eu\ntest "$1" = --appimage-extract\nmkdir squashfs-root\ncp -R "$(dirname "$0")/usr" squashfs-root/\n`,{mode:0o700});
      if (binary !== 'leftcar-hostd') {
        const reason = binary === 'leftcar-cli' ? 'missing leftcar-hostd' : 'leftcar-viewer';
        expect(()=>checkDebViewer(deb)).toThrow(reason);
        await expect(checkAppImageViewer(image,dir,'leftcar-host-desktop')).rejects.toThrow(reason);
      } else {
        const main = 'leftcar-host-desktop';
        const expected = new Map([['usr/bin/leftcar-hostd', Buffer.from('ELF fixture')]]);
        checkDebViewer(deb,main,expected);
        await checkAppImageViewer(image,dir,main,expected);
        const mainPath = `usr/bin/${main}`;
        const executable = tag => `ELF\0__TAURI_BUNDLE_TYPE_VAR_${tag}\0body`;
        expected.set(mainPath, Buffer.from(executable('UNK')));
        await writeFile(join(dir, mainPath), executable('DEB'));
        execFileSync('tar',['-czf',tar,'./usr'],{cwd:dir});
        execFileSync('ar',['rcs',deb,tar]);
        checkDebViewer(deb, main, expected);
        await expect(checkAppImageViewer(image, dir, main, expected)).rejects.toThrow('differs from build');
        await writeFile(join(dir, mainPath), executable('APP'));
        await checkAppImageViewer(image, dir, main, expected);
        expected.set(mainPath, Buffer.from(executable('UNK') + '!'));
        expect(() => checkDebViewer(deb, main, expected)).toThrow('differs from build');
        expected.delete(mainPath);
        expected.set('usr/bin/leftcar-hostd', Buffer.from('stale'));
        expect(()=>checkDebViewer(deb,main,expected)).toThrow('differs from build');
        await expect(checkAppImageViewer(image,dir,main,expected)).rejects.toThrow('differs from build');
        await chmod(join(dir,'usr/bin',binary),0o644);
        execFileSync('tar',['-czf',tar,'./usr'],{cwd:dir});
        execFileSync('ar',['rcs',deb,tar]);
        expect(()=>checkDebViewer(deb)).toThrow('regular executable');
        await expect(checkAppImageViewer(image,dir,main)).rejects.toThrow('regular executable');
      }
    }
  } finally {await rm(dir,{recursive:true,force:true});}
});
test('Linux artifact inspection reads the packaged main binary and the AppImage runtime without dpkg', async () => {
  const elf = (machine, appImage = false) => { const bytes = Buffer.alloc(64, 0); bytes.set([0x7f, 0x45, 0x4c, 0x46, 2, 1], 0); if (appImage) bytes.set([0x41, 0x49, 0x02], 8); bytes.writeUInt16LE(machine, 18); return bytes; };
  const target = { platform: 'linux', architecture: 'x64', triple: 'x86_64-unknown-linux-gnu', mainBinaryName: 'leftcar-host-desktop' };
  const dir = await mkdtemp(join(tmpdir(), 'leftcar-linux-artifacts-'));
  try {
    const pkg = join(dir, 'pkg');
    await mkdir(join(pkg, 'usr/bin'), { recursive: true });
    await writeFile(join(pkg, 'usr/bin/leftcar-host-desktop'), elf(62));
    execFileSync('tar', ['-czf', join(dir, 'data.tar.gz'), './usr/bin/leftcar-host-desktop'], { cwd: pkg });
    const controlDir = join(dir, 'control');
    await mkdir(controlDir);
    await writeFile(join(controlDir, 'control'), 'Package: leftcar-host\nVersion: 0.1.14\nArchitecture: amd64\nDepends: libgtk-3-0\nDescription: fixture\n long description\n');
    execFileSync('tar', ['-czf', join(dir, 'control.tar.gz'), 'control'], { cwd: controlDir });
    execFileSync('ar', ['rcs', join(dir, 'host.deb'), join(dir, 'data.tar.gz'), join(dir, 'control.tar.gz')]);
    expect(debControl(join(dir, 'host.deb'))).toEqual({ Package: 'leftcar-host', Version: '0.1.14', Architecture: 'amd64', Depends: 'libgtk-3-0', Description: 'fixture' });
    const deb = await inspectTargetArtifact({ role: 'host-deb', path: join(dir, 'host.deb') }, target);
    expect(deb.elf).toEqual({ elfClass: 64, elfMachine: 62, sha256: sha256(elf(62)), bytes: 64 });
    await expect(inspectTargetArtifact({ role: 'host-deb', path: join(dir, 'host.deb') }, { ...target, architecture: 'arm64', triple: 'aarch64-unknown-linux-gnu' }))
      .rejects.toThrow('Artifact ELF does not match Linux target');
    await expect(inspectTargetArtifact({ role: 'host-deb', path: join(dir, 'host.deb') }, { ...target, mainBinaryName: 'other' }))
      .rejects.toThrow('Debian package does not contain usr/bin/other');

    const appimage = join(dir, 'host.AppImage');
    await writeFile(appimage, elf(62, true));
    expect(await inspectTargetArtifact({ role: 'host-appimage', path: appimage }, target)).toEqual({ appImageRuntime: { elfClass: 64, elfMachine: 62 } });
    await writeFile(appimage, elf(183, true));
    await expect(inspectTargetArtifact({ role: 'host-appimage', path: appimage }, target)).rejects.toThrow('Artifact is not an AppImage of the Linux target');
    await writeFile(appimage, elf(62));
    await expect(inspectTargetArtifact({ role: 'host-appimage', path: appimage }, target)).rejects.toThrow('Artifact is not an AppImage of the Linux target');
    await writeFile(appimage, elf(62, true).subarray(0, 20));
    await expect(inspectTargetArtifact({ role: 'host-appimage', path: appimage }, target)).rejects.toThrow();
    expect(await inspectTargetArtifact({ role: 'host-linux-internal-manifest', path: join(dir, 'host.deb') }, target)).toBeNull();
  } finally { await rm(dir, { recursive: true, force: true }); }
});

test('Host plan arguments keep --bundles for macOS and select deb/AppImage for Linux', () => {
  const plan = { targetArguments: ['--target', 'x86_64-apple-darwin'] };
  expect(hostBuildArguments('darwin', plan)).toEqual(['--config', 'src-tauri/tauri.macos.conf.json', '--bundles', 'app', '--target', 'x86_64-apple-darwin', '--', '--locked']);
  expect(hostBuildArguments('linux', { targetArguments: ['--target', 'aarch64-unknown-linux-gnu'] })).toEqual(['--config', 'src-tauri/tauri.linux.conf.json', '--bundles', 'deb,appimage', '--target', 'aarch64-unknown-linux-gnu', '--', '--locked']);
});

test.skipIf(process.platform !== 'linux')('Host plan CLI prints the native Linux deb/AppImage plan', () => {
  const parts = execFileSync('bun', ['tools/build.host-plan.mjs', 'apps/host-desktop/src-tauri', 'Leftcar Host', 'linux'], { cwd: root, encoding: 'utf8' }).split('\0');
  expect(parts[0]).toBe(cargoTargetDirectory('apps/host-desktop/src-tauri'));
  expect(parts[1]).toBe(join(parts[0], 'x86_64-unknown-linux-gnu', 'release/bundle'));
  expect(parts.slice(2)).toEqual(['--config', 'src-tauri/tauri.linux.conf.json', '--bundles', 'deb,appimage', '--target', 'x86_64-unknown-linux-gnu', '--', '--locked']);
});

test('every GitHub Action is pinned to one full-length commit SHA per workflow set', async () => {
  const pins = new Map();
  for (const workflow of ['ci.yml', 'deploy-pages.yml', 'release.yml']) {
    const text = await readFile(join(root, '.github/workflows', workflow), 'utf8');
    for (const [, action, sha] of text.matchAll(/uses:\s*(\S+)@([0-9a-f]+)/g)) {
      expect(sha).toMatch(/^[0-9a-f]{40}$/);
      expect(pins.get(action) ?? sha).toBe(sha);
      pins.set(action, sha);
    }
  }
  expect([...pins.keys()]).toEqual(expect.arrayContaining(['actions/checkout', 'actions/setup-node', 'actions/upload-artifact', 'dtolnay/rust-toolchain', 'oven-sh/setup-bun', 'Swatinem/rust-cache']));
});

test('benchmark display restriction requires an explicit profile and preserves exact identity', () => {
  expect(() => benchmarkProfile({LEFTCAR_BENCHMARK_SOURCE_ID:'macos:display:synthetic'})).toThrow();
  expect(() => benchmarkProfile({LEFTCAR_BENCHMARK_PROFILE:'candidate',LEFTCAR_BENCHMARK_SOURCE_ID:''})).toThrow();
  expect(benchmarkProfile({LEFTCAR_BENCHMARK_PROFILE:'candidate',LEFTCAR_BENCHMARK_SOURCE_ID:'macos:display:synthetic'}).sourceId).toBe('macos:display:synthetic');
});
