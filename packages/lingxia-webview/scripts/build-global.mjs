import fs from "node:fs/promises";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { rolldown } from "rolldown";

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const packageDir = path.resolve(__dirname, "..");
const distDir = path.join(packageDir, "dist");
const bridgeModules = path.join(distDir, "bridge");
const bridgeIndex = path.join(bridgeModules, "index.js");
const bridgeFacadeFile = path.join(distDir, "__bridge_facade__.js");
const bundleFile = path.join(distDir, "global.bundle.js");
const modernFile = path.join(distDir, "global.es2020.js");

// The host already booted the bridge; importing its index would boot another.
// The page API needs only the fault panel and the host store.
await fs.writeFile(
  bridgeFacadeFile,
  [
    `export { renderPageFault } from ${JSON.stringify(path.join(bridgeModules, "error.js"))};`,
    `export { getHost, subscribeHost } from ${JSON.stringify(path.join(bridgeModules, "host.js"))};`,
    `export { holdLeaveGuard } from ${JSON.stringify(path.join(bridgeModules, "leave-guard.js"))};`,
    "",
  ].join("\n"),
);
try {
  const bundle = await rolldown({
    input: path.join(distDir, "global.js"),
    plugins: [
      {
        name: "bridge-facade",
        resolveId(source, importer) {
          if (importer && path.resolve(path.dirname(importer), source) === bridgeIndex) {
            return bridgeFacadeFile;
          }
        },
      },
    ],
  });
  await bundle.write({ file: bundleFile, format: "iife", name: "LingXiaPage" });
  await bundle.close();
  await fs.copyFile(bundleFile, modernFile);
  await stripSourceMap(modernFile);
} finally {
  await fs.rm(bundleFile, { force: true });
  await fs.rm(bridgeFacadeFile, { force: true });
}

async function stripSourceMap(file) {
  const source = await fs.readFile(file, "utf8");
  await fs.writeFile(file, source.replace(/\/\/# sourceMappingURL=.*\n?$/, ""));
}
