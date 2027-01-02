import {sha256, validateSourceBinding} from './release-source.mjs';
export {sha256, validateSourceBinding} from './release-source.mjs';
import { readFile, lstat, readdir, readlink, writeFile, open } from 'node:fs/promises';
import { execFileSync, spawnSync } from 'node:child_process';
import { join, resolve, isAbsolute } from 'node:path';
import {bindArtifactReleaseInputs,validateReleaseInputs} from './release-inputs.mjs';
export async function hashPath(path) {
  const stat = await lstat(path);
  if (stat.isSymbolicLink()) return { kind: 'symlink', sha256: sha256(await readlink(path)) };
  if (stat.isFile()) return { kind: 'file', sha256: sha256(await readFile(path)), bytes: stat.size };
  if (!stat.isDirectory()) throw new Error(`Unsupported artifact: ${path}`);
  const files = [];
  for (const name of (await readdir(path)).sort()) files.push({ path: name, mode: (await lstat(join(path,name))).mode & 0o777, ...await hashPath(join(path, name)) });
  return { kind: 'directory', sha256: sha256(JSON.stringify(files)), files };
}
// Enumerate every git-tracked/nonignored input, not an extension allowlist.
// Only non-build documentation/receipts and known generated outputs are excluded.
// The exact file list and exclusions are part of the receipt; .env/local.properties
// are ignored local configuration, represented by toolchain/profile diagnostics.
export const sourceExclusions = [
  /^(docs\/|\.superpowers\/)/,
  /(^|\/)(README[^/]*|AGENTS\.md)$/,
  /(^|\/)node_modules\//,
  /^target\//,
  /^apps\/host-desktop\/(?:dist|src-tauri\/target)\//,
  // tauri regenerates gen/schemas (acl/capability/platform schemas) on every
  // platform build; the macOS schema is rewritten by `tauri build --config
  // tauri.macos.conf.json`, so it is a derived output, not a build input.
  /^apps\/host-desktop\/src-tauri\/gen\//,
  /^apps\/viewer-expo\/(?:dist|\.expo|android\/(?:build|\.gradle|app\/build))\//,
  /^apps\/viewer-expo\/android\/app\/libs\//,
  /^native\/macos-capture-shim\/libleftcar_capture\.dylib$/,
];
export async function sourceSnapshot(root) {
  const git = args => execFileSync('git', ['-C', root, ...args], { encoding:'utf8' });
  const names = [...new Set(git(['ls-files', '-z', '--cached', '--others', '--exclude-standard']).split('\0').filter(Boolean))].sort();
  const files = [];
  for (const name of names.filter(n => !sourceExclusions.some(re => re.test(n)))) {
    const path = join(root, name);
    try { files.push({ path: name, mode: (await lstat(path)).mode & 0o777, ...await hashPath(path) }); }
    catch (e) { if (e.code === 'ENOENT') files.push({path: name, deleted: true}); else throw e; }
  }
  return { schema:1, commit:git(['rev-parse','HEAD']).trim(), dirty:git(['status','--porcelain']).length > 0,
    scope:'all tracked and nonignored build inputs except listed documentation and generated outputs',
    exclusions:sourceExclusions.map(String), files, sha256:sha256(JSON.stringify(files)) };
}
// Target claims are independent of the machine executing the build.
function elfHeader(bytes) {
  if (bytes.length < 20 || bytes.subarray(0,4).toString('hex') !== '7f454c46' || bytes[4] !== 2 || bytes[5] !== 1) throw new Error('Artifact is not a little-endian 64-bit ELF');
  return { elfClass: 64, elfMachine: bytes.readUInt16LE(18) };
}
// Package members are read without dpkg: `ar` prints the member and tar streams
// one entry to stdout, with the decompression flag its extension implies.
function debMember(deb, pattern) {
  const name = execFileSync('ar', ['t', deb], { encoding:'utf8' }).split('\n').find(entry => pattern.test(entry));
  if (!name) throw new Error(`Debian package member ${pattern} missing`);
  return { name, bytes: execFileSync('ar', ['p', deb, name], { maxBuffer: 1024 * 1024 * 1024 }) };
}
function tarFlags(member) {
  const compression = { gz: '-z', zst: '--zstd', xz: '-J', bz2: '-j' };
  return member.endsWith('.tar') ? [] : [compression[member.slice(member.lastIndexOf('.') + 1)]];
}
function tarEntry(archive, flags, wanted) {
  const listing = spawnSync('tar', [...flags, '-tf', '-'], { input: archive, encoding:'utf8', maxBuffer: 16 * 1024 * 1024 });
  if (listing.status !== 0) throw new Error('Cannot list Debian package data archive');
  const entry = listing.stdout.split('\n').find(name => name.replace(/^\.\//, '') === wanted);
  if (!entry) throw new Error(`Debian package does not contain ${wanted}`);
  const extracted = spawnSync('tar', [...flags, '-xOf', '-', entry], { input: archive, maxBuffer: 1024 * 1024 * 1024 });
  if (extracted.status !== 0) throw new Error(`Cannot read Debian package entry ${wanted}`);
  return extracted.stdout;
}
export function debInstalledFile(deb, path) {
  const data = debMember(deb, /^data\.tar(?:\.(?:gz|zst|xz|bz2))?$/);
  return tarEntry(data.bytes, tarFlags(data.name), path);
}
export function debMainBinary(deb, binaryName) {
  return debInstalledFile(deb, `usr/bin/${binaryName}`);
}
export function debControl(deb) {
  const control = debMember(deb, /^control\.tar(?:\.(?:gz|zst|xz|bz2))?$/);
  const fields = {};
  for (const line of tarEntry(control.bytes, tarFlags(control.name), 'control').toString('utf8').split('\n')) {
    const match = line.match(/^([A-Za-z-]+):\s*(.*)$/);
    if (match && !(match[1] in fields)) fields[match[1]] = match[2];
  }
  return fields;
}
export async function inspectTargetArtifact(artifact, target) {
  if (!target?.platform || !target?.architecture || !target?.triple) throw new Error('Explicit target platform/architecture/triple required');
  if (target.platform === 'linux') {
    const machine = target.architecture === 'x64' ? 62 : 183;
    if (!['x64','arm64'].includes(target.architecture) || target.triple !== (target.architecture === 'x64' ? 'x86_64-unknown-linux-gnu' : 'aarch64-unknown-linux-gnu')) throw new Error('Inconsistent Linux target');
    if (artifact.role === 'host-deb') {
      const bytes = debMainBinary(artifact.path, target.mainBinaryName);
      const header = elfHeader(bytes);
      if (header.elfMachine !== machine) throw new Error('Artifact ELF does not match Linux target');
      return { elf: { ...header, sha256: sha256(bytes), bytes: bytes.length } };
    }
    if (artifact.role === 'host-appimage') {
      const handle = await open(artifact.path, 'r');
      try {
        const runtime = Buffer.alloc(64);
        const { bytesRead } = await handle.read(runtime, 0, 64, 0);
        if (bytesRead < 64) throw new Error('AppImage runtime header is truncated');
        const header = elfHeader(runtime);
        if (header.elfMachine !== machine || runtime.subarray(8, 11).toString('latin1') !== 'AI\x02') throw new Error('Artifact is not an AppImage of the Linux target');
        return { appImageRuntime: header };
      } finally { await handle.close(); }
    }
    return null;
  }
  if (target.platform === 'android') {
    if (target.architecture !== 'arm64' || target.abi !== 'arm64-v8a' || target.triple !== 'aarch64-linux-android') throw new Error('Unsupported or inconsistent Android target');
    if (artifact.role !== 'viewer-apk' && !artifact.role.startsWith('native-')) return null;
    const entry = `lib/${target.abi}/libleftcar_viewer.so`;
    const bytes = artifact.role === 'viewer-apk' ? execFileSync('unzip', ['-p', artifact.path, entry], {maxBuffer:128*1024*1024}) : await readFile(artifact.path);
    if (bytes.length < 20 || bytes.subarray(0,4).toString('hex') !== '7f454c46' || bytes[4] !== 2 || bytes[5] !== 1 || bytes.readUInt16LE(18) !== 183) throw new Error('Artifact ELF does not match Android target');
    const inspection = {native:{entry:artifact.role === 'viewer-apk' ? entry : null, elfClass:64, elfMachine:183, sha256:sha256(bytes), bytes:bytes.length}};
    if (artifact.role === 'viewer-apk') {
      const entries = execFileSync('unzip',['-Z1',artifact.path],{encoding:'utf8'}).split('\n');
      const jsEntry = 'assets/index.android.bundle';
      if (entries.includes(jsEntry)) {
        const js = execFileSync('unzip',['-p',artifact.path,jsEntry],{maxBuffer:128*1024*1024});
        inspection.javascript = {status:'observed',entry:jsEntry,sha256:sha256(js),bytes:js.length,format:js.subarray(0,8).toString('hex') === 'c61fbc03c103191f' ? 'hermes-bytecode' : 'javascript-or-unknown'};
      } else inspection.javascript = {status:'missing',reason:'No embedded index.android.bundle; requires external development server'};
    }
    return inspection;
  }
  if (target.platform !== 'darwin' || !['arm64','x64'].includes(target.architecture) || target.triple !== (target.architecture === 'arm64' ? 'aarch64-apple-darwin' : 'x86_64-apple-darwin')) throw new Error('Inconsistent macOS target');
  let executable = artifact.path;
  if (artifact.role === 'host-bundle') {
    const name = execFileSync('/usr/bin/plutil',['-extract','CFBundleExecutable','raw','-o','-',join(artifact.path,'Contents/Info.plist')],{encoding:'utf8'}).trim();
    executable = join(artifact.path,'Contents/MacOS',name);
  }
  const archs = execFileSync('/usr/bin/lipo',['-archs',executable],{encoding:'utf8'}).trim().split(/\s+/);
  if (!archs.includes(target.architecture === 'x64' ? 'x86_64' : 'arm64')) throw new Error('Mach-O does not match target');
  return {machO:{architectures:archs}};
}
export async function createManifest({ root, before, artifacts, versions, signing, profile = null, adaptation = null, target = null, releaseInputs = null, artifactMetadata = null }) {
  const after = await sourceSnapshot(root);
  if (before.sha256 !== after.sha256 || before.commit !== after.commit) throw new Error('Build source changed during the build; refusing manifest');
  if (!artifacts.length || !signing?.classification) throw new Error('Artifacts and signing classification required');
  if(releaseInputs)releaseInputs=bindArtifactReleaseInputs(releaseInputs,{source:before,target,artifactMetadata,signing,profile,artifacts,versions});
  const outputs = [];
  for (const artifact of artifacts) outputs.push({ role:artifact.role, path:resolve(artifact.path), ...await hashPath(artifact.path), ...(target ? {inspection:await inspectTargetArtifact(artifact,target)} : {}) });
  if(releaseInputs)await verifyBundledShim(outputs,releaseInputs);
  return { schema:target ? 2 : 1, ...(target ? {builder:{platform:process.platform,architecture:process.arch},target} : {}), createdAt:new Date().toISOString(), platform:process.platform, architecture:process.arch,
    source:before, versions, signing, profile, adaptation, artifacts:outputs,
    ...(releaseInputs ? {releaseInputsSchema:1,releaseInputs,artifactMetadata} : {}),
    evidence:'local build and packaging only; no installation, capture, device, notarization or publication claim' };
}
export async function verifyManifest(manifest) {
  if(!Array.isArray(manifest.artifacts) || !manifest.artifacts.length)throw new Error('Manifest must contain actual artifacts');
  for(const artifact of manifest.artifacts) {
    if(!artifact.role || !isAbsolute(artifact.path??'') || !/^[a-f0-9]{64}$/.test(artifact.sha256??''))throw new Error('Invalid artifact record');
  }
  if (![1,2].includes(manifest.schema))throw new Error('Invalid manifest schema');
  validateSourceBinding(manifest);
  if(manifest.releaseInputsSchema!==undefined && (manifest.releaseInputsSchema!==1||!manifest.releaseInputs))throw new Error('Required release inputs missing or invalid');
  if(manifest.releaseInputs!==undefined) {
    validateReleaseInputs(manifest.releaseInputs,manifest.source);
    const bound=bindArtifactReleaseInputs(manifest.releaseInputs,{...manifest,source:manifest.source});
    if(JSON.stringify(bound)!==JSON.stringify(manifest.releaseInputs))throw new Error('Manifest release signing/readiness mismatch');
    if(manifest.build?.scope && manifest.build.scope!==manifest.releaseInputs.scope)throw new Error('Manifest build scope mismatch');
    await verifyBundledShim(manifest.artifacts,manifest.releaseInputs);
  }
  for (const artifact of manifest.artifacts) {
    if ((await hashPath(artifact.path)).sha256 !== artifact.sha256) throw new Error(`Artifact hash mismatch: ${artifact.role}`);
    if (manifest.schema === 2 && JSON.stringify(await inspectTargetArtifact(artifact,manifest.target)) !== JSON.stringify(artifact.inspection)) throw new Error('Artifact target inspection mismatch');
  }
  return true;
}
async function verifyBundledShim(artifacts,inputs) {
  if(inputs.scope!=='host-macos-internal')return;
  const shim=artifacts.find(a=>a.role==='native-shim');
  const bundle=artifacts.find(a=>a.role==='host-bundle');
  const bundledPath=join(bundle.path,'Contents/Resources/libleftcar_capture.dylib');
  if((await hashPath(bundledPath)).sha256!==(await hashPath(shim.path)).sha256)throw new Error('Bundled shim differs from archived native-shim');
  const exports=execFileSync('/usr/bin/nm',['-gU',bundledPath],{encoding:'utf8'});
  const names=new Set(exports.split('\n').map(line=>line.trim().split(/\s+/).at(-1)?.replace(/^_/,'')));
  if(inputs.components.shim.requiredSymbols.some(symbol=>!names.has(symbol)))throw new Error('Bundled shim required symbol missing');
}
if (import.meta.main) {
  const [mode, path] = process.argv.slice(2);
  if (mode !== 'verify' || !path) throw new Error('Usage: bun run release:manifest -- verify <build-manifest.json>. Creation is bound to bun run build.');
  await verifyManifest(JSON.parse(await readFile(path, 'utf8')));
  console.log('Manifest source hash and all current artifact hashes verified');
}
