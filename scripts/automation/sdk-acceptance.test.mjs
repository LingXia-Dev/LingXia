import assert from 'node:assert/strict';
import { test } from 'node:test';
import { mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { candidate, verify } from './sdk-acceptance.mjs';

test('Apple SDK needs both hosts and the exact bytes tested', async t => {
  const dir = mkdtempSync(join(tmpdir(), 'sdk-test-'));
  t.after(() => rmSync(dir, { recursive: true, force: true }));
  const file = join(dir, 'lingxia-sdk-apple-source-1.zip');
  writeFileSync(file, 'first');
  const manifest = await candidate(dir, 'a'.repeat(40));
  const receipt = structuredClone(manifest);
  for (const target of Object.values(receipt.targets)) Object.assign(target, {
    reportSha256: 'c'.repeat(64), hostSha256: 'b'.repeat(64), signer: 'test', device: 'lab', previousVersion: '0', reviewer: 'test',
    evidence: 'https://example.org/proof', physical: true, cleanInstall: true, coldStart: true,
    view: true, logic: true, upgradeReadback: true, noDevService: true,
  });
  verify(manifest, receipt);
  writeFileSync(file, 'second');
  const changed = await candidate(dir, manifest.sha);
  assert.throws(() => verify(changed, receipt));
  receipt.targets.ios.noDevService = false;
  assert.throws(() => verify(manifest, receipt));
  delete receipt.targets.ios;
  assert.throws(() => verify(manifest, receipt));
});

test('merged SDK artifacts exclude the compiler and checksums, never unknown SDKs', async t => {
  const dir = mkdtempSync(join(tmpdir(), 'sdk-test-'));
  t.after(() => rmSync(dir, { recursive: true, force: true }));
  const sha = 'b'.repeat(40);
  writeFileSync(join(dir, 'lingxia-view-0.41.0.tgz'), 'compiler');
  writeFileSync(join(dir, 'SHASUMS256-0.41.0-apple.txt'), 'checksums');
  await assert.rejects(candidate(dir, sha), /No SDK artifacts/);
  for (const pkg of ['android-maven-0.41.0.zip', 'apple-source-0.41.0.zip', 'harmony-0.41.0.har']) {
    writeFileSync(join(dir, 'lingxia-sdk-' + pkg), pkg);
  }
  const manifest = await candidate(dir, sha);
  assert.deepEqual(Object.keys(manifest.targets).sort(), ['android', 'harmony', 'ios', 'macos']);
  assert.throws(() => verify(manifest, manifest), 'A candidate alone does not prove device acceptance');
  writeFileSync(join(dir, 'lingxia-sdk-other-0.41.0.zip'), 'unknown');
  await assert.rejects(candidate(dir, sha), /lingxia-sdk-other/);
});
