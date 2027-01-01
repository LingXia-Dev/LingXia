// Compiles every `ts` and `tsx` sample of README.md and docs/ against this package, as one app would hold them.
// Run: node scripts/readme-check.mjs
import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import ts from 'typescript';
import { packageFolder as root, samples } from './samples.mjs';

const app = join(root, 'readme-app');

/** What the samples take from Node, whose types this package does not install. */
const NODE = `declare module 'node:test' { export function test(name: string, run: () => unknown): void }
declare module 'node:assert/strict' {
  function ok(value: unknown): asserts value;
  const assert: { ok: typeof ok; equal(actual: unknown, expected: unknown): void; deepEqual(actual: unknown, expected: unknown): void };
  export default assert;
}`;

const problems = [];
/** By file name, its text and where that stands. */
const files = new Map([[join(app, 'node.d.ts'), { code: NODE, page: 'scripts/readme-check.mjs', line: 0 }]]);
for (const sample of samples) {
  const name = join(app, sample.path);
  if (files.has(name)) problems.push(`${sample.page}:${sample.line} ${sample.path} is on another page too.`);
  files.set(name, sample);
}

const config = ts.parseJsonConfigFileContent(ts.readConfigFile(join(root, 'tsconfig.json'), ts.sys.readFile).config, ts.sys, root);
const { exports } = JSON.parse(readFileSync(join(root, 'package.json'), 'utf8'));
const own = Object.entries(exports).flatMap(([name, target]) => (/\.tsx?$/.test(target) ? [[`@liulidesign/huaping${name.slice(1)}`, [join(root, target)]]] : []));
// An app has the web's `fetch` and `console`.
const options = { ...config.options, lib: ['lib.es2022.d.ts', 'lib.dom.d.ts', 'lib.dom.iterable.d.ts'], paths: { ...config.options.paths, ...Object.fromEntries(own) } };

const host = ts.createCompilerHost(options);
const { fileExists, readFile, directoryExists } = host;
host.fileExists = name => files.has(name) || fileExists(name);
host.readFile = name => files.get(name)?.code ?? readFile(name);
host.directoryExists = name => name.startsWith(app) || directoryExists(name);

const program = ts.createProgram([...files.keys(), ...config.fileNames.filter(name => name.endsWith('.d.ts'))], options, host);
for (const [name, { page, line }] of files) {
  const source = program.getSourceFile(name);
  for (const { start = 0, messageText } of [...program.getSyntacticDiagnostics(source), ...program.getSemanticDiagnostics(source)]) {
    problems.push(`${page}:${line + source.getLineAndCharacterOfPosition(start).line + 1} ${ts.flattenDiagnosticMessageText(messageText, '\n  ')}`);
  }
}
for (const problem of problems) console.error(problem);
if (problems.length > 0) process.exit(1);
console.log(`README.md and docs/: ${samples.length} samples compile.`);
