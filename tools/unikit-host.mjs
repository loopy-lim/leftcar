import { copyFileSync, existsSync, lstatSync, readdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { spawnSync } from "node:child_process";
import { resolve } from "node:path";

const repoRoot = resolve(import.meta.dir, "..");
const appDir = resolve(repoRoot, "apps/host-desktop/unikit");
const [subcommand = "doctor", ...rest] = process.argv.slice(2);

function ensureUnikitDeps() {
  if (existsSync(resolve(appDir, "node_modules/react-native/package.json"))) return;
  const install = spawnSync("bun", ["install", "--frozen-lockfile"], {
    cwd: appDir,
    stdio: "inherit",
    env: process.env,
  });
  if (install.error || install.status !== 0) {
    console.error("Failed to install apps/host-desktop/unikit dependencies");
    process.exit(install.status ?? 1);
  }
}

function resolveEngineBin() {
  if (process.env.UNIKIT_ENGINE_BIN && existsSync(process.env.UNIKIT_ENGINE_BIN)) {
    return process.env.UNIKIT_ENGINE_BIN;
  }
  const sibling = resolve(repoRoot, "../unikit-desktop/bin/unikit");
  if (existsSync(sibling)) return sibling;
  return "unikit";
}

function resolveHostdBinaries(env) {
  const releaseDir = resolve(repoRoot, "apps/host-desktop/src-tauri/target/release");
  const hostd = resolve(releaseDir, "leftcar-hostd");
  const cli = resolve(releaseDir, "leftcar-cli");
  if (!existsSync(hostd) || !existsSync(cli)) {
    const build = spawnSync(
      "cargo",
      [
        "build",
        "--release",
        "--locked",
        "--manifest-path",
        resolve(repoRoot, "apps/host-desktop/src-tauri/Cargo.toml"),
        "--bin",
        "leftcar-hostd",
        "--bin",
        "leftcar-cli",
      ],
      { cwd: repoRoot, stdio: "inherit", env },
    );
    if (build.error || build.status !== 0) {
      console.error("Failed to build leftcar-hostd and leftcar-cli");
      process.exit(build.status ?? 1);
    }
  }
  return { hostd, cli };
}

function parsePackageOptions(args) {
  let output = resolve(repoRoot, "dist/leftcar-unikit-linux-x64");
  let installer = null;
  let force = false;
  const forward = [];
  for (let i = 0; i < args.length; i += 1) {
    const arg = args[i];
    if (arg === "--output" && i + 1 < args.length) {
      output = resolve(args[i + 1]);
      i += 1;
    } else if (arg === "--installer" && i + 1 < args.length) {
      installer = resolve(args[i + 1]);
      i += 1;
    } else if (arg === "--force") {
      force = true;
    } else {
      forward.push(arg);
    }
  }
  return { output, installer, force, forward };
}

ensureUnikitDeps();
const bin = resolveEngineBin();
const env = {
  ...process.env,
  LEFTCAR_REPO_ROOT: repoRoot,
  UNIKIT_WINDOW_TITLE: process.env.UNIKIT_WINDOW_TITLE || "Leftcar",
};

if (subcommand === "package") {
  const { output, installer, force, forward } = parsePackageOptions(rest);
  if (force && existsSync(output)) {
    rmSync(output, { recursive: true, force: true });
  }
  const { hostd, cli } = resolveHostdBinaries(env);
  const pack = spawnSync(
    bin,
    [
      "package",
      appDir,
      "--platform",
      "linux",
      "--engine",
      "skia",
      "--rustra-plugin",
      "leftcar-host-unikit",
      "--id",
      "leftcar.ll3.kr",
      "--output",
      output,
      ...forward,
    ],
    { cwd: repoRoot, stdio: "inherit", env },
  );
  if (pack.error || pack.status !== 0) {
    process.exit(pack.status ?? 1);
  }
  copyFileSync(hostd, resolve(output, "leftcar-hostd"));
  copyFileSync(cli, resolve(output, "leftcar-cli"));
  const startPath = resolve(output, "start");
  if (existsSync(startPath)) {
    const original = readFileSync(startPath, "utf8");
    const patched = original.replace(
      "exec ./unikit-skia ",
      'export UNIKIT_WINDOW_TITLE="${UNIKIT_WINDOW_TITLE:-Leftcar}" LEFTCAR_HOSTD_BIN="$PWD/leftcar-hostd"\nexec ./unikit-skia ',
    );
    writeFileSync(startPath, patched, { mode: 0o755 });
  }
  const runtimeJsonPath = resolve(output, "runtime.json");
  if (existsSync(runtimeJsonPath)) {
    const manifest = JSON.parse(readFileSync(runtimeJsonPath, "utf8"));
    const files = readdirSync(output, { recursive: true })
      .map((entry) => String(entry).replaceAll("\\", "/"))
      .filter((entry) => entry !== "runtime.json" && lstatSync(resolve(output, entry)).isFile())
      .sort();
    manifest.files = files;
    manifest.executables = ["leftcar-cli", "leftcar-hostd"];
    writeFileSync(runtimeJsonPath, JSON.stringify(manifest));
  }
  if (installer) {
    const inst = spawnSync(bin, ["installer", output, "--output", installer], {
      cwd: repoRoot,
      stdio: "inherit",
      env,
    });
    if (inst.error || inst.status !== 0) {
      process.exit(inst.status ?? 1);
    }
  }
  console.log(`Packaged UniKit Linux host: ${output}`);
  process.exit(0);
}

const args = [subcommand, appDir, "--rustra-plugin", "leftcar-host-unikit", ...rest];
const result = spawnSync(bin, args, { cwd: repoRoot, stdio: "inherit", env });
if (result.error) {
  console.error(`Failed to run UniKit Engine (${bin}): ${result.error.message}`);
  process.exit(1);
}
process.exit(result.status ?? 1);
