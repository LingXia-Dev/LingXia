// The SDK and the compiler use the same public entry points and abort instrumentation.
import { build } from 'esbuild';
import { readFile, writeFile } from 'node:fs/promises';
import { fileURLToPath } from 'node:url';
import { boundedRuntime } from '../compiler/checkpoints.mjs';
import { viewScript } from '../compiler/compatibility.mjs';

const root = fileURLToPath(new URL('../', import.meta.url));
const target = new URL('../../../crates/lingxia-view/src/engine/sdk-runtime.js', import.meta.url);
const entry = `
  export * from './src/index.js';
  export * from './src/host.js';
  export { configureClasses, configureFonts, configureI18n, configureRelease, registerCatalogues, registerLanguageCatalogue } from './src/internal.js';
  export { h, __lxFn, __lxIn, __lxOut } from './src/runtime/jsx.js';
  export { jsx, jsxs } from './src/jsx-runtime.js';
  export { jsxDEV } from './src/jsx-dev-runtime.js';
`;
const options = {
  stdin: { contents: entry, resolveDir: root },
  absWorkingDir: root, bundle: true, write: false, format: 'cjs', target: 'es2020',
  minify: true, legalComments: 'none', plugins: [boundedRuntime],
};
const result = await build(options);
const script = viewScript('sdk-v1', {}, result.outputFiles[0].text);
// A patch may fix an implementation, but a new import must work on patch zero.
const scan = await build({ ...options, format: 'esm', metafile: true });
const names = Object.values(scan.metafile.outputs)[0].exports.sort().join('\n') + '\n';
for (const [file, contents] of [[target, script], [new URL('sdk-runtime.exports', target), names]]) {
  if (process.argv.includes('--check')) {
    if (await readFile(file, 'utf8') !== contents) throw Error(`Stale ${file.pathname}; run node scripts/regen.mjs`);
  } else {
    await writeFile(file, contents);
  }
}
