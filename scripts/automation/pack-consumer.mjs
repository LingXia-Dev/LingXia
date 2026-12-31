// Build one tarball and test its public entry from a separate npm project.
// stdout is reserved for the archive path handed to npm publish.
import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { readFileSync, writeFileSync, mkdirSync, readdirSync, realpathSync, statSync } from 'node:fs';
import { join, resolve, sep } from 'node:path';
import { createRequire } from 'node:module';
import { createHash } from 'node:crypto';

const [workspace, destination] = process.argv.slice(2).map(path => resolve(path));
const npm = (cwd, args) => execFileSync('npm', args, { cwd, encoding: 'utf8', stdio: ['ignore', 'pipe', 'inherit'] });
const pkg = JSON.parse(readFileSync(join(workspace, 'package.json')));
const [packed] = JSON.parse(npm(workspace, ['pack', '--ignore-scripts', '--json', '--pack-destination', destination]));
assert.equal(packed.name, pkg.name);
assert.equal(packed.version, pkg.version);
const archive = join(destination, packed.filename);
const consumer = join(destination, 'consumer-' + packed.filename);
mkdirSync(consumer);
writeFileSync(join(consumer, 'package.json'), JSON.stringify({ private: true, type: 'module' }));
// A dry run of the whole workspace may include dependencies not on npm yet.
const dependencies = new Set(Object.keys({ ...pkg.dependencies, ...pkg.peerDependencies }));
const archives = [packed.filename];
for (const name of readdirSync(destination)) {
  if (!name.endsWith('.tgz') || name === packed.filename || !statSync(join(destination, name)).isFile()) continue;
  const sibling = join(destination, 'consumer-' + name, 'package-name');
  if (dependencies.has(readFileSync(sibling, 'utf8'))) archives.push(name);
}
writeFileSync(join(consumer, 'package-name'), pkg.name);
npm(consumer, ['install', '--ignore-scripts', '--no-audit', '--no-fund', '--legacy-peer-deps',
  ...archives.map(name => join(destination, name))]);
const installed = join(consumer, 'node_modules', pkg.name);
const entry = execFileSync(process.execPath, ['--input-type=module', '-e',
  'import { fileURLToPath } from "node:url"; console.log(fileURLToPath(import.meta.resolve(process.argv[1])))',
  pkg.name], { cwd: consumer, encoding: 'utf8' }).trim();
assert.ok(realpathSync(entry).startsWith(realpathSync(installed) + sep));
assert.ok(statSync(entry).size > 0);
const manifest = JSON.parse(readFileSync(join(installed, 'package.json')));
assert.equal(manifest.version, pkg.version);
const types = manifest.types ?? manifest.exports?.['.']?.types;
if (types) assert.ok(statSync(join(installed, types)).size > 0);
if (pkg.name === '@lingxia/webview' || entry.endsWith('.ts')) {
  // WebView uses browser resolution. Liuli ships TSX sources for the View compiler.
  const { buildSync } = createRequire(join(workspace, 'package.json'))('esbuild');
  buildSync({ absWorkingDir: consumer, entryPoints: [entry], bundle: true, write: false,
    format: 'esm', platform: 'browser', external: Object.keys(pkg.peerDependencies ?? {}) });
} else {
  execFileSync(process.execPath, ['--input-type=module', '-e',
    'await import(process.argv[1])', pkg.name], { cwd: consumer, stdio: ['ignore', 'ignore', 'inherit'] });
}
const digest = createHash('sha512').update(readFileSync(archive)).digest('base64');
assert.equal('sha512-' + digest, packed.integrity);
console.error(pkg.name, pkg.version, packed.integrity);
console.log(archive);
