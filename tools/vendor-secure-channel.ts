import { spawnSync } from "node:child_process";
import { readFileSync, rmSync, writeFileSync } from "node:fs";
import { fileURLToPath } from "node:url";

const entrypoint = "apps/viewer-expo/src/secure-channel.ts";
const target = "apps/viewer-nsh/catalog/secure-channel.js";
const esbuild = "node_modules/.bin/esbuild";
const check = process.argv.includes("--check");

const banner = "/* vendored from apps/viewer-expo/src/secure-channel.ts + @noble/ciphers @noble/curves @noble/hashes (MIT); regenerate with `bun tools/vendor-secure-channel.ts` */\n";

const staged = fileURLToPath(new URL("./.vendor-secure-channel.tmp", import.meta.url));

const result = spawnSync(esbuild, [
  entrypoint,
  "--bundle",
  "--format=esm",
  "--platform=browser",
  "--minify",
  "--legal-comments=inline",
  "--external:expo-crypto",
  `--outfile=${staged}`,
]);

if (result.status !== 0) {
  process.stderr.write(result.stderr.toString());
  process.exit(1);
}

const next = `${banner}${readFileSync(staged, "utf8")}`;
rmSync(staged, { force: true });

if (check) {
  const current = readFileSync(target, "utf8");
  if (current !== next) {
    console.error(`${target} is stale: run \`bun tools/vendor-secure-channel.ts\``);
    process.exit(1);
  }
} else {
  writeFileSync(target, next);
  console.log(`vendored ${entrypoint} + @noble/* -> ${target} (${next.length} bytes)`);
}
