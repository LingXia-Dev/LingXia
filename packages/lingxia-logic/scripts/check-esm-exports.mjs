// Guards two packaging invariants:
// 1. Every exported JS subpath resolves to real ESM (the lxapp Logic bundler inlines
//    `import` targets verbatim, so any CommonJS syntax crashes module evaluation).
// 2. Every runtime value declared in `index.d.ts` and `testing.d.ts` is actually exported
//    by its runtime entry points (`index.js`, `index.node.js`, `testing.js`).
import { readFile } from 'node:fs/promises';
import { existsSync, readFileSync } from 'node:fs';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';
import ts from 'typescript';

const packageRoot = fileURLToPath(new URL('..', import.meta.url));
const manifest = JSON.parse(await readFile(join(packageRoot, 'package.json'), 'utf8'));

const CJS_MARKERS = [
  /\brequire\s*\(/,
  /\bmodule\.exports\b/,
  /\bexports\.[A-Za-z_$]/,
  /Object\.defineProperty\(exports\b/,
];

/** Node's module-format rule: extension first, then the nearest package scope. */
function moduleFormat(filePath) {
  if (filePath.endsWith('.mjs')) return 'module';
  if (filePath.endsWith('.cjs')) return 'commonjs';
  for (let dir = dirname(filePath); ; dir = dirname(dir)) {
    const candidate = join(dir, 'package.json');
    if (existsSync(candidate)) {
      const scope = JSON.parse(readFileSync(candidate, 'utf8'));
      return scope?.type === 'module' ? 'module' : 'commonjs';
    }
    const parent = dirname(dir);
    if (parent === dir) return 'commonjs';
  }
}

function declaredValueExports(dtsRelativePath) {
  const fullPath = resolve(packageRoot, dtsRelativePath);
  const program = ts.createProgram([fullPath], {
    noEmit: true,
    skipLibCheck: true,
    target: ts.ScriptTarget.ES2022,
    module: ts.ModuleKind.NodeNext,
    moduleResolution: ts.ModuleResolutionKind.NodeNext,
  });
  const checker = program.getTypeChecker();
  const sourceFile = program.getSourceFile(fullPath);
  const symbol = sourceFile && checker.getSymbolAtLocation(sourceFile);
  if (!symbol) return [];
  const names = [];
  for (const exp of checker.getExportsOfModule(symbol)) {
    const target = (exp.flags & ts.SymbolFlags.Alias) ? checker.getAliasedSymbol(exp) : exp;
    if (target.flags & ts.SymbolFlags.Value) names.push(exp.name);
  }
  return names.sort();
}

const failures = [];
for (const [subpath, entry] of Object.entries(manifest.exports)) {
  const targets = typeof entry === 'string'
    ? [entry]
    : [...new Set([entry?.import, entry?.node, entry?.default].filter(Boolean))];
  for (const target of targets) {
    if (!target.endsWith('.js')) continue;
    const filePath = resolve(packageRoot, target);
    if (!existsSync(filePath)) {
      failures.push(`${subpath}: ${target} does not exist (run npm run build)`);
      continue;
    }
    const format = moduleFormat(filePath);
    if (format !== 'module') {
      failures.push(`${subpath}: ${target} is resolved as CommonJS`);
    }
    const source = await readFile(filePath, 'utf8');
    const marker = CJS_MARKERS.find((pattern) => pattern.test(source));
    if (marker) {
      failures.push(`${subpath}: ${target} contains CommonJS syntax (${marker})`);
    }
  }
}

const PARITY_PAIRS = [
  ['index.d.ts', ['index.js', 'index.node.js']],
  ['testing.d.ts', ['testing.js']],
];

for (const [dtsFile, runtimeFiles] of PARITY_PAIRS) {
  const expected = declaredValueExports(dtsFile);
  for (const runtimeFile of runtimeFiles) {
    const mod = await import(pathToFileURL(resolve(packageRoot, runtimeFile)).href);
    const actual = new Set(Object.keys(mod));
    const missing = expected.filter((name) => !actual.has(name));
    if (missing.length > 0) {
      failures.push(`${runtimeFile} is missing value exports declared in ${dtsFile}: ${missing.join(', ')}`);
    }
  }
}

if (failures.length > 0) {
  console.error('ESM export check failed:');
  for (const failure of failures) console.error(`  - ${failure}`);
  process.exit(1);
}

console.log(`ESM export check passed for ${Object.keys(manifest.exports).length} subpaths (including value-export parity).`);
