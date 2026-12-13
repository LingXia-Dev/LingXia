// What a consumer of the published package can import: declared values match the ESM
// exports, and the published runtime loads none of the package's devDependencies.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import ts from 'typescript';
import { readFileSync, readdirSync } from 'node:fs';
import { builtinModules } from 'node:module';
import { fileURLToPath } from 'node:url';

const here = path => fileURLToPath(new URL(path, import.meta.url));
const options = {
  strict: true, noEmit: true, skipLibCheck: true, target: ts.ScriptTarget.ES2022,
  module: ts.ModuleKind.NodeNext, moduleResolution: ts.ModuleResolutionKind.NodeNext,
};

/** The value exports a `.d.ts` entry declares, aliases resolved and type-only names left out. */
function declaredValues(entry) {
  const program = ts.createProgram([entry], options);
  const checker = program.getTypeChecker();
  const module = checker.getSymbolAtLocation(program.getSourceFile(entry));
  return checker.getExportsOfModule(module).filter(symbol => {
    const target = symbol.flags & ts.SymbolFlags.Alias ? checker.getAliasedSymbol(symbol) : symbol;
    if (symbol.flags & ts.SymbolFlags.Alias && symbol.declarations?.some(d => ts.isTypeOnlyImportOrExportDeclaration(d))) return false;
    return Boolean(target.flags & ts.SymbolFlags.Value);
  }).map(symbol => symbol.getName()).sort();
}

test('the root entry declares exactly the values its JavaScript exports', async () => {
  const runtime = Object.keys(await import('../src/index.js')).sort();
  const declared = declaredValues(here('../src/index.d.ts'));
  assert.deepEqual(declared.filter(name => !runtime.includes(name)), [], 'declared, but the ESM entry has no such export');
  assert.deepEqual(runtime.filter(name => !declared.includes(name)), [], 'exported at run time, but undeclared');
});

test("the contract's brand consts are not importable", () => {
  const consumer = here('./fixtures/surface-consumer.ts');
  const host = ts.createCompilerHost(options);
  const read = host.readFile;
  const names = ['actionErrors', 'pressed', 'channelAction', 'localCell', 'handleKind'];
  host.readFile = file => file === consumer ? `import { ${names.join(', ')} } from '../../src/index.js';\nexport { ${names.join(', ')} };\n` : read(file);
  host.fileExists = (exists => file => file === consumer || exists(file))(host.fileExists);
  const program = ts.createProgram([consumer], options, host);
  const missing = ts.getPreEmitDiagnostics(program, program.getSourceFile(consumer))
    .map(d => ts.flattenDiagnosticMessageText(d.messageText, '\n'));
  for (const name of names) assert.ok(missing.some(message => message.includes(`'${name}'`)), `${name} imports:\n${missing.join('\n')}`);
});

test('the published runtime imports only declared dependencies', () => {
  const manifest = JSON.parse(readFileSync(here('../package.json'), 'utf8'));
  const allowed = new Set([manifest.name, ...Object.keys(manifest.dependencies ?? {}), ...Object.keys(manifest.peerDependencies ?? {})]);
  const builtins = new Set(builtinModules);
  const offenders = [];
  const walk = dir => {
    for (const entry of readdirSync(dir, { withFileTypes: true })) {
      const path = `${dir}/${entry.name}`;
      if (entry.isDirectory()) walk(path);
      else if (/\.m?js$/.test(entry.name)) {
        const text = readFileSync(path, 'utf8');
        for (const match of text.matchAll(/(?:^|[\s;])(?:import|export)\s[^'"]*?from\s*['"]([^'"]+)['"]|import\(\s*['"]([^'"]+)['"]\s*\)/gm)) {
          const specifier = match[1] ?? match[2];
          if (!specifier || specifier.startsWith('.') || specifier.startsWith('node:') || builtins.has(specifier)) continue;
          const name = specifier.startsWith('@') ? specifier.split('/').slice(0, 2).join('/') : specifier.split('/')[0];
          if (!allowed.has(name)) offenders.push(`${path.slice(here('..').length)}: ${specifier}`);
        }
      }
    }
  };
  for (const dir of manifest.files.filter(file => file.endsWith('/'))) walk(here(`../${dir.slice(0, -1)}`));
  assert.deepEqual(offenders, []);
});
