import { execFileSync } from 'node:child_process';
import { chmod, copyFile, cp, mkdir, mkdtemp, readFile, rename, stat, symlink, writeFile } from 'node:fs/promises';
import { join, resolve } from 'node:path';
import { cargoTargetDirectory, hostBuildArguments, hostHelpers, checkAppImageViewer, checkDebViewer } from './build.host-plan.mjs';
import { debInstalledFile } from './release-manifest.mjs';

export async function buildHost({root, plan, out, name, identifier, run}) {
  const target = {darwin:'macos', linux:'linux', win32:'windows'}[plan.platform];
  run('cargo',hostBuildArguments(plan),join(root,'apps/host-desktop/core'));
  run('nsh',['package','--target',target,'--name',name,'--id',identifier,'--out',out,
    '--icon',join(root,'apps/viewer-expo/assets/branding/leftcar-viewer-icon-source.png')],join(root,'apps/host-nsh'));
  const mac = target === 'macos';
  const directory = mac ? join(out,`${name}.app/Contents/MacOS`) : join(out,name);
  const resources = mac ? join(directory,'../Resources/nsh') : join(directory,'nsh');
  for (const file of ['app.json','bundle.nshc']) {
    if (!(await stat(join(resources,file))).size) throw new Error(`Empty NSH resource: ${file}`);
  }
  const suffix = target === 'windows' ? '.exe' : '';
  for (const helper of hostHelpers) {
    await copyFile(join(plan.releaseDirectory,helper+suffix),join(directory,helper+suffix));
  }
  return directory;
}

export async function sealMacHost({app, shim, identity, run}) {
  const contents = join(app,'Contents');
  await copyFile(shim,join(contents,'Resources/libleftcar_capture.dylib'));
  run('/usr/bin/plutil',['-replace','NSScreenCaptureUsageDescription','-string',
    'Leftcar Host needs screen recording access to stream this Mac display to a connected viewer.',join(contents,'Info.plist')]);
  const flags = identity === '-' ? [] : ['--timestamp','--options','runtime'];
  for (const file of [...hostHelpers.map(helper=>join(contents,'MacOS',helper)),app]) {
    run('/usr/bin/codesign',['--force',...flags,'--sign',identity,file]);
  }
}

export async function linuxPackages({directory, identifier, version, architecture, receipts, run}) {
  const stage = await mkdtemp(join(receipts,'packages-'));
  const debRoot = join(stage,'deb');
  const lib = 'usr/lib/leftcar';
  const payload = join(debRoot,lib);
  const launcher = `${identifier}.desktop`;
  const icon = `${identifier}.png`;
  const iconDir = 'usr/share/icons/hicolor/256x256/apps';
  for (const path of ['DEBIAN',lib,'usr/bin','usr/share/applications',iconDir]) await mkdir(join(debRoot,path),{recursive:true});
  await cp(join(directory,'nsh'),join(payload,'nsh'),{recursive:true});
  const expected = new Map();
  for (const name of ['leftcar',...hostHelpers]) {
    const source = join(directory,name==='leftcar'?'Leftcar':name);
    await copyFile(source,join(payload,name));
    await chmod(join(payload,name),0o755);
    await symlink(`../lib/leftcar/${name}`,join(debRoot,'usr/bin',name));
    expected.set(`${lib}/${name}`,await readFile(source));
  }
  for (const file of ['app.json','bundle.nshc']) expected.set(`${lib}/nsh/${file}`,await readFile(join(directory,'nsh',file)));
  await copyFile(join(directory,icon),join(debRoot,iconDir,icon));
  const desktop = `[Desktop Entry]\nType=Application\nName=Leftcar\nExec=leftcar\nIcon=${identifier}\nCategories=Network;RemoteAccess;\nTerminal=false\n`;
  await writeFile(join(debRoot,'usr/share/applications',launcher),desktop);
  await writeFile(join(debRoot,'DEBIAN/control'),`Package: leftcar-host\nVersion: ${version}\nArchitecture: ${architecture}\nMaintainer: Leftcar <support@ll3.kr>\nDepends: libgtk-4-1 (>= 4.14)\nDescription: Leftcar remote desktop host and viewer\n`);
  const deb = join(stage,'Leftcar.deb');
  run('dpkg-deb',['--root-owner-group','-Zgzip','--build',debRoot,deb]);
  checkDebViewer(deb);
  for (const [path, bytes] of expected) {
    if (!debInstalledFile(deb,path).equals(bytes)) throw new Error(`Debian package differs from build: ${path}`);
  }
  if (debInstalledFile(deb,`usr/share/applications/${launcher}`).toString()!==desktop) throw new Error('Unexpected Debian launcher');
  const appDir = join(stage,'Leftcar.AppDir');
  await mkdir(appDir);
  await rename(join(debRoot,'usr'),join(appDir,'usr'));
  await writeFile(join(appDir,launcher),desktop);
  await copyFile(join(directory,icon),join(appDir,icon));
  await symlink('usr/lib/leftcar/leftcar',join(appDir,'AppRun'));
  const appimage = join(stage,'Leftcar.AppImage');
  run('appimagetool',[appDir,appimage]);
  await checkAppImageViewer(appimage,receipts,'leftcar',expected);
  return {deb,appimage};
}

if (import.meta.main) {
  if (process.platform!=='win32') throw new Error('Direct invocation packages the Windows Host only');
  const root = resolve(import.meta.dirname,'..');
  const crate = join(root,'apps/host-desktop/core');
  const config = JSON.parse(await readFile(join(root,'apps/host-nsh/nsh.json'),'utf8'));
  const cargo = await readFile(join(crate,'Cargo.toml'),'utf8');
  if (config.version!==cargo.match(/^version\s*=\s*"([^"]+)"/m)?.[1]) throw new Error('Host component version mismatch');
  const target = 'x86_64-pc-windows-msvc';
  const plan = {platform:'win32',targetArguments:['--target',target],releaseDirectory:join(cargoTargetDirectory(crate),target,'release')};
  const run = (cmd,args,cwd=root)=>execFileSync(cmd,args,{cwd,stdio:'inherit'});
  const out = resolve(process.argv[2]);
  const directory = await buildHost({root,plan,out,name:'Leftcar',identifier:config.id,run});
  await stat(join(directory,'Leftcar.exe'));
}
