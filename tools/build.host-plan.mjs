import { execFileSync } from 'node:child_process';
import { join, isAbsolute } from 'node:path';
import { mkdtemp, readdir, readFile, rm, stat } from 'node:fs/promises';
const HOST_TRIPLES = {
  darwin: { label: 'macOS', triples: ['aarch64-apple-darwin', 'x86_64-apple-darwin'], bundle: 'macos' },
  linux: { label: 'Linux', triples: ['x86_64-unknown-linux-gnu', 'aarch64-unknown-linux-gnu'], bundle: 'linux' },
};
export function cargoTargetDirectory(crateDirectory, env=process.env) {
  const metadata=JSON.parse(execFileSync('cargo',['metadata','--format-version','1','--no-deps','--locked'],{cwd:crateDirectory,env,encoding:'utf8'}));
  return metadata.target_directory;
}
function assertNoViewerBinary(listing) {
  if (listing.split('\n').some(path => path.split('/').at(-1) === 'leftcar-viewer')) {
    throw new Error('Linux Host bundle contains the retired leftcar-viewer binary');
  }
}
export function checkDebViewer(deb) {
  const members = execFileSync('ar', ['t', deb], {encoding:'utf8'}).split('\n');
  const dataTar = members.find(name => /^data\.tar(\.(gz|xz|zst|bz2))?$/.test(name));
  if (!dataTar) throw new Error('Missing Debian data archive');
  const flag = {gz:'-z', xz:'-J', zst:'--zstd', bz2:'-j'}[dataTar.split('.').at(-1)];
  const input = execFileSync('ar', ['p', deb, dataTar], {maxBuffer:1024**3});
  assertNoViewerBinary(execFileSync('tar', [...(flag?[flag]:[]), '-tf','-'], {input, encoding:'utf8', maxBuffer:16*1024**2}));
}
export async function checkAppImageViewer(appimage, staging, mainBinaryName, expected = new Map()) {
  const dir = await mkdtemp(join(staging,'appimage-inspection-'));
  try {
    execFileSync(appimage, ['--appimage-extract'], {cwd:dir, stdio:['ignore','ignore','inherit']});
    const root = join(dir,'squashfs-root');
    await stat(join(root,'usr/bin',mainBinaryName));
    for (const [path, bytes] of expected) {
      if (!(await readFile(join(root,path))).equals(bytes)) throw new Error(`AppImage differs from build: ${path}`);
    }
    assertNoViewerBinary((await readdir(root,{recursive:true})).join('\n'));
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
export const hostHelpers = ['leftcar-hostd', 'leftcar-cli'];
export function hostBuildArguments(plan) {
  return ['build', '--release', '--locked', ...plan.targetArguments, ...hostHelpers.flatMap(name => ['--bin', name])];
}
// NUL-delimited shell plan: paths with spaces remain single arguments. Resolving
// this plan reads metadata only; it never compiles, signs, installs or launches.
if(import.meta.main) {
  const [crate,product,platform='darwin']=process.argv.slice(2);
  if(!crate || !product)throw new Error('Usage: bun tools/build.host-plan.mjs <Host crate> <product name> [darwin|linux]');
  const plan=hostBuildPlan(cargoTargetDirectory(crate),execFileSync('rustc',['-vV'],{encoding:'utf8'}),product,platform);
  process.stdout.write([plan.targetDirectory,plan.bundlePath??plan.bundleDirectory,...hostBuildArguments(plan)].join('\0'));
}
