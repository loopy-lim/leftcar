import { mkdir, readFile, writeFile } from "node:fs/promises";
import { dirname, resolve } from "node:path";
import { createRequire } from "node:module";
import { spawnSync } from "node:child_process";
import { compileUiStyles } from "./styles.mjs";
const outdir = process.env.UI_TEST_DIR ?? "/tmp/leftcar-task4-ui";
await mkdir(outdir, { recursive: true });
await compileUiStyles(outdir);
// Resolve the declared workspace dependencies, independent of Bun's linker
// layout and peer-resolution hashes, while retaining one React instance.
const hostRequire = createRequire(resolve(import.meta.dir, "../../apps/host-desktop/package.json"));
const viewerRequire = createRequire(resolve(import.meta.dir, "../../apps/viewer-expo/package.json"));
const reactPath = dirname(hostRequire.resolve("react/package.json"));
const reactDomPath = dirname(hostRequire.resolve("react-dom/package.json"));
const reactPlugin = {
  name: "react-singleton",
  setup(build) {
    build.onResolve({ filter: /^uniwind$/ }, () => ({ path: `${import.meta.dir}/uniwind-io.jsx` }));
    build.onResolve({ filter: /^\.\.\/generated\/commands$/ }, args => args.importer.endsWith('/app/host.tsx') ? { path: `${import.meta.dir}/discovery-io.js` } : undefined);
    build.onResolve({ filter: /^lucide-react-native$/ }, () => ({ path: hostRequire.resolve("lucide-react") }));
    build.onResolve({ filter: /^react$/ }, () => ({ path: `${reactPath}/index.js` }));
    build.onResolve({ filter: /^react\/jsx-runtime$/ }, () => ({ path: `${reactPath}/jsx-runtime.js` }));
    build.onResolve({ filter: /^react\/jsx-dev-runtime$/ }, () => ({ path: `${reactPath}/jsx-dev-runtime.js` }));
    build.onResolve({ filter: /^react-dom$/ }, () => ({ path: `${reactDomPath}/index.js` }));
    build.onResolve({ filter: /^react-dom\/client$/ }, () => ({ path: `${reactDomPath}/client.js` }));
  },
};

const result = await Bun.build({
  entrypoints: [`${import.meta.dir}/entry.jsx`],
  format: "iife",
  outdir,
  target: "browser",
  plugins: [reactPlugin],
});
if (!result.success) throw new Error(result.logs.join("\n"));
const designSystem = await Bun.build({ entrypoints: [`${import.meta.dir}/design-system.jsx`], outdir, target: "browser", format: "iife", plugins: [reactPlugin, {
  name: "design-system-platform-boundary", setup(build) {
    build.onResolve({ filter: /^(react-native|react-native-safe-area-context)$/ }, () => ({ path: `${import.meta.dir}/camera-io.jsx` }));
  },
}] });
if (!designSystem.success) throw new Error(designSystem.logs.join("\n"));
for (const platform of ["host", "viewer"]) {
  await writeFile(`${outdir}/design-system-${platform}.html`, `<!doctype html><meta charset="utf-8"><link rel="stylesheet" href="${platform}.css"><div id="root"></div><script src="design-system.js"></script>`);
}
const extendedDisplay = await Bun.build({ entrypoints: [`${import.meta.dir}/extended-display.jsx`], outdir, target: "browser", format: "iife", plugins: [reactPlugin] });
if (!extendedDisplay.success) throw new Error(extendedDisplay.logs.join("\n"));
await writeFile(`${outdir}/extended-display.html`, '<!doctype html><meta charset="utf-8"><div id="root"></div><script src="extended-display.js"></script>');
const extensionViewer = await Bun.build({ entrypoints: [`${import.meta.dir}/extension-viewer.jsx`], outdir, target: "browser", format: "iife", plugins: [reactPlugin, {
  name: "extension-network-and-os", setup(build) {
    build.onResolve({ filter: /^@tanstack\/react-query$/ }, () => ({ path: resolve(dirname(viewerRequire.resolve("@tanstack/react-query/package.json")), "build/modern/index.js") }));
    build.onResolve({ filter: /^(react-native|expo-secure-store|expo-router|expo-clipboard|expo-constants|expo-crypto)$/ }, () => ({ path: `${import.meta.dir}/viewer-io.js` }));
    build.onResolve({ filter: /^react-native-tcp-socket$/ }, () => ({ path: `${import.meta.dir}/tcp-io.js` }));
    build.onResolve({ filter: /^\.\/control$/ }, args => args.importer.endsWith('/src/session.ts') ? { path: `${import.meta.dir}/extension-control-io.js` } : undefined);
  },
}] });
if (!extensionViewer.success) throw new Error(extensionViewer.logs.join("\n"));
await writeFile(`${outdir}/extension-viewer.html`, '<!doctype html><meta charset="utf-8"><div id="root"></div><script src="extension-viewer.js"></script>');
if (process.argv.includes("--extended-display")) process.exit(0);
const desktopHost = resolve(import.meta.dir, "../../apps/host-desktop");
const desktopBuild = spawnSync("bun", ["run", "build", "--outDir", resolve(outdir, "desktop-host"), "--emptyOutDir"], {
  cwd: desktopHost,
  stdio: "inherit",
});
if (desktopBuild.error || desktopBuild.status !== 0) throw new Error(`Desktop viewer fixture build failed (${desktopBuild.status})`);
await writeFile(
  `${outdir}/index.html`,
  '<!doctype html><html><head><meta charset="utf-8"><title>Isolated UI regression</title></head><body><div id="root"></div><script src="entry.js"></script></body></html>',
);
const hostConfig = JSON.parse(await readFile(resolve(import.meta.dir, "../../apps/host-desktop/src-tauri/tauri.conf.json"), "utf8"));
const csp = hostConfig.app.security.csp;
const policy = typeof csp === "string" ? csp : csp ? Object.entries(csp).map(([directive, sources]) => `${directive} ${Array.isArray(sources) ? sources.join(" ") : sources}`).join("; ") : "";
await writeFile(`${outdir}/host-csp.html`, `<!doctype html><html><head><meta charset="utf-8"><meta http-equiv="Content-Security-Policy" content="${policy.replaceAll('"', '&quot;')}"></head><body><div id="root"></div><script src="entry.js"></script></body></html>`);

const viewer = await Bun.build({
  entrypoints: [`${import.meta.dir}/catalog.jsx`],
  outdir,
  target: "browser",
  format: "iife",
  plugins: [
    // reactPlugin 미적용 시 임포터 위치(tools 루트 vs apps/viewer-expo 심볼릭
    // 링크)에 따라 React가 물리적으로 2벌 번들링되어 마운트 즉시
    // "Cannot read properties of null (reading 'useState')"로 크래시한다.
    reactPlugin,
    {
      name: "controlled-device-io",
      setup(build) {
        // fixture(저장소 루트 node_modules)와 앱(viewer-expo node_modules)이
        // 서로 다른 tanstack 사본을 가져오지 않게 단일 경로로 고정한다.
        build.onResolve({ filter: /^@tanstack\/react-query$/ }, () => ({ path: resolve(dirname(viewerRequire.resolve("@tanstack/react-query/package.json")), "build/modern/index.js") }));
        build.onResolve(
          {
            filter:
              /^(react-native|expo-secure-store|expo-router|expo-clipboard|expo-constants|expo-crypto)$/,
          },
          () => ({ path: `${import.meta.dir}/viewer-io.js` }),
        );
        build.onResolve({ filter: /^react-native-tcp-socket$/ }, () => ({
          path: `${import.meta.dir}/tcp-io.js`,
        }));
      },
    },
  ],
});
if (!viewer.success) throw new Error(viewer.logs.join("\n"));
await writeFile(
  `${outdir}/catalog.html`,
  '<!doctype html><html><head><meta charset="utf-8"><title>Isolated catalog lifecycle</title></head><body><div id="root"></div><script src="catalog.js"></script></body></html>',
);

const pairingGrants = await Bun.build({entrypoints:[`${import.meta.dir}/pairing-grants.jsx`],outdir,target:"browser",format:"iife", plugins: [reactPlugin]});
if(!pairingGrants.success)throw new Error(pairingGrants.logs.join("\n"));
await writeFile(`${outdir}/pairing-grants.html`,'<!doctype html><html><head><meta charset="utf-8"><title>Isolated actual pairing parent</title></head><body><div id="root"></div><script src="pairing-grants.js"></script></body></html>');
const camera=await Bun.build({entrypoints:[`${import.meta.dir}/camera.jsx`],outdir,target:'browser',format:'iife',plugins:[reactPlugin,{name:'camera-os-only',setup(build){
 build.onResolve({filter:/^(react-native|expo-camera|expo-linking|react-native-safe-area-context|expo-router|@expo\/vector-icons)$/},()=>({path:`${import.meta.dir}/camera-io.jsx`}));
 build.onResolve({filter:/^(expo-secure-store|expo-clipboard|expo-constants|expo-crypto)$/},()=>({path:`${import.meta.dir}/viewer-io.js`}));
 build.onResolve({filter:/^react-native-tcp-socket$/},()=>({path:`${import.meta.dir}/tcp-io.js`}));
}}]});if(!camera.success)throw new Error(camera.logs.join('\n'));
await writeFile(`${outdir}/camera.html`,'<!doctype html><meta charset="utf-8"><div id="root"></div><script src="camera.js"></script>');

const host = await Bun.build({ entrypoints: [`${import.meta.dir}/host.jsx`], outdir, target: 'browser', format: 'iife', plugins: [reactPlugin, { name: 'host-os-and-transport-only', setup(build) {
  build.onResolve({ filter: /^(react-native|react-native-safe-area-context|expo-router|@expo\/vector-icons)$/ }, () => ({path: `${import.meta.dir}/host-io.jsx`}));
  build.onResolve({ filter: /^(expo-clipboard|expo-constants|expo-crypto)$/ }, () => ({path: `${import.meta.dir}/viewer-io.js`}));
  build.onResolve({ filter: /^expo-secure-store$/ }, () => ({path: `${import.meta.dir}/host-storage-io.js`}));
  build.onResolve({ filter: /^\.\/control$/ }, args => args.importer.endsWith('/src/session.ts') ? ({path: `${import.meta.dir}/host-control-io.js`}) : undefined);
  build.onResolve({ filter: /^react-native-tcp-socket$/ }, () => ({path: `${import.meta.dir}/tcp-io.js`}));
} }] });
if (!host.success) throw new Error(host.logs.join('\n'));
await writeFile(`${outdir}/host.html`, '<!doctype html><meta charset="utf-8"><div id="root"></div><script src="host.js"></script>');

const hubConnect = await Bun.build({ entrypoints: [`${import.meta.dir}/hub-connect.jsx`], outdir, target: 'browser', format: 'iife', plugins: [reactPlugin, { name: 'hub-os-and-transport-only', setup(build) {
  build.onResolve({ filter: /^(react-native|react-native-safe-area-context|@expo\/vector-icons)$/ }, () => ({path: `${import.meta.dir}/host-io.jsx`}));
  build.onResolve({ filter: /^expo-router$/ }, () => ({path: `${import.meta.dir}/hub-connect-io.jsx`}));
  build.onResolve({ filter: /^(expo-clipboard|expo-constants|expo-crypto)$/ }, () => ({path: `${import.meta.dir}/viewer-io.js`}));
  build.onResolve({ filter: /^expo-secure-store$/ }, () => ({path: `${import.meta.dir}/host-storage-io.js`}));
  build.onResolve({ filter: /^\.\/control$/ }, args => args.importer.endsWith('/src/session.ts') ? ({path: `${import.meta.dir}/host-control-io.js`}) : undefined);
  build.onResolve({ filter: /^react-native-tcp-socket$/ }, () => ({path: `${import.meta.dir}/tcp-io.js`}));
} }] });
if (!hubConnect.success) throw new Error(hubConnect.logs.join('\n'));
await writeFile(`${outdir}/hub-connect.html`, '<!doctype html><meta charset="utf-8"><div id="root"></div><script src="hub-connect.js"></script>');

const screens = await Bun.build({ entrypoints: [`${import.meta.dir}/viewer-screens.jsx`], outdir, target: "browser", format: "iife", plugins: [reactPlugin, {
  name: "whole-viewer-device-boundary", setup(build) {
    build.onResolve({ filter: /^@tanstack\/react-query$/ }, () => ({ path: resolve(dirname(viewerRequire.resolve("@tanstack/react-query/package.json")), "build/modern/index.js") }));
    build.onResolve({ filter: /^(react-native|react-native-safe-area-context|expo-router|@expo\/vector-icons)$/ }, () => ({ path: `${import.meta.dir}/camera-io.jsx` }));
    build.onResolve({ filter: /^(expo-secure-store|expo-clipboard|expo-constants|expo-crypto)$/ }, () => ({ path: `${import.meta.dir}/viewer-io.js` }));
    build.onResolve({ filter: /^react-native-tcp-socket$/ }, () => ({ path: `${import.meta.dir}/tcp-io.js` }));
  },
}] });
if (!screens.success) throw new Error(screens.logs.join("\n"));
await writeFile(`${outdir}/viewer-screens.html`, '<!doctype html><meta charset="utf-8"><div id="root"></div><script src="viewer-screens.js"></script>');

const unikitHost = await Bun.build({ entrypoints: [`${import.meta.dir}/unikit-host.jsx`], outdir, target: "browser", format: "iife", plugins: [reactPlugin, {
  name: "unikit-host-react-native-web",
  setup(build) {
    build.onResolve({ filter: /^react-native$/ }, () => ({ path: hostRequire.resolve("react-native-web") }));
  },
}] });
if (!unikitHost.success) throw new Error(unikitHost.logs.join("\n"));
await writeFile(`${outdir}/unikit-host.html`, '<!doctype html><meta charset="utf-8"><style>html,body,#root{height:100%;margin:0}#root{display:flex;flex-direction:column}</style><div id="root"></div><script src="unikit-host.js"></script>');

for (const [file, style] of [
  ["index", "host"], ["host-csp", "host"], ["pairing-grants", "host"], ["extended-display", "host"],
  ["viewer-screens", "viewer"], ["extension-viewer", "viewer"], ["catalog", "viewer"], ["camera", "viewer"], ["host", "viewer"], ["hub-connect", "viewer"],
]) {
  const path = `${outdir}/${file}.html`;
  const html = await readFile(path, "utf8");
  await writeFile(path, html.replace('<div id="root">', `<link rel="stylesheet" href="${style}.css"><div id="root">`));
}
