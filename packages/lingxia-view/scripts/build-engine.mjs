#!/usr/bin/env node
// Builds engine/: the compiler as one script the lingxia CLI runs in its embedded JS engine
// (JSC or QuickJS), with tailwindcss, postcss and regexpu-core inside and host-engine.mjs in
// place of host.mjs. `npm install` (prepare) and `npm pack` run it.
//
// engine/manifest.json carries the ENGINE_ABI the engine speaks, and a fingerprint of the package
// files the build took in, hashed as `${path}\0${bytes}\0` in path order: the CLI recomputes it
// and refuses an engine older than the sources beside it.
import { build } from 'esbuild';
import { createHash } from 'node:crypto';
import { mkdirSync, readdirSync, readFileSync, writeFileSync } from 'node:fs';
import { createRequire } from 'node:module';
import { dirname, relative, resolve, sep } from 'node:path';
import { fileURLToPath } from 'node:url';

const root = resolve(dirname(fileURLToPath(import.meta.url)), '..');
const out = resolve(root, 'engine');
const require = createRequire(import.meta.url);
const hostEngine = resolve(root, 'compiler/host-engine.mjs');

// regexpu-core requires `regenerate-unicode-properties/${path}.js` at run time; the engine has no
// require, so every table is listed for a static dispatch.
const unicodeProps = dirname(require.resolve('regenerate-unicode-properties/package.json'));
function unicodePropsTable() {
  const entries = [];
  for (const category of ['Binary_Property', 'General_Category', 'Property_of_Strings', 'Script', 'Script_Extensions']) {
    for (const file of readdirSync(resolve(unicodeProps, category))) {
      if (!file.endsWith('.js')) continue;
      const key = `${category}/${file.slice(0, -3)}`;
      entries.push(`  ${JSON.stringify(key)}: () => require(${JSON.stringify(`regenerate-unicode-properties/${key}.js`)}),`);
    }
  }
  return `const TABLE = {\n${entries.join('\n')}\n};\nmodule.exports = p => { const f = TABLE[p]; if (!f) throw new Error('Unknown unicode property: ' + p); return f(); };\n`;
}

const result = await build({
  write: false,
  metafile: true,
  absWorkingDir: root,
  entryPoints: [resolve(root, 'compiler/index.mjs')],
  outfile: resolve(out, 'engine.js'),
  bundle: true,
  minifyWhitespace: true,
  minifySyntax: true,
  format: 'cjs',
  platform: 'neutral',
  mainFields: ['module', 'main'],
  conditions: ['import', 'default'],
  target: 'es2020',
  loader: { '.css': 'text' },
  logLevel: 'silent',
  plugins: [{
    name: 'lx-engine',
    setup(builder) {
      builder.onResolve({ filter: /^\.\/host\.mjs$/ }, () => ({ path: hostEngine }));
      builder.onResolve({ filter: /^(?:node:|esbuild$|rolldown(?:\/|$))|^(?:fs|path|url)$/ }, args => {
        // postcss reaches for path, url and fs itself; the engine host carries those names too.
        if (args.importer.includes(`${sep}node_modules${sep}`) && /^(?:node:)?(?:fs|path|url)$/.test(args.path)) {
          return { path: hostEngine };
        }
        throw new Error(`${args.importer}: imports ${args.path}; compiler modules reach the host through ./host.mjs`);
      });
      builder.onResolve({ filter: /^__lx_unicode_props__$/ }, () => ({ path: 'table', namespace: 'lx-unicode-props' }));
      builder.onLoad({ filter: /.*/, namespace: 'lx-unicode-props' }, () => ({
        contents: unicodePropsTable(),
        loader: 'js',
        resolveDir: unicodeProps,
      }));
      builder.onLoad({ filter: /regexpu-core[\\/]rewrite-pattern\.js$/ }, args => {
        const text = readFileSync(args.path, 'utf8');
        const patched = text.replace(
          /require\(`regenerate-unicode-properties\/\$\{\s*path\s*\}\.js`\)/,
          'require("__lx_unicode_props__")(path)',
        );
        if (patched === text) throw new Error(`${args.path}: the regenerate-unicode-properties require moved; update the patch`);
        return { contents: patched, loader: 'js', resolveDir: dirname(args.path) };
      });
    },
  }],
});
// esbuild leaves import.meta empty in CJS output: a compiler module that reads it must go through the host.
const meta = result.warnings.filter(warning => /import\.meta/.test(warning.text));
if (meta.length) {
  throw new Error(meta.map(w => `${w.location?.file}:${w.location?.line}: ${w.text}`).join('\n'));
}

const files = Object.keys(result.metafile.inputs)
  .filter(input => !input.startsWith('lx-unicode-props:'))
  .map(input => resolve(root, input))
  .filter(path => path.startsWith(root + sep) && !path.includes(`${sep}node_modules${sep}`))
  .map(path => relative(root, path).split(sep).join('/'))
  .sort();
const normalizeLf = buf => {
  if (!buf.includes(13)) return buf;
  const out = [];
  for (let i = 0; i < buf.length; i++) {
    if (buf[i] === 13 && buf[i + 1] === 10) continue;
    out.push(buf[i]);
  }
  return Buffer.from(out);
};
const fingerprint = createHash('sha256');
for (const file of files) fingerprint.update(`${file}\0`).update(normalizeLf(readFileSync(resolve(root, file)))).update('\0');
const abi = Number(/^export const ENGINE_ABI = (\d+);$/m.exec(readFileSync(hostEngine, 'utf8'))?.[1]);
if (!abi) throw new Error(`${hostEngine}: no ENGINE_ABI`);

mkdirSync(out, { recursive: true });
writeFileSync(resolve(out, 'engine.js'), result.outputFiles[0].contents);
writeFileSync(resolve(out, 'manifest.json'), `${JSON.stringify({ abi, fingerprint: fingerprint.digest('hex'), files }, null, 2)}\n`);
