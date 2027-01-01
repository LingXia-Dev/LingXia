import assert from 'node:assert/strict';
import { execFile, execFileSync } from 'node:child_process';
import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import test from 'node:test';
import { fileURLToPath } from 'node:url';
import { gunzipSync, gzipSync } from 'node:zlib';
import { localRegistry } from '../automation/local-registry.mjs';
import { distTag, lowestPeers } from './npm-archive.mjs';

const script = fileURLToPath(new URL('./npm-archive.mjs', import.meta.url));

async function setup(t) {
  const root = mkdtempSync(join(tmpdir(), 'npm-archive-test-'));
  const registry = await localRegistry();
  t.after(async () => {
    await registry.close();
    rmSync(root, { recursive: true, force: true });
  });
  const env = { ...process.env, ...registry.env, npm_config_cache: join(root, 'cache'), npm_config_fetch_retries: '0', NPM_WAIT_SECONDS: '0' };
  return {
    registry,
    root,
    pack(version, text = 'export {};\n') {
      const dir = join(root, 'package');
      mkdirSync(dir, { recursive: true });
      writeFileSync(join(dir, 'package.json'), JSON.stringify({ name: '@lingxia/view', version, type: 'module' }));
      writeFileSync(join(dir, 'index.js'), text);
      const archive = join(root, `${version}.tgz`);
      execFileSync('tar', ['-czf', `${version}.tgz`, 'package'], { cwd: root });
      return archive;
    },
    run: (...args) => new Promise(done => execFile(process.execPath, [script, ...args], { env, encoding: 'utf8' },
      (error, stdout, stderr) => done({ ok: !error, text: stdout + stderr }))),
    tags: () => registry.packages.get('@lingxia/view')['dist-tags'],
  };
}

test('latest is the highest stable version', () => {
  assert.equal(distTag('0.42.0', []), 'latest');
  assert.equal(distTag('0.42.10', ['0.42.9', '0.43.0-preview.1']), 'latest');
  assert.equal(distTag('0.42.1', ['0.42.0', '0.43.0']), 'release-0.42');
  assert.equal(distTag('0.43.0-preview.2', ['0.42.0']), 'preview');
});

test('a publish goes to npm once, and a patch of an older line leaves latest alone', async t => {
  const { pack, run, tags } = await setup(t);
  const first = pack('0.43.0');
  assert.match((await run('publish', first)).text, /Published @lingxia\/view@0\.43\.0 \(dist-tag latest\)/);
  const again = await run('publish', first);
  assert.ok(again.ok && /already published, skipping/.test(again.text), again.text);
  const patch = await run('publish', pack('0.42.1'));
  assert.ok(patch.ok, patch.text);
  assert.deepEqual(tags(), { latest: '0.43.0', 'release-0.42': '0.42.1' });
});

test('line 0.41 of the View stays off npm', async t => {
  const { registry, pack, run } = await setup(t);
  const archive = pack('0.41.1');
  const bytes = readFileSync(archive);
  for (const command of ['take-npm-copy', 'publish']) assert.ok((await run(command, archive)).ok);
  assert.equal(registry.packages.size, 0);
  assert.deepEqual(readFileSync(archive), bytes);
});

test('a registry that does not answer is an error, not a missing version', async t => {
  const { registry, pack, run } = await setup(t);
  const archive = pack('0.42.0');
  await registry.close();
  for (const command of ['publish', 'take-npm-copy']) {
    const result = await run(command, archive);
    assert.ok(!result.ok && /npm view .* failed/.test(result.text), result.text);
  }
});

test("npm's copy replaces a fresh pack of the same files, and another one stops the release", async t => {
  const { registry, pack, run } = await setup(t);
  const archive = pack('0.42.0');
  const packed = readFileSync(archive);
  assert.match((await run('take-npm-copy', archive)).text, /npm has no @lingxia\/view@0\.42\.0 yet/);
  assert.deepEqual(readFileSync(archive), packed);

  // The same files as another Node compresses them.
  const published = gzipSync(gunzipSync(packed), { level: 1 });
  writeFileSync(archive, published);
  registry.add(archive);
  writeFileSync(archive, packed);
  assert.notDeepEqual(published, packed);
  const taken = await run('take-npm-copy', archive);
  assert.ok(taken.ok, taken.text);
  assert.deepEqual(readFileSync(archive), published);

  const changed = await run('take-npm-copy', pack('0.42.0', 'export const other = 1;\n'));
  assert.ok(!changed.ok && /is not what this commit packs:\n {2}package\/index\.js/.test(changed.text.replaceAll('\\', '/')), changed.text);
});

test('a release waits for the packages it points at', async t => {
  const { registry, pack, root, run } = await setup(t);
  const missing = await run('wait', '@lingxia/view@0.42.0');
  assert.ok(!missing.ok && /npm has no @lingxia\/view@0\.42\.0\. Publish it first/.test(missing.text), missing.text);
  registry.add(pack('0.42.3'));
  // A patch alone does not serve a range that starts at 0.42.0.
  const liuli = join(root, 'liuli');
  mkdirSync(liuli);
  writeFileSync(join(liuli, 'package.json'), JSON.stringify({ name: 'liuli', peerDependencies: { '@lingxia/view': '>=0.42.0 <0.43.0' } }));
  assert.equal((await run('wait-peers', liuli)).ok, false);
  registry.add(pack('0.42.0'));
  const served = await run('wait-peers', liuli);
  assert.ok(served.ok, served.text);
});

test('peers are read at their lowest version', () => {
  const peers = (view, logic) => lowestPeers({ name: 'liuli', peerDependencies: { '@lingxia/view': view, '@lingxia/logic': logic, other: '*' } });
  assert.deepEqual(peers('>=0.42.0 <0.43.0', '>=0.42.0 <0.43.0'), ['@lingxia/view@0.42.0', '@lingxia/logic@0.42.0']);
  assert.deepEqual(peers('>=0.41.0 <0.42.0', '>=0.41.0 <0.42.0'), ['@lingxia/logic@0.41.0']);
  assert.throws(() => peers('*', '>=0.42.0 <0.43.0'), /cannot read the lowest version of @lingxia\/view/);
});
