#!/usr/bin/env node
// What a release asks of npm, for one packed package or a list of them:
//   publish <archive>             publish it, unless npm has this version
//   take-npm-copy <archive>       replace it with npm's file of this version, if the contents agree
//   wait <name@version>...        until npm serves each of them
//   wait-peers <package dir>...   the same for the lowest @lingxia/* versions their peer ranges name
import { execFileSync, spawnSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import { copyFileSync, mkdirSync, mkdtempSync, readdirSync, readFileSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { basename, join, resolve } from 'node:path';
import { setTimeout as sleep } from 'node:timers/promises';
import { pathToFileURL } from 'node:url';

const WINDOWS = process.platform === 'win32';
const npm = (args, options) => spawnSync(WINDOWS ? 'npm.cmd' : 'npm', args, { encoding: 'utf8', shell: WINDOWS, ...options });

/** `npm view <spec> <field>`, or null when npm has no such package or version. */
function view(spec, field) {
  const { status, stdout, stderr } = npm(['view', spec, field, '--json', '--prefer-online']);
  if (status === 0) return stdout.trim() ? JSON.parse(stdout) : null;
  if (/\bE404\b/.test(stderr)) return null;
  throw new Error(`npm view ${spec} failed:\n${stderr.trim()}`);
}

const stable = version => /^(\d+)\.(\d+)\.(\d+)$/.exec(version)?.slice(1).map(Number);
const newer = (a, b) => (a[0] - b[0] || a[1] - b[1] || a[2] - b[2]) > 0;

/**
 * `latest` is the highest stable version. A patch of an older line goes under `release-M.m`, which
 * npm demands a tag for, and a prerelease under its first identifier.
 */
export function distTag(version, published) {
  const parts = stable(version);
  if (!parts) return version.slice(version.indexOf('-') + 1).split('.')[0];
  const behind = published.map(stable).some(other => other && newer(other, parts));
  return behind ? `release-${parts[0]}.${parts[1]}` : 'latest';
}

/** Line 0.41 of the View is a file of the SDK release and not on npm. */
const offNpm = spec => spec.startsWith('@lingxia/view@0.41.');

/** The lowest `@lingxia/*` versions the peer ranges of `manifest` admit, of those npm has. */
export function lowestPeers(manifest) {
  return Object.entries(manifest.peerDependencies ?? {})
    .filter(([name]) => name.startsWith('@lingxia/'))
    .map(([name, range]) => {
      const lowest = /^>=(\d+\.\d+\.\d+) </.exec(range)?.[1];
      if (!lowest) throw new Error(`${manifest.name}: cannot read the lowest version of ${name} ${range}`);
      return `${name}@${lowest}`;
    })
    .filter(spec => !offNpm(spec));
}

const manifestOf = archive => JSON.parse(execFileSync('tar', ['-xOzf', basename(archive), 'package/package.json'], { cwd: resolve(archive, '..') }));

function publish(archive) {
  const { name, version } = manifestOf(archive);
  if (offNpm(`${name}@${version}`)) return console.log(`${name}@${version} is only on the SDK release, skipping`);
  if (view(`${name}@${version}`, 'version')) return console.log(`✓ ${name}@${version} already published, skipping`);
  const tag = distTag(version, [view(name, 'versions') ?? []].flat());
  const { status } = npm(['publish', archive, '--access', 'public', '--tag', tag], { stdio: 'inherit' });
  if (status !== 0) throw new Error(`npm publish ${name}@${version} failed`);
  console.log(`✓ Published ${name}@${version} (dist-tag ${tag})`);
}

/** `path → sha256` of what `archive` unpacks to. */
function contents(archive, dir) {
  mkdirSync(dir);
  execFileSync('tar', ['-xzf', resolve(archive)], { cwd: dir });
  return new Map(readdirSync(dir, { recursive: true, withFileTypes: true })
    .filter(entry => !entry.isDirectory())
    .map(entry => join(entry.parentPath, entry.name))
    .map(path => [path.slice(dir.length + 1), createHash('sha256').update(readFileSync(path)).digest('hex')]));
}

function takeNpmCopy(archive) {
  const { name, version } = manifestOf(archive);
  const spec = `${name}@${version}`;
  if (!view(spec, 'version')) return console.log(`npm has no ${spec} yet`);
  const temp = mkdtempSync(join(tmpdir(), 'npm-archive-'));
  try {
    const { status, stdout, stderr } = npm(['pack', spec, '--json', '--pack-destination', temp]);
    if (status !== 0) throw new Error(`npm pack ${spec} failed:\n${stderr.trim()}`);
    const copy = join(temp, JSON.parse(stdout)[0].filename);
    const [ours, theirs] = [contents(archive, join(temp, 'ours')), contents(copy, join(temp, 'theirs'))];
    const differ = [...new Set([...ours.keys(), ...theirs.keys()])].filter(path => ours.get(path) !== theirs.get(path));
    if (differ.length) throw new Error(`${spec} on npm is not what this commit packs:\n  ${differ.sort().join('\n  ')}`);
    copyFileSync(copy, archive);
    console.log(`✓ ${basename(archive)} is npm's copy of ${spec}`);
  } finally {
    rmSync(temp, { recursive: true, force: true });
  }
}

/** npm can take minutes to serve what was just published. */
async function wait(specs, seconds = Number(process.env.NPM_WAIT_SECONDS ?? 600)) {
  const end = Date.now() + seconds * 1000;
  for (const spec of new Set(specs)) {
    while (!view(spec, 'version')) {
      if (Date.now() >= end) throw new Error(`npm has no ${spec}. Publish it first, then run this again.`);
      await sleep(Math.min(15_000, Math.max(0, end - Date.now())));
    }
    console.log(`✓ npm has ${spec}`);
  }
}

const COMMANDS = {
  publish: ([archive]) => publish(resolve(archive)),
  'take-npm-copy': ([archive]) => takeNpmCopy(resolve(archive)),
  wait: specs => wait(specs),
  'wait-peers': dirs => wait(dirs.flatMap(dir => lowestPeers(JSON.parse(readFileSync(join(dir, 'package.json'), 'utf8'))))),
};

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  const [command, ...args] = process.argv.slice(2);
  if (!COMMANDS[command] || args.length === 0) {
    console.error('Usage: npm-archive.mjs publish|take-npm-copy <archive> | wait <name@version>... | wait-peers <dir>...');
    process.exit(2);
  }
  try {
    await COMMANDS[command](args);
  } catch (error) {
    console.error(error.message);
    process.exit(1);
  }
}
