import {execFileSync} from 'node:child_process';
import {appendFileSync, chmodSync, readFileSync} from 'node:fs';
import {createHash} from 'node:crypto';
import {join} from 'node:path';

const assets = {
  'darwin-arm64':['nsh-macos-arm64.tar.gz','eed54ce5bdcafee33fcc99d63203b5bfcae478cb805c72df35c8b65aa27a9913'],
  'linux-x64':['nsh-linux-x86_64.tar.gz','d6fd87bed647299bafbe81da9b1f5d65a035e4c8af420a237c285cbd632cd200'],
  'win32-x64':['nsh-windows-x86_64.zip','2fded0e8d9634a81e4d9cabba297a7e1a17786664f318eb19851c873e856a8c4'],
};
const [asset,digest]=assets[`${process.platform}-${process.arch}`];
const cwd=process.env.RUNNER_TEMP;
const bin=join(cwd,'nsh/bin');
function download(url,path,expected) {
  execFileSync('curl',['-fsSL','--retry','3','-o',path,url],{cwd});
  if(createHash('sha256').update(readFileSync(path)).digest('hex')!==expected) throw new Error(`Digest mismatch: ${path}`);
}
const archive=join(cwd,asset);
download(`https://github.com/longbridge/nsh/releases/download/v0.9.0/${asset}`,archive,digest);
execFileSync('tar',['-xf',archive],{cwd});
if(process.platform==='linux') {
  const appimage=join(bin,'appimagetool');
  download('https://github.com/AppImage/appimagetool/releases/download/1.9.1/appimagetool-x86_64.AppImage',appimage,'ed4ce84f0d9caff66f50bcca6ff6f35aae54ce8135408b3fa33abfc3cb384eb0');
  chmodSync(appimage,0o755);
}
appendFileSync(process.env.GITHUB_PATH,`${bin}\n`);
