import { test } from 'node:test';
import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { readFileSync } from 'node:fs';
import { stripTypeScriptTypes } from 'node:module';

// An app's Logic tests run in plain Node, without this package's resolve hook.
test('source and schema load in plain Node, as an app\'s Logic test imports them', () => {
  const script = "const [s, m] = await Promise.all([import('@liulidesign/jinshu/source'), import('@liulidesign/jinshu/schema')]); console.log(typeof s.createJinshuSources, typeof m.normalizeDocument);";
  const out = execFileSync(process.execPath, ['--experimental-strip-types', '--input-type=module', '-e', script], { encoding: 'utf8', env: { ...process.env, NODE_OPTIONS: '' } });
  assert.equal(out.trim(), 'function function');
});

test('no module of theirs imports itself by way of others: the app build refuses that', () => {
  const done = new Set();
  const follow = (file, way) => {
    assert.ok(!way.includes(file), [...way.slice(way.indexOf(file)), file].map(each => each.split('/src/')[1]).join(' -> '));
    if (done.has(file)) return;
    const code = stripTypeScriptTypes(readFileSync(new URL(file), 'utf8'));
    for (const [, path] of code.matchAll(/^(?:import|export)\s[^;]*?from '(\.[^']+)'/gm)) follow(new URL(path, file).href, [...way, file]);
    done.add(file);
  };
  for (const entry of ['./index.ts', '../schema/index.ts']) follow(new URL(entry, import.meta.url).href, []);
  assert.ok(done.size > 40, `${done.size} modules`);
});
