import { execFileSync } from 'node:child_process';
import { join, isAbsolute } from 'node:path';
import { lstat, mkdtemp, readdir, readFile, rm } from 'node:fs/promises';
const HOST_TRIPLES = {
  darwin: { label: 'macOS', triples: ['aarch64-apple-darwin', 'x86_64-apple-darwin'], bundle: 'macos' },
  linux: { label: 'Linux', triples: ['x86_64-unknown-linux-gnu', 'aarch64-unknown-linux-gnu'], bundle: 'linux' },
};
export function cargoTargetDirectory(crateDirectory, env=process.env) {
  const metadata=JSON.parse(execFileSync('cargo',['metadata','--format-version','1','--no-deps','--locked'],{cwd:crateDirectory,env,encoding:'utf8'}));
  return metadata.target_directory;
}
function checkDesktopBinaries(listing, mainBinaryName) {
  const members = listing.split('\n').map(path => path.replace(/^\.\//, ''));
  const binaries = [mainBinaryName, 'leftcar-cli', 'leftcar-hostd'];
  for (const helper of binaries) {
    if (!members.includes(`usr/bin/${helper}`)) throw new Error(`Linux Host bundle is missing ${helper}`);
  }
  if (members.some(path => path.split('/').at(-1) === 'leftcar-viewer')) {
    throw new Error('Linux Host bundle contains the retired leftcar-viewer binary');
  }
  return binaries.map(name => `usr/bin/${name}`);
}
function matchesBuild(actual, built, bundle) {
  if (!bundle) return actual.equals(built);
  const marker = '__TAURI_BUNDLE_TYPE_VAR_UNK';
  const start = built.indexOf(marker);
  if (start < 0) return actual.equals(built);
  const offset = start + marker.length - 3;
  return actual.length === built.length && actual.subarray(0, offset).equals(built.subarray(0, offset))
    && actual.toString('utf8', offset, offset + 3) === bundle
    && actual.subarray(offset + 3).equals(built.subarray(offset + 3));
}
export function checkDebViewer(deb, mainBinaryName = 'leftcar-host-desktop', expected = new Map()) {
  const members = execFileSync('ar', ['t', deb], {encoding:'utf8'}).split('\n');
  const dataTar = members.find(name => /^data\.tar(\.(gz|xz|zst|bz2))?$/.test(name));
  if (!dataTar) throw new Error('Missing Debian data archive');
  const flag = {gz:'-z', xz:'-J', zst:'--zstd', bz2:'-j'}[dataTar.split('.').at(-1)];
  const input = execFileSync('ar', ['p', deb, dataTar], {maxBuffer:1024**3});
  const tar = (...args) => execFileSync('tar', [...(flag ? [flag] : []), ...args], {input, maxBuffer:1024**3});
  const listing = tar('-tf', '-').toString();
  const paths = checkDesktopBinaries(listing, mainBinaryName);
  const entries = listing.split('\n');
  const modes = tar('-tvf', '-').toString().split('\n');
  for (const path of paths) {
    const indexes = entries.flatMap((entry, i) => entry.replace(/^\.\//, '') === path ? [i] : []);
    const index = indexes[0];
    if (indexes.length !== 1 || !/^-..x..x..x/.test(modes[index])) throw new Error(`Debian package requires a regular executable: ${path}`);
    if (expected.has(path) && !matchesBuild(tar('-xOf', '-', entries[index]), expected.get(path), path === `usr/bin/${mainBinaryName}` && 'DEB')) throw new Error(`Debian package differs from build: ${path}`);
  }
}
export async function checkAppImageViewer(appimage, staging, mainBinaryName, expected = new Map()) {
  const dir = await mkdtemp(join(staging,'appimage-inspection-'));
  try {
    execFileSync(appimage, ['--appimage-extract'], {cwd:dir, stdio:['ignore','ignore','inherit']});
    const root = join(dir,'squashfs-root');
    const paths = checkDesktopBinaries((await readdir(root,{recursive:true})).join('\n'), mainBinaryName);
    for (const path of paths) {
      const metadata = await lstat(join(root, path));
      if (!metadata.isFile() || (metadata.mode & 0o111) !== 0o111) throw new Error(`AppImage requires a regular executable: ${path}`);
    }
    for (const [path, bytes] of expected) {
      if (!matchesBuild(await readFile(join(root,path)), bytes, path === `usr/bin/${mainBinaryName}` && 'APP')) throw new Error(`AppImage differs from build: ${path}`);
    }
  } finally { await rm(dir,{recursive:true,force:true}); }
}
export function hostBuildPlan(targetDirectory, compilerVersion, productName, platform='darwin') {
  if(typeof targetDirectory!=='string' || !isAbsolute(targetDirectory))throw new Error('Cargo metadata must provide an absolute target_directory');
  const host=HOST_TRIPLES[platform];
  if(!host)throw new Error('Host packaging supports macOS and Linux only');
  const targetTriple=compilerVersion.match(/^host: (.+)$/m)?.[1];
  if(!host.triples.includes(targetTriple))throw new Error(`${host.label} internal packaging requires a native ${host.label} Rust host compiler`);
  const architecture=targetTriple.startsWith('aarch64')?'arm64':'x64';
  const targetArguments=['--target',targetTriple];
  const release=join(targetDirectory,targetTriple,'release');
  if(platform==='linux')return {platform,targetDirectory,targetTriple,architecture,targetArguments,releaseDirectory:release,bundleDirectory:join(release,'bundle')};
  return {platform,targetDirectory,targetTriple,architecture,targetArguments,releaseDirectory:release,bundleDirectory:join(release,'bundle/macos'),bundlePath:join(release,'bundle/macos',`${productName}.app`)};
}
export function hostBuildArguments(platform, plan) {
  const [config, bundles] = platform === 'darwin' ? ['src-tauri/tauri.macos.conf.json', 'app'] : [`src-tauri/tauri.${platform}.conf.json`, 'deb,appimage'];
  return ['--config', config, '--bundles', bundles, ...plan.targetArguments, '--', '--locked'];
}
// NUL-delimited shell plan: paths with spaces remain single arguments. Resolving
// this plan reads metadata only; it never compiles, signs, installs or launches.
if(import.meta.main) {
  const [crate,product,platform='darwin']=process.argv.slice(2);
  if(!crate || !product)throw new Error('Usage: bun tools/build.host-plan.mjs <Host crate> <product name> [darwin|linux]');
  const plan=hostBuildPlan(cargoTargetDirectory(crate),execFileSync('rustc',['-vV'],{encoding:'utf8'}),product,platform);
  process.stdout.write([plan.targetDirectory,plan.bundlePath??plan.bundleDirectory,...hostBuildArguments(platform,plan)].join('\0'));
}
