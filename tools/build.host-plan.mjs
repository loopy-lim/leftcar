import { execFileSync } from 'node:child_process';
import { join, isAbsolute } from 'node:path';
const HOST_TRIPLES = {
  darwin: { label: 'macOS', triples: ['aarch64-apple-darwin', 'x86_64-apple-darwin'], bundle: 'macos' },
  linux: { label: 'Linux', triples: ['x86_64-unknown-linux-gnu', 'aarch64-unknown-linux-gnu'], bundle: 'linux' },
};
export function cargoTargetDirectory(crateDirectory, env=process.env) {
  const metadata=JSON.parse(execFileSync('cargo',['metadata','--format-version','1','--no-deps','--locked'],{cwd:crateDirectory,env,encoding:'utf8'}));
  return metadata.target_directory;
}
export function cargoBuiltExecutable(messages, name) {
  const matches=messages.trim().split('\n').filter(Boolean).map(line=>JSON.parse(line)).filter(({reason,target,executable})=>
    reason==='compiler-artifact' && target.name===name && target.kind.includes('bin') && executable);
  if(matches.length!==1 || !isAbsolute(matches[0].executable))throw new Error(`Expected a single absolute Cargo executable for ${name}`);
  return matches[0].executable;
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
