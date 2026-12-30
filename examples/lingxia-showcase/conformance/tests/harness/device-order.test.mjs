import assert from 'node:assert/strict';
import { readdirSync, readFileSync } from 'node:fs';
import { join, resolve } from 'node:path';
import test from 'node:test';

test('Android hierarchy reads precede the first run-long UiAutomation lease', () => {
  const root = resolve(import.meta.dirname, '..');
  // lxdev discovers specs in relative path order. A shown picker keeps the
  // operator connected until the run ends, excluding adb uiautomator dump.
  const files = readdirSync(root, { recursive: true })
    .filter(name => name.endsWith('.test.ts'))
    .map(name => name.replaceAll('\\', '/')).sort();
  let lease;
  for (const file of files) {
    const source = readFileSync(join(root, file), 'utf8');
    if (/systemDialogs\s*:\s*true/.test(source)) lease ??= file;
    if (/\bandroidDevice\s*\(/.test(source)) {
      assert.ok(!lease, `${file} needs UiAutomation after ${lease} acquired it`);
    }
  }
  assert.ok(lease);
});
