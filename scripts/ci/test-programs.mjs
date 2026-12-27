// test-programs.mjs <package>...: runs every program in the packages' `tests/` folders with the
// features it declares. The names come from cargo, so a new file runs without an entry here, and
// a named program fails where `cargo test` would skip it in silence for a feature that is off.
import { execFileSync, spawnSync } from 'node:child_process';

const wanted = process.argv.slice(2);
const metadata = JSON.parse(execFileSync('cargo', ['metadata', '--no-deps', '--format-version', '1'], {
  encoding: 'utf8',
  maxBuffer: 1 << 28,
}));

const programs = [];
const features = new Set();
for (const name of wanted) {
  const found = metadata.packages.find(each => each.name === name)?.targets.filter(({ kind }) => kind.includes('test'));
  if (!found?.length) throw new Error(`${name} is no workspace package with a tests/ folder`);
  for (const target of found) {
    programs.push(target.name);
    for (const feature of target['required-features'] ?? []) features.add(`${name}/${feature}`);
  }
}
if (!programs.length) throw new Error('usage: test-programs.mjs <package>...');

const args = ['test', '--no-fail-fast', ...wanted.flatMap(name => ['-p', name])];
if (features.size) args.push('--features', [...features].join(','));
args.push(...programs.flatMap(name => ['--test', name]));
console.log(`cargo ${args.join(' ')}`);
process.exit(spawnSync('cargo', args, { stdio: 'inherit' }).status ?? 1);
