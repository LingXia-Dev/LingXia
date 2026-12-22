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
// The CLI's own line, which it always builds for.
const minRuntime = /\d+\.\d+\.\d+/.exec(spawnSync(cli, ['--version'], { encoding: 'utf8' }).stdout ?? '')?.[0];
assert(minRuntime, 'The CLI reports no version');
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
fs.writeFileSync(path.join(app, 'lxapp.json'), JSON.stringify({ appId: 'engine-app', appName: 'Engine', version: '1.0.0', minRuntime, logic: false }));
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
// In a child: the compiler loads native bindings from the temp app, and Windows keeps a loaded
// one locked until its process exits, so the cleanup below could not remove it.
const nodeBuild = path.join(root, 'node-build.mjs');
fs.writeFileSync(nodeBuild, `
const node = await import(${JSON.stringify(pathToFileURL(path.join(pkg, 'compiler/index.mjs')).href)});
try {
  await node.buildPages(${JSON.stringify(app)}, ['pages/broken/index.tsx'], ${JSON.stringify(path.join(root, 'node-out'))}, {}, { messages: null, inputsRecord: ${JSON.stringify(path.join(root, 'node-inputs.json'))} });
  console.log('BUILT');
} catch (error) {
  console.error(String(error?.message ?? error));
}
`);
const nodeRun = spawnSync(process.execPath, [nodeBuild], { cwd: app, encoding: 'utf8', timeout: 600_000 });
const nodeText = `${nodeRun.stdout}\n${nodeRun.stderr}`;
assert.doesNotMatch(nodeRun.stdout, /BUILT/, 'Node built the broken page');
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
