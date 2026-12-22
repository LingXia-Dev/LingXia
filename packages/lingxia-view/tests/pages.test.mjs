import test from 'node:test';
import assert from 'node:assert/strict';
import { mkdtempSync, mkdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { discover } from '../compiler/pages.mjs';

// The CLI reads the same table, so the two implementations of the page rule cannot drift.
const table = fileURLToPath(new URL('../../../crates/lingxia-control-protocol/tests/page-cases.json', import.meta.url));

for (const { case: name, files, manifest, manifestName = 'lxapp.json', pages, error } of JSON.parse(readFileSync(table, 'utf8'))) {
  test(`pages: ${name}`, () => {
    const root = mkdtempSync(join(tmpdir(), 'lxapp-pages-'));
    try {
      for (const file of files) {
        mkdirSync(dirname(join(root, file)), { recursive: true });
        writeFileSync(join(root, file), '');
      }
      if (error) assert.throws(() => discover(root, manifest, manifestName), { message: error });
      else assert.deepEqual(discover(root, manifest, manifestName).map(page => [page.name, page.path]), pages);
    } finally { rmSync(root, { recursive: true, force: true }); }
  });
}
