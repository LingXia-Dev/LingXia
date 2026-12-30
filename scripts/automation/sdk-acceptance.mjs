// The release environment supplies the reviewed receipt after the SDK builds.
import { createHash } from 'node:crypto';
import { createReadStream, readdirSync } from 'node:fs';
import { readFile } from 'node:fs/promises';
import { join } from 'node:path';
import { pathToFileURL } from 'node:url';
import assert from 'node:assert/strict';

const platforms = { 'android-maven': ['android'], 'apple-source': ['ios', 'macos'], harmony: ['harmony'] };
export async function candidate(dir, sha) {
  assert.match(sha, /^[0-9a-f]{40}$/);
  const targets = {};
  for (const name of readdirSync(dir).sort()) {
    if (/^SHASUMS256-[\w.-]+\.txt$/.test(name)) continue;
    const match = /^lingxia-sdk-(android-maven|apple-source|harmony)-[\w.-]+\.(zip|har)$/.exec(name);
    assert.ok(match && match[2] === (match[1] === 'harmony' ? 'har' : 'zip'), name);
    const hash = createHash('sha256');
    for await (const chunk of createReadStream(join(dir, name))) hash.update(chunk);
    const digest = hash.digest('hex');
    for (const os of platforms[match[1]]) {
      assert.ok(!targets[os], 'Duplicate SDK for ' + os);
      targets[os] = { name, digest };
    }
  }
  assert.ok(Object.keys(targets).length, 'No SDK artifacts');
  return { sha, targets };
}

export function verify(candidate, receipt) {
  assert.equal(receipt.sha, candidate.sha);
  assert.deepEqual(Object.keys(receipt.targets).sort(), Object.keys(candidate.targets).sort());
  for (const [os, { name, digest }] of Object.entries(candidate.targets)) {
    const result = receipt.targets[os];
    assert.equal(result.name, name);
    assert.equal(result.digest, digest);
    assert.match(result.reportSha256, /^[a-f0-9]{64}$/);
    assert.match(result.hostSha256, /^[a-f0-9]{64}$/);
    for (const key of ['signer', 'device', 'previousVersion', 'reviewer']) {
      assert.ok(typeof result[key] === 'string' && result[key].trim(), os + ' missing ' + key);
    }
    assert.equal(new URL(result.evidence).protocol, 'https:');
    for (const check of ['physical', 'cleanInstall', 'coldStart', 'view', 'logic', 'upgradeReadback', 'noDevService']) {
      assert.equal(result[check], true, os + ' missing ' + check);
    }
  }
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  const [dir, sha, file] = process.argv.slice(2);
  const manifest = await candidate(dir, sha);
  console.log(JSON.stringify(manifest, null, 2));
  if (file === '--environment') {
    const expected = Object.entries(platforms).filter(([name]) =>
      process.env['BUILT_' + name.split('-')[0].toUpperCase()] === 'success').flatMap(([, os]) => os);
    assert.deepEqual(Object.keys(manifest.targets).sort(), expected.sort());
  }
  if (file) verify(manifest, JSON.parse(file === '--environment' ? process.env.SDK_ACCEPTANCE : await readFile(file, 'utf8')));
}
