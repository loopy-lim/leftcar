import { readFile, writeFile } from "node:fs/promises";
import { dirname, resolve } from "node:path";
import { compile } from "@tailwindcss/node";
import { Scanner } from "@tailwindcss/oxide";

export async function compileUiStyles(outdir) {
  const file = resolve(import.meta.dir, "../../apps/viewer-expo/global.css");
  const compiler = await compile(await readFile(file, "utf8"), { base: dirname(file), onDependency() {} });
  const scanner = new Scanner({ sources: [...compiler.sources, { base: dirname(file), pattern: "**/*", negated: false }] });
  const reset = "@layer base { html, body, #root { height: 100%; width: 100%; margin: 0; } #root > [data-rn-view] { height: 100%; } [data-rn-view] { display: flex; flex-direction: column; } }\n";
  await writeFile(`${outdir}/viewer.css`, reset + compiler.build(scanner.scan()));
}
