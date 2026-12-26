import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import test from 'node:test';
import { namesFile, tailwindNames } from '../scripts/tailwind-names.mjs';

test('the CLI knows every name that already makes a Tailwind color class', async () => {
  const names = await tailwindNames();
  assert.equal(names.names.base, 'text-base');
  assert.equal(names.shades.amber, 'bg');
  assert.deepEqual(JSON.parse(await readFile(namesFile, 'utf8')), names, 'run `node scripts/tailwind-names.mjs`');
});
