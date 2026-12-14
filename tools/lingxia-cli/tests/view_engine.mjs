// Run with Node 22.12+ after cargo build -p lingxia-cli and `npm ci` in packages/:
// node tools/lingxia-cli/tests/view_engine.mjs <lingxia>
//
// The View compiler as users get it: @lingxia/view packed and installed into a fresh lxapp. The
// CLI builds with the engine the tarball ships; Node runs the tarball's compiler/ on the same
// pages and must report the same diagnostics; an engine older than its sources is refused.
import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';

const [cliArg] = process.argv.slice(2);
assert(cliArg, 'Expected the CLI path');
const cli = path.resolve(cliArg);
const repo = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '../../..');
const root = fs.mkdtempSync(path.join(os.tmpdir(), 'lingxia-view-engine-'));
const npm = process.platform === 'win32' ? 'npm.cmd' : 'npm';

function run(command, args, cwd, expectOk = true) {
  const result = spawnSync(command, args, { cwd, encoding: 'utf8', timeout: 600_000, shell: process.platform === 'win32' });
  assert.ifError(result.error);
  const output = result.stdout + result.stderr;
  if (expectOk) assert.equal(result.status, 0, `${command} ${args.join(' ')}\n${output}`);
  return { ok: result.status === 0, output, stdout: result.stdout };
}

// @lingxia/logic goes along packed too: the lxapp must not reach the registry for this line.
const tarballs = ['lingxia-logic', 'lingxia-view'].map(name => {
  // pack runs prepare, which rebuilds the engine; its log shares stdout with the JSON.
  const { stdout } = run(npm, ['pack', '--json', '--pack-destination', root], path.join(repo, 'packages', name));
  const [{ filename, files }] = JSON.parse(stdout.slice(stdout.lastIndexOf('\n[') + 1));
  if (name === 'lingxia-view') {
    for (const file of ['engine/engine.js', 'engine/manifest.json', 'compiler/host-engine.mjs']) {
      assert.ok(files.some(entry => entry.path === file), `the tarball lacks ${file}`);
    }
  }
  return path.join(root, filename);
});

const app = path.join(root, 'app');
const page = (name, body) => {
  fs.mkdirSync(path.join(app, 'pages', name), { recursive: true });
  fs.writeFileSync(path.join(app, 'pages', name, 'index.tsx'), body);
};
fs.mkdirSync(app);
fs.writeFileSync(path.join(app, 'package.json'), JSON.stringify({ name: 'engine-app', version: '1.0.0', private: true, type: 'module' }));
// The scaffold's root tsconfig, which the generated .lingxia configs extend.
fs.writeFileSync(path.join(app, 'tsconfig.json'), JSON.stringify({ files: [], references: [{ path: './.lingxia/tsconfig.view.json' }] }));
fs.writeFileSync(path.join(app, 'lxapp.json'), JSON.stringify({ appId: 'engine-app', appName: 'Engine', version: '1.0.0', minRuntime: '0.32.0', logic: false }));
page('home', `import { useLocal } from '@lingxia/view';
export function render() {
  const count = useLocal(0);
  return (
    <page className="p-6 gap-4">
      <text className="text-xl">Hello</text>
      <button onClick={() => count.set(count.value + 1)}>{String(count.value)}</button>
    </page>
  );
}
`);
run(npm, ['install', '--no-audit', '--no-fund', ...tarballs], app);
const pkg = path.join(app, 'node_modules/@lingxia/view');

const build = (expectOk = true) => run(cli, ['build', '--no-typecheck'], app, expectOk);
build();
assert.ok(fs.existsSync(path.join(app, 'dist/pages/home/index.js')), 'the CLI wrote no page module');

// Both hosts run one compiler: the same broken page draws the same diagnostics from each.
page('broken', `export function render() {
  return (
    <page className="p-6 skew-x-3 nope-unknown">
      <text foo="bar">Hi</text>
      <marquee>old</marquee>
    </page>
  );
}
`);
const codes = text => [...new Set(text.split('\n').map(line => /(pages\/broken\/index\.tsx:\d+:\d+: VIEW_\w+)/.exec(line.replaceAll('\\', '/'))?.[1]).filter(Boolean))].sort();
const fromCli = codes(build(false).output);
const node = await import(pathToFileURL(path.join(pkg, 'compiler/index.mjs')).href);
let nodeText = '';
const warn = console.warn;
console.warn = (...args) => { nodeText += `${args.join(' ')}\n`; };
try {
  await node.buildPages(app, ['pages/broken/index.tsx'], path.join(root, 'node-out'), {}, { messages: null, inputsRecord: path.join(root, 'node-inputs.json') });
  assert.fail('Node built the broken page');
} catch (error) {
  nodeText += String(error?.message ?? error);
} finally {
  console.warn = warn;
}
const fromNode = codes(nodeText);
assert.ok(fromCli.length >= 3, `the CLI reported too little:\n${fromCli.join('\n')}`);
assert.deepEqual(fromCli, fromNode, nodeText);
fs.rmSync(path.join(app, 'pages/broken'), { recursive: true });

// A package whose sources moved past its engine is refused, naming the fix.
fs.appendFileSync(path.join(pkg, 'compiler/text.mjs'), '\n// edited\n');
const stale = build(false);
assert.match(stale.output, /older than the package sources/);

fs.rmSync(root, { recursive: true, force: true });
console.log('View engine: packed, built by the CLI, matched by Node, stale engine refused');
