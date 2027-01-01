// Run after cargo build -p lingxia-cli and building packages/:
// node tools/lingxia-cli/tests/templates.mjs <lingxia> [<variant> ...]
// Scaffolds every `lingxia new` variant against this checkout's packages and crates, then checks
// and builds each lxapp in it. Names select variants; none runs them all.
import assert from 'node:assert/strict';
import fs from 'node:fs';
import os from 'node:os';
import { createRequire } from 'node:module';
import path from 'node:path';
import { spawnSync } from 'node:child_process';
import { fileURLToPath } from 'node:url';

const [cliArg, ...only] = process.argv.slice(2);
assert(cliArg, 'Expected the lingxia binary');
const cli = path.resolve(cliArg);
const repo = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '../../..');
const root = fs.mkdtempSync(path.join(os.tmpdir(), 'lingxia-templates-'));
const home = path.join(root, 'home');
fs.mkdirSync(home);
// The scaffolds run in a fresh HOME; rustup and cargo keep finding the real toolchains.
const realHome = os.homedir();
const env = {
  ...process.env,
  RUSTUP_HOME: process.env.RUSTUP_HOME || path.join(realHome, '.rustup'),
  CARGO_HOME: process.env.CARGO_HOME || path.join(realHome, '.cargo'),
  HOME: home,
  USERPROFILE: home,
  // The scaffold's own scripts call `lingxia`.
  PATH: `${path.dirname(cli)}${path.delimiter}${process.env.PATH}`,
};
const npm = process.platform === 'win32' ? 'npm.cmd' : 'npm';

// The scaffold's @lingxia/* and Liuli ranges name the next release; the workspace is what it builds against.
const LOCAL = {
  '@lingxia/logic': 'packages/lingxia-logic',
  '@lingxia/view': 'packages/lingxia-view',
  '@lingxia/webview': 'packages/lingxia-webview',
  '@lingxia/test': 'packages/lingxia-test',
  '@liulidesign/core': 'packages/liuli/core',
  '@liulidesign/charts': 'packages/liuli/charts',
  '@liulidesign/jinshu': 'packages/liuli/jinshu',
};

const variants = [];
for (const framework of ['gpu', 'react', 'html']) {
  variants.push({ name: `lxapp-${framework}`, args: ['-t', 'lxapp', '--framework', framework], lxapp: '.' });
  variants.push({ name: `plugin-${framework}`, args: ['-t', 'lxplugin', '--framework', framework], lxapp: '.' });
  variants.push({ name: `host-${framework}`, args: ['-t', 'native-app', '--framework', framework], lxapp: 'lxapp', host: true });
  variants.push({
    name: `host-native-logic-${framework}`,
    args: ['-t', 'native-app', '--framework', framework, '--no-app-service'],
    lxapp: 'lxapp',
    host: true,
  });
}
// A page of every `lingxia ui scaffold` pattern, with the Logic tests they bring.
variants.push({ name: 'ui-patterns', args: ['-t', 'lxapp', '--framework', 'gpu'], lxapp: '.', patterns: true });
// Two languages: every word of the plugin's page comes from its catalogues.
variants.push({ name: 'plugin-gpu-languages', args: ['-t', 'lxplugin', '--framework', 'gpu', '--languages', 'en-US,zh-CN'], lxapp: '.' });
// No lxapp to check: the host's control is Rust.
variants.push({ name: 'host-terminal', args: ['-t', 'native-app', '--main', 'terminal', '--control', 'native'], host: true });

function run(command, args, cwd, timeout = 600_000) {
  const result = spawnSync(command, args, { cwd, env, encoding: 'utf8', timeout, shell: command === npm && process.platform === 'win32' });
  assert.ifError(result.error);
  const output = `${result.stdout}${result.stderr}`;
  assert.equal(result.status, 0, `${path.basename(command)} ${args.join(' ')} in ${cwd}\n${output}`);
  return output;
}

function linkWorkspace(dir) {
  const file = path.join(dir, 'package.json');
  const manifest = JSON.parse(fs.readFileSync(file, 'utf8'));
  for (const field of ['dependencies', 'devDependencies']) {
    for (const name of Object.keys(manifest[field] ?? {})) {
      if (LOCAL[name]) manifest[field][name] = `file:${path.join(repo, LOCAL[name])}`;
    }
  }
  fs.writeFileSync(file, `${JSON.stringify(manifest, null, 2)}\n`);
}

const { parse } = createRequire(path.join(repo, 'packages/package.json'))('acorn');

// What a React app ships: syntax every supported WebView reads, and React once for all pages.
function checkReactRelease(lxapp) {
  run(cli, ['build', '--release', '--progress', 'plain'], lxapp);
  const dist = path.join(lxapp, 'dist');
  const scripts = fs.readdirSync(dist, { recursive: true }).filter(file => file.endsWith('.js') && file !== 'logic.js');
  for (const file of scripts) {
    try {
      parse(fs.readFileSync(path.join(dist, file), 'utf8'), { ecmaVersion: 2020, sourceType: 'module' });
    } catch (error) {
      assert.fail(`${file} is not ES2020: ${error.message}`);
    }
  }
  assert.equal(scripts.filter(file => path.basename(file).startsWith('react-runtime-')).length, 1, `React is not its own chunk: ${scripts}`);
}

const selected = only.length ? variants.filter(variant => only.includes(variant.name)) : variants;
assert.equal(selected.length, only.length || variants.length, `Unknown variant in: ${only.join(', ')}`);
const failed = [];
try {
  for (const variant of selected) {
    const started = Date.now();
    try {
      const project = path.join(root, variant.name);
      const created = run(cli, ['new', variant.name, ...variant.args, '-y', '--no-git'], root);
      if (variant.host) {
        assert(created.includes('Run `lingxia theme new themes/brand.json` to give the app its colors.'), created);
        assert(!created.includes('give this lxapp its own colors'), created);
        assert(fs.existsSync(path.join(project, 'lingxia.yaml')), `${variant.name}: no lingxia.yaml`);
        // Native routes resolve against this checkout's crates, not the published ones.
        run(cli, ['pin', repo], project);
      } else if (variant.args.includes('lxapp')) {
        assert(created.includes('Run `lingxia theme new` to give this lxapp its own colors.'), created);
      }
      if (variant.lxapp) {
        const lxapp = path.join(project, variant.lxapp);
        if (variant.patterns) {
          const { patterns } = JSON.parse(run(cli, ['ui', 'patterns', '--json'], root));
          for (const { name } of patterns) run(cli, ['ui', 'scaffold', name, `my-${name}`], lxapp);
        }
        linkWorkspace(lxapp);
        run(npm, ['install', '--no-audit', '--no-fund'], lxapp);
        // A host's check also covers its platform wiring; a standalone one runs its own script.
        if (variant.host) run(cli, ['check'], project);
        else run(npm, ['run', 'typecheck'], lxapp);
        run(cli, ['build', '--progress', 'plain'], lxapp);
        if (variant.patterns) run(npm, ['test'], lxapp);
        if (variant.name === 'lxapp-react') checkReactRelease(lxapp);
      }
      console.log(`PASS ${variant.name} (${Math.round((Date.now() - started) / 1000)} s)`);
    } catch (error) {
      failed.push(variant.name);
      console.error(`FAIL ${variant.name}\n${error.message}`);
    }
  }
} finally {
  fs.rmSync(root, { recursive: true, force: true });
}
assert.deepEqual(failed, [], `Failing template variants: ${failed.join(', ')}`);
