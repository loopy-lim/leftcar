import { spawnSync, execFileSync } from 'node:child_process';
import { readFile, writeFile, mkdir, mkdtemp, readdir, cp, realpath, stat, copyFile } from 'node:fs/promises';
import { join, resolve, basename, relative, isAbsolute, sep, dirname } from 'node:path';
import { tmpdir } from 'node:os';
import { diagnose, root } from './doctor.mjs';
import { cargoBuiltExecutable, cargoTargetDirectory, hostBuildPlan } from './build.host-plan.mjs';
import { benchmarkProfile } from './benchmark-profile.mjs';
import { sourceSnapshot, createManifest, hashPath, sha256, debInstalledFile, debMainBinary, debControl } from './release-manifest.mjs';
import {collectReleaseInputs,classifyAndroidSigning} from './release-inputs.mjs';
import {signShim,verifyBundleSignatures} from './release-signing.mjs';
const args=process.argv.slice(2).filter(a=>a!=='--');
const scope=args[0];
if(!['android-debug','android-internal','android-release','host-macos-internal','host-linux-internal'].includes(scope))throw new Error('Usage: bun run build <android-debug|android-internal|android-release|host-macos-internal|host-linux-internal>');
const hostMacos=scope==='host-macos-internal',hostLinux=scope==='host-linux-internal',host=hostMacos||hostLinux;
if(!diagnose(hostLinux?'host-linux':hostMacos?'host-macos':'android'))throw new Error('Resolve doctor prerequisites first');
const profile=benchmarkProfile(process.env,{requireRoot:host});
if(profile && scope==='android-release')throw new Error('Benchmark package is internal only');
const buildEnv={...process.env};
if(buildEnv.CARGO_TARGET_DIR)buildEnv.CARGO_TARGET_DIR=resolve(root,buildEnv.CARGO_TARGET_DIR);
delete buildEnv.LEFTCAR_BENCHMARK_BUILD_PROFILE;
if(host && profile)buildEnv.LEFTCAR_BENCHMARK_BUILD_PROFILE=profile.slug;
// Local internal packaging never submits notarization, even if the caller's
// shell happens to contain signing/notarization account variables.
for(const name of ['APPLE_ID','APPLE_PASSWORD','APPLE_TEAM_ID','APPLE_API_KEY','APPLE_API_ISSUER','APPLE_API_KEY_PATH','APPLE_SIGNING_IDENTITY','APPLE_CERTIFICATE','APPLE_CERTIFICATE_PASSWORD'])delete buildEnv[name];
const run=(cmd,args,cwd=root,env=buildEnv)=>{
 const result=spawnSync(cmd,args,{cwd,env,encoding:'utf8',stdio:'inherit'});
 if(result.error||result.status!==0)throw new Error(`${cmd} failed (${result.status})`);
};
const signingRun=(cmd,args)=>spawnSync(cmd,args,{cwd:root,env:buildEnv,encoding:'utf8'});
if(!host && scope!=='android-release') {
  const override=process.env.LEFTCAR_INTERNAL_DEBUG_KEYSTORE;
  const key=override??join(root,'apps/viewer-expo/android/app/debug.keystore');
  if((override!==undefined && !isAbsolute(override)) || !(await stat(key).catch(()=>null))?.isFile())throw new Error('Debug/internal packaging requires the existing app/debug.keystore or LEFTCAR_INTERNAL_DEBUG_KEYSTORE=<existing absolute debug-keystore path>. No key is created.');
}
const before=await sourceSnapshot(root);
const releaseInputs=await collectReleaseInputs(root,scope,{source:before,cargoAuditDb:process.env.LEFTCAR_CARGO_AUDIT_DB??null});
const receiptRoot=process.env.LEFTCAR_BUILD_RECEIPTS ? resolve(process.env.LEFTCAR_BUILD_RECEIPTS) : tmpdir();
await mkdir(receiptRoot,{recursive:true});
const relativeReceipt=relative(await realpath(root),await realpath(receiptRoot));
if(relativeReceipt==='' || (relativeReceipt!=='..' && !relativeReceipt.startsWith(`..${sep}`) && !isAbsolute(relativeReceipt)))throw new Error('LEFTCAR_BUILD_RECEIPTS must be outside the repository to keep receipts independent of source inputs');
const receipts=await mkdtemp(join(receiptRoot,`leftcar-${scope}-`));
let artifacts, signing;
let artifactMetadata;
let buildTarget=null,targetClaim=null;
if(hostMacos){
 if(process.platform!=='darwin')throw new Error('host-macos-internal requires macOS');
 const hostCrate=join(root,'apps/host-desktop/src-tauri');
 const hostPlan=hostBuildPlan(cargoTargetDirectory(hostCrate,buildEnv),execFileSync('rustc',['-vV'],{env:buildEnv,encoding:'utf8'}),profile?.hostProductName||'Leftcar Host');
 buildEnv.CARGO_TARGET_DIR=hostPlan.targetDirectory;
 buildTarget=hostPlan.targetTriple;
 const signingIdentity=process.env.LEFTCAR_HOST_SIGNING_IDENTITY || '-';
 const shim=join(root,'native/macos-capture-shim/libleftcar_capture.dylib');
 run('zsh',['tools/build-macos-capture-shim.zsh','library',shim]);
 // Tauri copies the shim as an opaque resource and never signs it. Sign it here,
 // before bundling, so the bundle seals signed bytes that library validation accepts.
 signShim(shim,{identity:signingIdentity,run:signingRun});
 const config={...(profile?{identifier:profile.hostIdentifier,productName:profile.hostProductName}:{}),bundle:{macOS:{signingIdentity}}};
 const configFile=join(receipts,'host-profile-config.json');await writeFile(configFile,JSON.stringify(config,null,2));
 run('bun',['run','tauri','build','--config','src-tauri/tauri.macos.conf.json','--config',configFile,'--bundles','app','--ci',...hostPlan.targetArguments,'--','--locked'],join(root,'apps/host-desktop'));
 const app=hostPlan.bundlePath;
 run('/usr/bin/codesign',['--verify','--deep','--strict',app]);
 const plistValue=key=>execFileSync('/usr/bin/plutil',['-extract',key,'raw','-o','-',join(app,'Contents/Info.plist')],{encoding:'utf8'}).trim();
 artifactMetadata={identifier:plistValue('CFBundleIdentifier'),version:plistValue('CFBundleShortVersionString')};
 if(artifactMetadata.identifier!==(profile?.hostIdentifier??'leftcar.ll3.kr'))throw new Error('Host bundle identifier does not match requested profile');
 const bundled=join(app,'Contents/Resources/libleftcar_capture.dylib');
 if(!(await readFile(shim)).equals(await readFile(bundled)))throw new Error('Host bundled shim differs from fresh build');
 artifacts=[{role:'host-bundle',path:app},{role:'native-shim',path:bundled}];
 const seal=spawnSync('/usr/bin/codesign',['-dvv',app],{encoding:'utf8'});
 if(seal.status!==0)throw new Error('Cannot inspect Host signing');
 signing={classification:signingIdentity!=='-'?'internal-configured-local-signing':'internal-ad-hoc',notarized:false,
   details:(seal.stderr??'').split('\n').filter(line=>/^(Signature=|Authority=|TeamIdentifier=|CDHash=|Identifier=)/.test(line))};
 if(signingIdentity!=='-')signing.code=await verifyBundleSignatures(app,{identity:signingIdentity,run:signingRun});
 targetClaim={platform:'darwin',architecture:buildTarget.startsWith('aarch64')?'arm64':'x64',triple:buildTarget};
}else if(hostLinux){
 if(process.platform!=='linux')throw new Error('host-linux-internal requires Linux');
 const hostCrate=join(root,'apps/host-desktop/src-tauri');
 const hostPlan=hostBuildPlan(cargoTargetDirectory(hostCrate,buildEnv),execFileSync('rustc',['-vV'],{env:buildEnv,encoding:'utf8'}),profile?.hostProductName||'Leftcar Host','linux');
 buildEnv.CARGO_TARGET_DIR=hostPlan.targetDirectory;
 buildTarget=hostPlan.targetTriple;
 const tauri=JSON.parse(await readFile(join(hostCrate,'tauri.conf.json'),'utf8'));
 const config={...(profile?{identifier:profile.hostIdentifier,productName:profile.hostProductName}:{}),bundle:{externalBin:['bin/leftcar-viewer']}};
 const configFile=join(receipts,'host-profile-config.json');await writeFile(configFile,JSON.stringify(config,null,2));
 // linuxdeploy ships as a type-2 AppImage; without this it needs libfuse2 just to run the bundler.
 buildEnv.APPIMAGE_EXTRACT_AND_RUN='1';
 // Its bundled strip predates SHT_RELR (`.relr.dyn`) and fails on libraries linked by
 // current binutils/lld; distribution libraries are already stripped, so skipping is free.
 buildEnv.NO_STRIP='1';
 const viewerEnv={...buildEnv};delete viewerEnv.CARGO_TARGET_DIR;
 const messages=execFileSync('cargo',['build','--release','--package','leftcar-viewer','--bin','leftcar-viewer','--locked','--message-format=json-render-diagnostics',...hostPlan.targetArguments],{cwd:root,env:viewerEnv,encoding:'utf8',stdio:['ignore','pipe','inherit'],maxBuffer:32*1024*1024});
 const viewer=cargoBuiltExecutable(messages,'leftcar-viewer');
 const stagedViewer=join(hostCrate,'bin',`leftcar-viewer-${hostPlan.targetTriple}`);
 await mkdir(dirname(stagedViewer),{recursive:true});
 await copyFile(viewer,stagedViewer);
 run('bun',['run','tauri','build','--config','src-tauri/tauri.linux.conf.json','--config',configFile,'--bundles','deb,appimage','--ci',...hostPlan.targetArguments,'--','--locked'],join(root,'apps/host-desktop'));
 const bundleDir=kind=>join(hostPlan.bundleDirectory,kind);
 const only=async(kind,ext)=>{const found=(await readdir(bundleDir(kind))).filter(name=>name.endsWith(ext));if(found.length!==1)throw new Error(`Expected exactly one ${ext} bundle, found ${found.length}`);return join(bundleDir(kind),found[0])};
 const deb=await only('deb','.deb');
 const appimage=await only('appimage','.AppImage');
 const packaged=sha256(debMainBinary(deb,tauri.mainBinaryName));
 const packagedViewer=sha256(debMainBinary(deb,'leftcar-viewer'));
 if(packagedViewer!==sha256(await readFile(viewer)))throw new Error('Debian package viewer binary differs from the Cargo build output');
 const launcher=`${config.productName??tauri.productName}.desktop`;
 const installedLauncher=debInstalledFile(deb,`usr/share/applications/${launcher}`).toString('utf8');
 if(!installedLauncher.includes('\nName=Leftcar\n') || !installedLauncher.includes(`\nExec=${tauri.mainBinaryName}\n`))throw new Error('Debian package has an unexpected Leftcar launcher');
 const control=debControl(deb);
 const architecture=hostPlan.architecture==='x64'?'amd64':'arm64';
 if(control.Version!==tauri.version||control.Architecture!==architecture)throw new Error(`Debian package metadata does not match the build: ${JSON.stringify(control)}`);
 artifactMetadata={identifier:config.identifier??tauri.identifier,version:tauri.version,package:{name:control.Package,version:control.Version,architecture:control.Architecture,depends:control.Depends??null}};
 if(artifactMetadata.identifier!==(profile?.hostIdentifier??'leftcar.ll3.kr'))throw new Error('Host bundle identifier does not match requested profile');
 artifacts=[{role:'host-deb',path:deb},{role:'host-appimage',path:appimage},{role:'viewer-binary',path:viewer}];
 signing={classification:'internal-unsigned',notarized:false,details:['deb and AppImage are unsigned; openh264 (software fallback) and NVENC are loaded from the system at runtime',`packaged main binary sha256 ${packaged}`,`packaged viewer sha256 ${packagedViewer}`]};
 targetClaim={platform:'linux',architecture:hostPlan.architecture,triple:buildTarget,mainBinaryName:tauri.mainBinaryName};
}else{
 buildTarget='aarch64-linux-android';
 const release=scope!=='android-debug';
 const gradleArgs=[release?':app:assembleRelease':':app:assembleDebug','--no-daemon'];
 if(scope==='android-internal'||profile)gradleArgs.push('-PleftcarInternalBuild=true');
 run(process.platform==='win32'?'gradlew.bat':'./gradlew',gradleArgs,join(root,'apps/viewer-expo/android'));
 const variant=release?'release':'debug';
 const apk=join(root,`apps/viewer-expo/android/app/build/outputs/apk/${variant}/app-${variant}.apk`);
 const cargoNative=join(buildEnv.CARGO_TARGET_DIR??join(root,'target'),'aarch64-linux-android/release/libleftcar_viewer.so');
 const copiedNative=join(root,'apps/viewer-expo/android/app/libs/arm64-v8a/libleftcar_viewer.so');
 const capitalized=variant[0].toUpperCase()+variant.slice(1);
 const strippedNative=join(root,`apps/viewer-expo/android/app/build/intermediates/stripped_native_libs/${variant}/strip${capitalized}DebugSymbols/out/lib/arm64-v8a/libleftcar_viewer.so`);
 if(!(await readFile(cargoNative)).equals(await readFile(copiedNative)))throw new Error('Gradle copied library differs from actual Cargo output');
 artifacts=[{role:'viewer-apk',path:apk},{role:'native-cargo-unstripped',path:cargoNative},{role:'native-gradle-copy',path:copiedNative},{role:'native-agp-stripped-apk-input',path:strippedNative}];
 const sdk=process.env.ANDROID_HOME ?? process.env.ANDROID_SDK_ROOT;
 const versions=(await readdir(join(sdk,'build-tools'))).sort((a,b)=>a.localeCompare(b,undefined,{numeric:true}));
 const signer=join(sdk,'build-tools',versions.at(-1),process.platform==='win32'?'apksigner.bat':'apksigner');
 const certificate=execFileSync(signer,['verify','--print-certs',apk],{encoding:'utf8',env:buildEnv});
 const aapt=join(sdk,'build-tools',versions.at(-1),process.platform==='win32'?'aapt2.exe':'aapt2');
 const badging=execFileSync(aapt,['dump','badging',apk],{encoding:'utf8'});
 const packageMatch=badging.match(/^package: name='([^']+)' versionCode='([^']+)' versionName='([^']+)'/m);
 if(!packageMatch)throw new Error('Cannot read actual APK package/version metadata');
 artifactMetadata={identifier:packageMatch[1],versionCode:Number(packageMatch[2]),version:packageMatch[3]};
 if(artifactMetadata.identifier!==(profile?.viewerPackage??'leftcar.ll3.kr'))throw new Error('APK identifier does not match requested profile');
 const embedded=execFileSync('unzip',['-p',apk,'lib/arm64-v8a/libleftcar_viewer.so'],{maxBuffer:64*1024*1024});
 if(!embedded.equals(await readFile(strippedNative)))throw new Error('APK native library differs from AGP stripped input');
 signing=classifyAndroidSigning(certificate,scope);
}
const gradle=await readFile(join(root,'apps/viewer-expo/android/app/build.gradle'),'utf8');
const expo=await import(join(root,'apps/viewer-expo/app.config.ts'));
const versions={bun:Bun.version,android:{versionName:gradle.match(/versionName "([^"]+)"/)[1],versionCode:Number(gradle.match(/versionCode (\d+)/)[1])},expoConfig:expo.default.version,host:JSON.parse(await readFile(join(root,'apps/host-desktop/src-tauri/tauri.conf.json'),'utf8')).version};
versions.node=execFileSync('node',['--version'],{encoding:'utf8'}).trim();
versions.rust=execFileSync('rustc',['--version'],{encoding:'utf8'}).trim();
versions.androidNdk='27.1.12297006';
const archived=[];
const artifactRoot=join(receipts,'artifacts');await mkdir(artifactRoot);
for(const artifact of artifacts) {
  const path=join(artifactRoot,`${artifact.role}-${basename(artifact.path)}`);
  const original=await hashPath(artifact.path);
  await cp(artifact.path,path,{recursive:true,preserveTimestamps:true,errorOnExist:true,force:false});
  if((await hashPath(path)).sha256!==original.sha256)throw new Error(`Artifact archive differs: ${artifact.role}`);
  archived.push({...artifact,path,buildPath:artifact.path});
}
const manifest=await createManifest({root,before,artifacts:archived,versions,signing,profile,releaseInputs,artifactMetadata,target:targetClaim??{platform:'android',architecture:'arm64',abi:'arm64-v8a',triple:buildTarget}});
manifest.artifactMetadata=artifactMetadata;
manifest.artifactBuildPaths=archived.map(({role,buildPath})=>({role,buildPath}));
manifest.build={scope,targetTriple:buildTarget,cargoTargetDir:buildEnv.CARGO_TARGET_DIR??null,hostBuildProfile:buildEnv.LEFTCAR_BENCHMARK_BUILD_PROFILE??null,
  note:'Signing secrets are never recorded; actual certificate/seal evidence is recorded instead.'};
const output=join(receipts,`${scope}-manifest.json`);await writeFile(output,JSON.stringify(manifest,null,2)+'\n');
console.log(`Build manifest: ${output}`);
