import { test } from 'node:test';
import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';

// An app's Logic tests run in plain Node, without this package's resolve hook.
test('source and schema load in plain Node, as an app\'s Logic test imports them', () => {
  const script = "const [s, m] = await Promise.all([import('@liulidesign/jinshu/source'), import('@liulidesign/jinshu/schema')]); console.log(typeof s.createJinshuSources, typeof m.normalizeDocument);";
  const out = execFileSync(process.execPath, ['--experimental-strip-types', '--input-type=module', '-e', script], { encoding: 'utf8', env: { ...process.env, NODE_OPTIONS: '' } });
  assert.equal(out.trim(), 'function function');
});
