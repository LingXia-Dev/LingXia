// Run after cargo build -p lingxia-cli and building packages/:
// node tools/lingxia-cli/tests/npm_registry.mjs <lingxia>
// Projects as a developer has them: the ranges `new` and `upgrade` write, and the commands the errors
// print, resolved by npm. A temporary registry adds the versions this checkout would publish to npm's.
import assert from 'node:assert/strict';
import { execFile } from 'node:child_process';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { localRegistry } from '../../../scripts/automation/local-registry.mjs';

const [cliArg] = process.argv.slice(2);
assert(cliArg, 'Expected the lingxia binary');
const cli = path.resolve(cliArg);
const repo = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '../../..');
const root = fs.mkdtempSync(path.join(os.tmpdir(), 'lingxia-registry-'));
const home = path.join(root, 'home');
fs.mkdirSync(home);
const WINDOWS = process.platform === 'win32';
const npm = WINDOWS ? 'npm.cmd' : 'npm';
const NPMJS = 'https://registry.npmjs.org';
const tarball = version =>
  `https://github.com/LingXia-Dev/LingXia/releases/download/lingxia-sdk-v${version}/lingxia-view-${version}.tgz`;

let registry;
let extraPath = '';
// The registry answers from this process, so nothing here may block it.
function run(command, args, cwd, { ok = true, shell = WINDOWS && command === npm } = {}) {
  const env = {
    ...process.env, ...registry?.env, HOME: home, USERPROFILE: home, LINGXIA_HOME: path.join(home, '.lingxia'),
    npm_config_cache: path.join(root, 'cache'), ...(extraPath && { npm_config_store_dir: path.join(root, 'store') }), npm_config_audit: 'false', npm_config_fund: 'false',
    PATH: `${extraPath}${path.dirname(cli)}${path.delimiter}${process.env.PATH}`,
  };
  return new Promise((done, fail) => {
    execFile(command, args, { cwd, env, shell, encoding: 'utf8', timeout: 600_000, maxBuffer: 1 << 26 }, (error, stdout, stderr) => {
      const output = stdout + stderr;
      if (!error === ok) done(output);
      else fail(new Error(`${path.basename(command)} ${args.join(' ')} in ${cwd} ${ok ? 'failed' : 'passed'}\n${output}`));
    });
  });
}

const read = file => JSON.parse(fs.readFileSync(file, 'utf8'));
const write = (file, text) => {
  fs.mkdirSync(path.dirname(file), { recursive: true });
  fs.writeFileSync(file, typeof text === 'string' ? text : `${JSON.stringify(text, null, 2)}\n`);
};

const source = file => fs.readFileSync(path.join(repo, file), 'utf8');
const version = /\d+\.\d+\.\d+/.exec(await run(cli, ['--version'], root))[0];
const sdk = /^sdk-version = "(.+)"$/m.exec(source('tools/lingxia-cli/Cargo.toml'))[1];
const line = sdk.split('.').slice(0, 2).join('.');
/** npm has no line 0.41 of the View. */
const viewSpec = of => (of === '0.41' ? tarball(line === '0.41' ? sdk : '0.41.0') : `~${of}.0`);

// What a project of each line names. The CLI's own table says which Liuli belongs to a line; 0.40 is
// the line before its first row.
const LINES = { '0.40': '~0.1.0' };
const table = /const LIULI_LINES: [^=]+= &\[(.+?)\];/s.exec(source('crates/lingxia-control-protocol/src/dev_session/compat.rs'))[1];
for (const [, major, minor, liuliMajor, liuliMinor] of table.matchAll(/\(\((\d+), (\d+)\), \((\d+), (\d+)\)\)/g)) {
  LINES[`${major}.${minor}`] = `~${liuliMajor}.${liuliMinor}.0`;
}
assert.ok(LINES[line], `LIULI_LINES has no ${line}`);
const previous = Object.keys(LINES)[Object.keys(LINES).indexOf(line) - 1];

/** A GPU lxapp with Liuli whose packages are of `installed` and whose minRuntime is of `target`. */
async function project(name, installed, target) {
  const dir = path.join(root, name);
  write(path.join(dir, 'package.json'), {
    name, version: '1.0.0', private: true, type: 'module',
    dependencies: { '@lingxia/view': viewSpec(installed), '@lingxia/logic': `~${installed}.0`, '@liulidesign/core': LINES[installed] },
    devDependencies: { '@lingxia/test': `~${installed}.0`, typescript: '5.9.3' },
  });
  write(path.join(dir, 'lxapp.json'), { appId: name, appName: name, version: '1.0.0', minRuntime: `${target}.0`, logic: false });
  write(path.join(dir, 'tsconfig.json'), { files: [], references: [{ path: './.lingxia/tsconfig.view.json' }] });
  write(path.join(dir, 'pages/home/index.tsx'), `import { useLocal } from '@lingxia/view';
import { Button } from '@liulidesign/core/Button';
export function render() {
  const count = useLocal(0);
  return <page className="p-4"><Button label={String(count.value)} onClick={() => count.set(count.value + 1)} /></page>;
}
`);
  return dir;
}

async function builds(dir) {
  await run(cli, ['check'], dir);
  await run(cli, ['build', '--release', '--progress', 'plain'], dir);
  assert.ok(fs.existsSync(path.join(dir, 'dist/pages/home/index.js')), `${dir}: no page was built`);
}

/** Runs the command an error ends with, as a developer pastes it. */
async function repair(output, dir) {
  const command = /[Rr]un there: ((?:npm install|pnpm add) .+?)(?:\. To require .*)?$/m.exec(output)?.[1];
  assert.ok(command, `no command in:\n${output}`);
  await run(command, [], dir, { shell: true });
}

/** What the next release publishes, in place of what npm has of the same version. */
async function addCheckout() {
  for (const name of ['lingxia-logic', 'lingxia-test', 'lingxia-webview', 'lingxia-view', 'liuli/core']) {
    const dir = path.join(repo, 'packages', name);
    if (name === 'lingxia-view' && line === '0.41') continue;
    const output = await run(npm, ['pack', '--json', '--pack-destination', root], dir);
    registry.add(path.join(root, /"filename": "(.+?)"/.exec(output)[1]));
  }
}

/** Puts pnpm on PATH, where the CLI looks for it. */
async function pnpm() {
  const bin = path.join(root, 'pnpm-itself');
  await run(npm, ['install', '--prefix', bin, 'pnpm@10'], root);
  extraPath = path.join(bin, 'node_modules/.bin') + path.delimiter;
}

const scenarios = {
  async 'new projects install and build'() {
    for (const template of ['lxapp', 'lxplugin']) {
      const name = `new-${template}`;
      await run(cli, ['new', name, '-t', template, '--framework', 'gpu', '-y', '--no-git'], root);
      const dir = path.join(root, name);
      assert.equal(read(path.join(dir, 'package.json')).dependencies['@lingxia/view'], viewSpec(line));
      // That View is the released one, which may be behind what this checkout's templates use.
      if (line === '0.41') continue;
      await run(npm, ['install', '--strict-peer-deps'], dir);
      await run(cli, ['check'], dir);
      await run(cli, ['build', '--progress', 'plain'], dir);
    }
  },
  async 'View 0.41.0 of the SDK release builds for 0.41'() {
    const dir = await project('line-041', '0.41', '0.41');
    await run(npm, ['install'], dir);
    await builds(dir);
  },
  async 'a project behind minRuntime is repaired by the command of its error'() {
    const dir = await project('behind', previous, line);
    await run(npm, ['install'], dir);
    const output = await run(cli, ['check'], dir, { ok: false });
    assert.match(output, new RegExp(`@lingxia/view ${previous.replace('.', '\\.')}\\.\\d+.* installed, but minRuntime is ${line}\\.0\\. Run there: `));
    await repair(output, dir);
    await builds(dir);
  },
  async 'a project ahead of minRuntime goes back to it'() {
    if (line === '0.41') return 'needs a line after 0.41';
    const dir = await project('ahead', line, '0.41');
    await run(npm, ['install'], dir);
    const output = await run(cli, ['check'], dir, { ok: false });
    assert.match(output, /To keep supporting 0\.41 apps, run there: .* set minRuntime to /);
    await repair(output, dir);
    await builds(dir);
  },
  async 'upgrade moves a project of the line before'() {
    const dir = await project('upgrade', previous, previous);
    await run(npm, ['install'], dir);
    await run(cli, ['upgrade', '--version', version, '--yes'], dir);
    const { dependencies } = read(path.join(dir, 'package.json'));
    assert.equal(dependencies['@lingxia/view'], viewSpec(line));
    assert.equal(dependencies['@liulidesign/core'], LINES[line]);
    assert.equal(read(path.join(dir, 'lxapp.json')).minRuntime, `${line}.0`);
    await builds(dir);
  },
  async 'a pnpm project is installed and repaired with pnpm'() {
    await pnpm();
    const dir = await project('pnpm', previous, line);
    write(path.join(dir, 'pnpm-lock.yaml'), "lockfileVersion: '9.0'\n");
    const output = await run(cli, ['build'], dir, { ok: false });
    assert.match(output, /Run there: pnpm add /);
    await repair(output, dir);
    await builds(dir);
    assert.ok(!fs.existsSync(path.join(dir, 'package-lock.json')));
  },
  async 'a registry without the View names its copy on the SDK release'() {
    if (line !== '0.41' && !(await fetch(tarball(sdk), { method: 'HEAD' })).ok) return `SDK ${sdk} is not released`;
    const ours = registry;
    registry = await localRegistry({ upstream: NPMJS, without: ['@lingxia/view'] });
    try {
      const dir = await project('mirror', line, line);
      const manifest = read(path.join(dir, 'package.json'));
      manifest.dependencies['@lingxia/view'] = `~${line}.0`;
      write(path.join(dir, 'package.json'), manifest);
      const output = await run(cli, ['build'], dir, { ok: false });
      assert.ok(output.includes(`If your registry has no @lingxia/view ${line}, run there: `), output);
      await repair(output, dir);
      await builds(dir);
    } finally {
      await registry.close();
      registry = ours;
    }
  },
};

const only = process.argv.slice(3);
registry = await localRegistry({ upstream: NPMJS });
const failed = [];
try {
  await addCheckout();
  for (const [name, scenario] of Object.entries(scenarios)) {
    if (only.length && !only.some(part => name.includes(part))) continue;
    try {
      const skipped = await scenario();
      console.log(skipped ? `SKIP ${name}: ${skipped}` : `PASS ${name}`);
    } catch (error) {
      failed.push(name);
      console.error(`FAIL ${name}\n${error.message}`);
    }
  }
} finally {
  await registry.close();
  fs.rmSync(root, { recursive: true, force: true });
}
assert.deepEqual(failed, [], `Failed: ${failed.join(', ')}`);
