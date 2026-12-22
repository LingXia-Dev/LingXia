import fs from "node:fs/promises";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { rolldown } from "rolldown";
import { minify } from "terser";

// The bridge runtime the host injects into every WebView page, as one script.
const __dirname = path.dirname(fileURLToPath(import.meta.url));
const packageDir = path.resolve(__dirname, "..");
const outputFile = path.join(packageDir, "dist", "bridge-runtime.es2020.js");

const bundle = await rolldown({ input: path.join(packageDir, "src", "bridge", "index.ts") });
const { output } = await bundle.generate({
  format: "iife",
  name: "__LingXiaBridgeBundle",
  sourcemap: false,
});
await bundle.close();

const result = await minify(output[0].code, {
  compress: true,
  mangle: true,
  format: { comments: false },
});
if (!result.code) {
  throw new Error("terser did not produce any output");
}
await fs.mkdir(path.dirname(outputFile), { recursive: true });
await fs.writeFile(outputFile, result.code);
