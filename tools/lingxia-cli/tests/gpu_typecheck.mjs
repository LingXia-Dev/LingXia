// Run after cargo build -p lingxia-cli and building packages/:
// node tools/lingxia-cli/tests/gpu_typecheck.mjs <lingxia> [<lxapp> ...]
// Scaffolds a GPU lxapp and checks its type-check wiring and `lingxia check` / `build` reporting;
// each extra <lxapp> gets the missing-projects check.
import assert from 'node:assert/strict';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { spawnSync } from 'node:child_process';
import { fileURLToPath } from 'node:url';

const [cliArg, ...lxapps] = process.argv.slice(2);
assert(cliArg, 'Expected the lingxia binary');
const cli = path.resolve(cliArg);
const repo = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '../../..');
const packages = path.join(repo, 'packages');
const tsc = path.join(packages, 'node_modules/typescript/bin/tsc');
const root = fs.mkdtempSync(path.join(os.tmpdir(), 'lingxia-gpu-typecheck-'));
const env = { ...process.env, HOME: path.join(root, 'home'), USERPROFILE: path.join(root, 'home') };
fs.mkdirSync(env.HOME);

function run(command, args, cwd) {
  const result = spawnSync(command, args, { cwd, env, encoding: 'utf8', timeout: 180_000 });
  assert.ifError(result.error);
  return { status: result.status, output: result.stdout + result.stderr };
}

function ok(command, args, cwd) {
  const result = run(command, args, cwd);
  assert.equal(result.status, 0, `${command} ${args.join(' ')}\n${result.output}`);
  return result.output;
}

const status = dir => ok('git', ['status', '--porcelain', '--untracked-files=all', '--', '.'], dir);

// Before `lingxia gen types`, `tsc -b` fails, names the generated project, and writes nothing beside the sources.
function missingProjects(dir) {
  const generated = path.join(dir, '.lingxia');
  const aside = path.join(root, `lingxia-${path.basename(dir)}-${Date.now()}`);
  const before = status(dir);
  const hadBase = fs.existsSync(generated);
  if (hadBase) fs.renameSync(generated, aside);
  try {
    const result = run(process.execPath, [tsc, '-b'], dir);
    assert.notEqual(result.status, 0, result.output);
    assert.match(result.output.split('\n').slice(0, 4).join('\n'), /\.lingxia[\\/]tsconfig\.(logic|view|tests)\.json/, result.output);
    assert.equal(status(dir), before, `tsc -b wrote files without the projects:\n${result.output}`);
  } finally {
    fs.rmSync(generated, { recursive: true, force: true });
    if (hadBase) fs.renameSync(aside, generated);
  }
}

const work = path.join(root, 'work');
fs.mkdirSync(work);
ok(cli, ['new', 'demo', '-t', 'lxapp', '-y'], work);
const app = path.join(work, 'demo');
const modules = path.join(app, 'node_modules');
fs.mkdirSync(path.join(modules, '@lingxia'), { recursive: true });
for (const name of ['view', 'logic', 'types', 'test']) {
  fs.symlinkSync(path.join(packages, `lingxia-${name}`), path.join(modules, '@lingxia', name), 'dir');
}
// The starter page is built from Liuli.
fs.mkdirSync(path.join(modules, '@liulidesign'));
fs.symlinkSync(path.join(packages, 'liuli/core'), path.join(modules, '@liulidesign/core'), 'dir');
fs.symlinkSync(path.join(packages, 'node_modules/typescript'), path.join(modules, 'typescript'), 'dir');
// The workspace has no @types/node for the scaffold's Logic tests; stand in for the two modules they import.
fs.mkdirSync(path.join(modules, '@types/node'), { recursive: true });
fs.writeFileSync(path.join(modules, '@types/node/index.d.ts'), [
  "declare module 'node:assert/strict' { const assert: { equal(actual: unknown, expected: unknown, message?: string): void }; export default assert; }",
  "declare module 'node:test' { export function test(name: string, fn: () => unknown): Promise<void>; }",
  '',
].join('\n'));
if (!fs.existsSync(path.join(app, '.git'))) {
  ok('git', ['init', '-q'], app);
}
ok('git', ['add', '-A'], app);
ok('git', ['-c', 'user.name=t', '-c', 'user.email=t@t', 'commit', '-q', '--allow-empty', '-m', 'scaffold'], app);

missingProjects(app);

ok(cli, ['gen', 'types'], app);
ok(process.execPath, [tsc, '-b'], app);

// The View program is a worker scope: lib.webworker types its globals, with no DOM and no Logic
// globals; a worker global View lacks is the build's VIEW_GLOBAL.
const view = path.join(app, 'pages/home/index.tsx');
const source = fs.readFileSync(view, 'utf8');
fs.writeFileSync(view, `${source}\nexport const frame = () => requestAnimationFrame(time => performance.now() - time + Number(!!navigator.gpu));\n`);
try {
  ok(process.execPath, [tsc, '-b'], app);
} finally {
  fs.writeFileSync(view, source);
}
fs.writeFileSync(view, `${source}\nexport const leak = () => new WebSocket(String(lx.ui.toast({ title: String(document) })));\n`);
try {
  const result = run(process.execPath, [tsc, '-b'], app);
  assert.notEqual(result.status, 0, result.output);
  assert.doesNotMatch(result.output, /Cannot find name 'WebSocket'/, result.output);
  assert.match(result.output, /index\.tsx.*Cannot find name 'lx'/, result.output);
  assert.match(result.output, /index\.tsx.*Cannot find name 'document'/, result.output);
  const check = run(cli, ['check'], app);
  assert.notEqual(check.status, 0, check.output);
  assert.match(check.output, /pages\/home\/index\.tsx:\d+:\d+: VIEW_GLOBAL: View has no WebSocket; /, check.output);
} finally {
  fs.writeFileSync(view, source);
}

// `check` and `build` list a View type error, a Logic type error and a View refusal in one run.
assert.match(ok(cli, ['check'], app), /no problems/);
const logic = path.join(app, 'pages/home/index.ts');
const logicSource = fs.readFileSync(logic, 'utf8');
fs.writeFileSync(view, `${source}\nconst viewWrong: number = 'view';\nvoid viewWrong;\nexport const tap = () => lx.ui.toast({ title: 'x' });\n`);
fs.writeFileSync(logic, `${logicSource}\nconst logicWrong: number = 'logic';\nvoid logicWrong;\n`);
try {
  const all = [/pages\/home\/index\.tsx:\d+:\d+: TS2322: Type 'string' is not assignable to type 'number'/,
    /pages\/home\/index\.ts:\d+:\d+: TS2322: Type 'string' is not assignable to type 'number'/,
    /pages\/home\/index\.tsx:\d+:\d+: VIEW_LX: lx is Logic-only/];
  for (const args of [['check'], ['build']]) {
    const result = run(cli, args, app);
    assert.notEqual(result.status, 0, result.output);
    for (const pattern of all) assert.match(result.output, pattern, `lingxia ${args[0]}\n${result.output}`);
    assert.doesNotMatch(result.output, /Cannot find name 'lx'/, `the View has said it\n${result.output}`);
  }
  const skipped = run(cli, ['build', '--no-typecheck'], app);
  assert.notEqual(skipped.status, 0, skipped.output);
  assert.match(skipped.output, /VIEW_LX/, skipped.output);
  assert.doesNotMatch(skipped.output, /TS2322/, skipped.output);
} finally {
  fs.writeFileSync(view, source);
  fs.writeFileSync(logic, logicSource);
}

// What TypeScript lets through is refused all the same, with or without its check: a prop the
// installed component does not declare, and a file no type-check reads.
const refusals = [['check'], ['build'], ['build', '--no-typecheck'], ['build', '--release']];
function refused(pattern, what) {
  for (const args of refusals) {
    const result = run(cli, args, app);
    assert.notEqual(result.status, 0, `lingxia ${args.join(' ')} takes ${what}\n${result.output}`);
    assert.match(result.output, pattern, `lingxia ${args.join(' ')}\n${result.output}`);
  }
}
fs.writeFileSync(view, `import { Button as Save } from '@liulidesign/core/Button';\n${source}\nexport const Toolbar = () => <Save label="Save" aria-label="Save" onClick={() => {}} />;\n`);
try {
  refused(/pages\/home\/index\.tsx:\d+:\d+: VIEW_PROP: aria-label is not a property of <Save>; did you mean label\?/, 'a prop Button does not declare');
  // A mistake TypeScript finds too is told once, in the View's words.
  fs.writeFileSync(view, `import { Button as Save } from '@liulidesign/core/Button';\n${source}\nexport const Toolbar = () => <Save label="Save" varient="primary" onClick={() => {}} />;\n`);
  const { output } = run(cli, ['check'], app);
  assert.match(output, /VIEW_PROP: varient is not a property of <Save>; did you mean variant\?/, output);
  assert.equal(output.match(/varient/g).length, 1, output);
} finally {
  fs.writeFileSync(view, source);
}
fs.renameSync(logic, logic.replace(/\.ts$/, '.js'));
try {
  refused(/pages\/home\/index\.js: JavaScript is not type-checked; rename it to index\.ts/, 'JavaScript Logic');
} finally {
  fs.renameSync(logic.replace(/\.ts$/, '.js'), logic);
}

// What only a release build refuses, `check` refuses too.
const stray = path.join(app, 'public/notes.ts');
fs.mkdirSync(path.dirname(stray), { recursive: true });
fs.writeFileSync(stray, 'export const notes = 1;\n');
try {
  for (const args of [['check'], ['build', '--release']]) {
    const result = run(cli, args, app);
    assert.notEqual(result.status, 0, `lingxia ${args.join(' ')} takes a source file under public/\n${result.output}`);
    assert.match(result.output, /notes\.ts: source files are not allowed in release/, result.output);
  }
} finally {
  fs.rmSync(stray);
}

// An installed Liuli built for another View line; `doctor` says the same.
const liuli = path.join(modules, '@liulidesign/core');
fs.renameSync(liuli, `${liuli}-linked`);
fs.mkdirSync(liuli);
fs.writeFileSync(path.join(liuli, 'package.json'), JSON.stringify({ name: '@liulidesign/core', version: '0.0.1', peerDependencies: { '@lingxia/view': '>=0.1.0 <0.2.0' } }));
// The View is a link here, and a link is held to no range.
const linkedView = path.join(modules, '@lingxia/view');
const viewPackage = JSON.parse(fs.readFileSync(path.join(linkedView, 'package.json'), 'utf8'));
fs.renameSync(linkedView, `${linkedView}-linked`);
fs.cpSync(path.join(packages, 'lingxia-view'), linkedView, { recursive: true, filter: file => !/lingxia-view\/(node_modules|tests)(\/|$)/.test(file.replaceAll('\\', '/')) });
try {
  const problem = new RegExp(`@lingxia/view ${viewPackage.version.replaceAll('.', '\\.')} is installed, but @liulidesign/core 0\\.0\\.1 needs >=0\\.1\\.0 <0\\.2\\.0\\. Run there: npm install @liulidesign/core@`);
  refused(problem, 'Liuli built for another View');
  assert.match(run(cli, ['doctor', '--project'], app).output, problem);
} finally {
  fs.rmSync(liuli, { recursive: true });
  fs.renameSync(`${liuli}-linked`, liuli);
  fs.rmSync(linkedView, { recursive: true });
  fs.renameSync(`${linkedView}-linked`, linkedView);
}

// The type-check writes nothing outside `.lingxia/`, whatever the tsconfig: a dev session's watcher
// would take any other write as an edit and check again, forever.
function tree(dir, base = dir, seen = new Map()) {
  for (const entry of fs.readdirSync(dir, { withFileTypes: true })) {
    if (['.lingxia', 'node_modules', '.git'].includes(entry.name)) continue;
    const file = path.join(dir, entry.name);
    if (entry.isDirectory()) tree(file, base, seen);
    else seen.set(path.relative(base, file), fs.statSync(file).mtimeMs);
  }
  return seen;
}
const rootConfig = path.join(app, 'tsconfig.json');
const solution = fs.readFileSync(rootConfig, 'utf8');
// Emit options in the root are the projects' own and stay ignored; `tsc -b` alone would otherwise write beside the sources.
fs.writeFileSync(rootConfig, JSON.stringify({
  ...JSON.parse(solution),
  compilerOptions: { noEmit: false, outDir: 'out', declaration: true, noUncheckedIndexedAccess: true },
}));
try {
  for (const config of [rootConfig, null]) {
    if (config === null) fs.writeFileSync(rootConfig, solution);
    const before = tree(app);
    assert.match(ok(cli, ['check'], app), /no problems/);
    const after = tree(app);
    assert.deepEqual(after, before, 'the check wrote outside .lingxia/');
    ok(cli, ['check'], app);
    assert.deepEqual(tree(app), after, 'a second check changed a file outside .lingxia/');
  }
} finally {
  fs.writeFileSync(rootConfig, solution);
}

// Both sides type-check and build sources from outside the project, linked under shared/ (a
// source-distributed package) or path-mapped from the root `tsconfig.json` (as the Liuli gallery
// maps `@lingxia/view`). A root `paths` alias also reaches the Logic bundle.
const shared = path.join(work, 'shared');
fs.mkdirSync(shared);
fs.writeFileSync(path.join(shared, 'format.ts'), 'export type Label = string;\nexport const label = (n: number): Label => `#${n}`;\n');
fs.mkdirSync(path.join(app, 'shared'), { recursive: true });
const linked = path.join(app, 'shared', 'linked');
fs.symlinkSync(shared, linked, 'dir');
const own = path.join(app, 'logic');
fs.mkdirSync(own, { recursive: true });
fs.writeFileSync(path.join(own, 'count.ts'), 'export const count = (n: number) => n + 1;\n');
fs.writeFileSync(rootConfig, JSON.stringify({
  ...JSON.parse(solution),
  compilerOptions: { paths: { '@shared/*': ['../shared/*'], '@own/*': ['./logic/*'] } },
}));
fs.writeFileSync(view, `import { label as linkedLabel } from '../../shared/linked/format';\nimport { label as aliasedLabel, type Label } from '@shared/format';\n${source}\nexport const labels: Label[] = [linkedLabel(1), aliasedLabel(2)];\n`);
fs.writeFileSync(logic, `import { count } from '@own/count';\nimport { label as linkedLogic } from '../../shared/linked/format';\n${logicSource}\nexport const counted = count(1) + linkedLogic(1);\n`);
try {
  assert.match(ok(cli, ['check'], app), /no problems/);
  ok(cli, ['build', '--release'], app);
  // Logic type-checks only the lxapp's own sources; an alias out of it is named with the fix.
  fs.writeFileSync(logic, `import { label } from '@shared/format';\n${logicSource}\nexport const outside = label(1);\n`);
  const outside = run(cli, ['check'], app);
  assert.notEqual(outside.status, 0, outside.output);
  assert.match(outside.output, /pages\/home\/index\.ts:1:\d+: \S*shared\/format\.ts is outside the lxapp, and Logic type-checks only the lxapp's own sources; link its directory under logic\/ or shared\//, outside.output);
  assert.doesNotMatch(outside.output, /TS6059|TS6307/, outside.output);
  // A module of the lxapp's own outside logic/ and shared/ is named with where it belongs.
  fs.mkdirSync(path.join(app, 'utils'), { recursive: true });
  fs.writeFileSync(path.join(app, 'utils', 'sum.ts'), 'export const sum = (a: number, b: number) => a + b;\n');
  fs.writeFileSync(logic, `import { sum } from '../../utils/sum';\n${logicSource}\nexport const total = sum(1, 2);\n`);
  const unowned = run(cli, ['check'], app);
  assert.notEqual(unowned.status, 0, unowned.output);
  assert.match(unowned.output, /pages\/home\/index\.ts:1:\d+: utils\/sum\.ts is not in logic\/ or shared\/, the directories Logic type-checks; move it there/, unowned.output);
} finally {
  fs.writeFileSync(rootConfig, solution);
  fs.writeFileSync(view, source);
  fs.writeFileSync(logic, logicSource);
  fs.rmSync(linked);
  fs.rmSync(own, { recursive: true, force: true });
  fs.rmSync(path.join(app, 'utils'), { recursive: true, force: true });
}

// Each side imports only its own directory and shared/: a View that reaches into logic/ is named.
fs.mkdirSync(own, { recursive: true });
fs.writeFileSync(path.join(own, 'secret.ts'), 'export type Secret = string;\n');
fs.writeFileSync(view, `import type { Secret } from '../../logic/secret';\n${source}\nexport type Leak = Secret;\n`);
try {
  const crossed = run(cli, ['check'], app);
  assert.notEqual(crossed.status, 0, crossed.output);
  assert.match(crossed.output, /pages\/home\/index\.tsx:1:\d+: `\.\.\/\.\.\/logic\/secret` is only available in Logic/, crossed.output);
} finally {
  fs.writeFileSync(view, source);
  fs.rmSync(own, { recursive: true, force: true });
}

// Composed actions are read from their type: a spread and a helper's return build with every name
// and kind; a name only known at run time is refused with the fix.
function catalog() {
  const found = [];
  const walk = dir => {
    for (const entry of fs.readdirSync(dir, { withFileTypes: true })) {
      if (['node_modules', '.git', '.lingxia'].includes(entry.name)) continue;
      const file = path.join(dir, entry.name);
      if (entry.isDirectory()) walk(file);
      else if (file.endsWith('.js')) {
        // A release bundle is minified: bare keys and template-literal strings, so read it as JS.
        const match = fs.readFileSync(file, 'utf8').match(/"?__names"?:\[[^\]]*\],"?__modes"?:\{[^}]*\}/);
        if (match) found.push(new Function(`return {${match[0]}}`)());
      }
    }
  };
  walk(app);
  assert.equal(found.length, 1, `one built page catalog, found ${found.length}`);
  return found[0];
}
const helper = path.join(app, 'pages/home/shared.ts');
fs.writeFileSync(helper, `export function shared() {
  return {
    async *greet({ name }: { name: string }) { yield name; },
    reset() {},
  };
}
export const key: string = 'reset';
`);
const composed = [
  ['spread', `import { definePage } from '@lingxia/logic';\nimport { shared } from './shared';\nexport default definePage({ data: { greetCount: 0 }, actions: () => ({ ...shared(), async own() { return 1; } }) });\n`,
    { __names: ['greet', 'reset', 'own'], __modes: { greet: 'stream', reset: 'call', own: 'call' } }],
  ['helper', `import { definePage } from '@lingxia/logic';\nimport { shared } from './shared';\nexport default definePage({ data: { greetCount: 0 }, actions: () => shared() });\n`,
    { __names: ['greet', 'reset'], __modes: { greet: 'stream', reset: 'call' } }],
];
try {
  for (const [name, text, expected] of composed) {
    fs.writeFileSync(logic, text);
    ok(cli, ['build', '--release'], app);
    const built = catalog();
    assert.deepEqual([...built.__names].sort(), [...expected.__names].sort(), name);
    assert.deepEqual(built.__modes, expected.__modes, name);
  }
  fs.writeFileSync(logic, `import { definePage } from '@lingxia/logic';\nimport { key } from './shared';\nexport default definePage({ data: { greetCount: 0 }, actions: { [key]() {} } });\n`);
  const refused = run(cli, ['build', '--release', '--no-typecheck'], app);
  assert.notEqual(refused.status, 0, refused.output);
  assert.match(refused.output, /pages\/home\/index: actions must be statically known: write them in the object, or type the helper's return/, refused.output);
} finally {
  fs.writeFileSync(logic, logicSource);
  fs.rmSync(helper, { force: true });
}

// A Logic action typed by a native DTO keeps that type in the View: a wrong argument fails `check`.
const crateManifest = path.join(app, 'Cargo.toml');
const crateSrc = path.join(app, 'src');
try {
  fs.writeFileSync(crateManifest, '[package]\nname = "demo-native"\nversion = "0.1.0"\nedition = "2024"\n');
  fs.mkdirSync(crateSrc);
  fs.writeFileSync(path.join(crateSrc, 'lib.rs'), `#[derive(serde::Deserialize)]
pub struct Rename { pub title: String }

#[lingxia::native("notes.rename")]
pub fn rename(input: Rename) -> lingxia::Result<String> { Ok(input.title) }
`);
  fs.writeFileSync(logic, `import type { Rename } from '@lingxia/native';\n${logicSource.replace('reset() {', 'async rename(input: Rename) { return input.title; },\n    reset() {')}`);
  const call = arg => `${source}\nexport const rename = ({ actions }: View) => actions.rename(${arg});\n`;
  fs.writeFileSync(view, call(`{ title: 'note' }`));
  assert.match(ok(cli, ['check'], app), /no problems/);
  fs.writeFileSync(view, call('{ title: 42 }'));
  const wrong = run(cli, ['check'], app);
  assert.notEqual(wrong.status, 0, wrong.output);
  assert.match(wrong.output, /pages\/home\/index\.tsx:\d+:\d+: TS2322: Type 'number' is not assignable to type 'string'/, wrong.output);
} finally {
  fs.writeFileSync(view, source);
  fs.writeFileSync(logic, logicSource);
  fs.rmSync(crateManifest, { force: true });
  fs.rmSync(crateSrc, { recursive: true, force: true });
  ok(cli, ['gen', 'types'], app);
}

// A tsconfig.json that skips the generated projects is told the file to write. The View project
// references the Logic one, so naming it alone reaches both.
try {
  fs.writeFileSync(rootConfig, '{ "files": [] }');
  refused(/tsconfig\.json: this lxapp is type-checked through the projects LingXia generates; keep your `compilerOptions` and make the rest of the file:\n\{\n  "files": \[\],/, 'a tsconfig.json without the generated projects');
  fs.writeFileSync(rootConfig, '{ "files": [], "references": [{ "path": "./.lingxia/tsconfig.view.json" }] }');
  assert.match(ok(cli, ['check'], app), /no problems/);
  fs.writeFileSync(logic, `${logicSource}\nconst logicWrong: number = 'logic';\nvoid logicWrong;\n`);
  const wrong = run(cli, ['check'], app);
  assert.notEqual(wrong.status, 0, wrong.output);
  assert.match(wrong.output, /pages\/home\/index\.ts:\d+:\d+: TS2322/, wrong.output);
} finally {
  fs.writeFileSync(rootConfig, solution);
  fs.writeFileSync(logic, logicSource);
}

// A TypeScript outside the supported range is refused with the fix, never driven half-way.
const realTypescript = path.join(modules, 'typescript');
fs.renameSync(realTypescript, `${realTypescript}.real`);
try {
  fs.mkdirSync(path.join(realTypescript, 'bin'), { recursive: true });
  fs.writeFileSync(path.join(realTypescript, 'package.json'), JSON.stringify({ name: 'typescript', version: '7.0.2' }));
  fs.writeFileSync(path.join(realTypescript, 'bin/tsc'), '#!/usr/bin/env node\nprocess.exit(0);\n');
  const refused = run(cli, ['check'], app);
  assert.notEqual(refused.status, 0, refused.output);
  assert.match(refused.output, /TypeScript 7\.0\.2 is installed here; LingXia supports \^5\.9\.3: run `npm i -D typescript@\^5\.9\.3`/, refused.output);
} finally {
  fs.rmSync(realTypescript, { recursive: true, force: true });
  fs.renameSync(`${realTypescript}.real`, realTypescript);
}

// An lxapp inside a Cargo package calls its routes through a client named as serde puts them on
// the wire: renaming a Rust DTO field fails the check at the page that reads the old name.
const crate = path.join(work, 'Cargo.toml');
const routes = path.join(work, 'src/lib.rs');
const route = field => `#[derive(serde::Serialize)]\n#[serde(rename_all = "camelCase")]\npub struct Item {\n    ${field}: String,\n}\n\n#[lingxia::native("demo.item")]\npub fn item() -> lingxia::Result<Item> {\n    todo!()\n}\n`;
fs.writeFileSync(crate, '[package]\nname = "demo-native"\nversion = "0.1.0"\n');
fs.mkdirSync(path.dirname(routes));
fs.writeFileSync(routes, route('display_name'));
fs.writeFileSync(logic, `import type { PageNative } from '@lingxia/logic/page';\n${logicSource}\nexport const shown = async (native: PageNative): Promise<string> => (await native.demo.item()).displayName;\n`);
try {
  assert.match(ok(cli, ['check'], app), /no problems/);
  assert.match(fs.readFileSync(path.join(app, '.lingxia/native.logic.ts'), 'utf8'), /displayName: string;/);
  fs.writeFileSync(routes, route('title'));
  const renamed = run(cli, ['check'], app);
  assert.notEqual(renamed.status, 0, renamed.output);
  assert.match(renamed.output, /pages\/home\/index\.ts:\d+:\d+: TS2339: Property 'displayName' does not exist/, renamed.output);
} finally {
  fs.writeFileSync(logic, logicSource);
  fs.rmSync(crate);
  fs.rmSync(path.dirname(routes), { recursive: true, force: true });
}
// Outside any crate, the stale client is cleared.
ok(cli, ['gen', 'types'], app);
assert(!fs.existsSync(path.join(app, '.lingxia/native.logic.ts')), 'a client without a crate must be removed');

for (const dir of lxapps) missingProjects(path.resolve(dir));

fs.rmSync(root, { recursive: true, force: true });
console.log(`GPU type-check wiring: scaffold and ${lxapps.length} lxapp(s) pass`);
