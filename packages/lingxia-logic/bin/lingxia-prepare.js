#!/usr/bin/env node
// A scaffold's `prepare`: writes `.lingxia/` types after `npm install`, so a fresh clone
// type-checks. Default install stays non-fatal; `--strict` or `LINGXIA_PREPARE_STRICT=1` propagates failures in CI.
import { spawnSync } from 'node:child_process';
import fs from 'node:fs';
import path from 'node:path';

const strict = process.argv.includes('--strict') || /^(?:1|true)$/i.test(process.env.LINGXIA_PREPARE_STRICT ?? '');

// A rustup shim with no default toolchain spawns, then fails: only a clean `--version` counts.
const runs = command => {
  const result = spawnSync(command, ['--version'], { stdio: 'ignore' });
  return !result.error && result.status === 0;
};

const args = ['gen', 'types'];
const cargo = runs('cargo');
// Native routes resolve through `cargo metadata`; the page types do not need it.
if (!cargo) args.push('--no-native');

const result = spawnSync('lingxia', args, { stdio: 'inherit' });
if (result.error?.code === 'ENOENT') {
  if (strict) {
    console.error('lingxia-prepare: `lingxia` CLI not found in PATH.');
    process.exit(1);
  }
  console.log('lingxia-prepare: install the LingXia CLI, then run `lingxia gen types` here.');
} else if (result.error || result.status !== 0) {
  const log = strict ? console.error : console.warn;
  log('lingxia-prepare: `lingxia gen types` failed; `lingxia check` reports why.');
  if (strict) process.exit(result.status || 1);
} else if (!cargo && inHost(process.cwd())) {
  console.log('lingxia-prepare: no cargo, so native route types were skipped; install Rust and run `lingxia gen types`.');
}
process.exit(0);

function inHost(dir) {
  for (let at = dir; ; at = path.dirname(at)) {
    if (fs.existsSync(path.join(at, 'lingxia.yaml'))) return true;
    if (path.dirname(at) === at) return false;
  }
}
