import test from 'node:test';
import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { chmodSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';

const script = fileURLToPath(new URL('../../bin/lingxia-prepare.js', import.meta.url));
const node = process.execPath;

test('lingxia-prepare stays non-fatal by default and exits non-zero under --strict or LINGXIA_PREPARE_STRICT=1', () => {
  const dir = mkdtempSync(join(tmpdir(), 'lingxia-prepare-test-'));
  try {
    const missingDefault = spawnSync(node, [script], { env: { PATH: dir }, encoding: 'utf8' });
    assert.equal(missingDefault.status, 0);
    assert.match(missingDefault.stdout, /install the LingXia CLI/);

    const missingStrictFlag = spawnSync(node, [script, '--strict'], { env: { PATH: dir }, encoding: 'utf8' });
    assert.equal(missingStrictFlag.status, 1);
    assert.match(missingStrictFlag.stderr, /not found in PATH/);

    const fakeCli = join(dir, 'lingxia');
    writeFileSync(fakeCli, '#!/bin/sh\nexit 3\n');
    chmodSync(fakeCli, 0o755);

    const failDefault = spawnSync(node, [script], { env: { PATH: `${dir}:/bin:/usr/bin` }, encoding: 'utf8' });
    assert.equal(failDefault.status, 0);
    assert.match(failDefault.stderr, /failed/);

    const failStrictEnv = spawnSync(node, [script], {
      env: { PATH: `${dir}:/bin:/usr/bin`, LINGXIA_PREPARE_STRICT: '1' },
      encoding: 'utf8',
    });
    assert.equal(failStrictEnv.status, 3);
    assert.match(failStrictEnv.stderr, /failed/);
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
});
