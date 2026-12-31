import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { test } from 'node:test';
import { fileURLToPath } from 'node:url';

const check = fileURLToPath(new URL('./check-project.mjs', import.meta.url));

test('OpenAPI gate requires both positive cases and the expected contract failure', t => {
  const dir = mkdtempSync(join(tmpdir(), 'lx-contract-'));
  t.after(() => rmSync(dir, { recursive: true, force: true }));
  const file = join(dir, 'report.json');
  const report = {
    meta: { args: { showcaseSha: 'abc', platform: 'macos' }, platform: 'macos', run: { profile: 'isolated' } },
    partial: false, total: 3, openapi: { routed: { validated: 3, failed: 1 } },
    cases: ['passed', 'passed', 'xfail'].map((status, index) => ({
      id: 'CONTRACT-00' + (index + 1), app_id: 'lingxia-showcase', status,
      contract: { checked: 1, violations: index === 2 ? [{}] : [], warnings: [] },
    })),
  };
  function verify(change, expected) {
    const copy = structuredClone(report);
    change(copy);
    writeFileSync(file, JSON.stringify(copy));
    const result = spawnSync(process.execPath, [check, file, 'abc', 'macos', 'contract'], { encoding: 'utf8' });
    assert.equal(result.status, expected, result.stderr);
  }
  verify(r => r.cases.reverse(), 0);
  verify(r => delete r.openapi, 1);
  verify(r => r.openapi.routed.validated = 2, 1);
  verify(r => r.cases[0].contract.checked = 0, 1);
  verify(r => r.cases[2].contract.violations = [], 1);
  verify(r => r.cases[2].status = 'passed', 1);
  verify(r => r.cases[1].status = 'xfail', 1);
  verify(r => r.cases[1].id = 'CONTRACT-001', 1);
  verify(r => r.cases[0].app_id = 'lingxia-showcase-web', 1);
  verify(r => r.cases[0].flaky = true, 1);
  verify(r => r.partial = true, 1);
  verify(r => r.meta.args.showcaseSha = 'stale', 1);
});

test('standalone projects must identify the Runner separately from the machine', async t => {
  const dir = mkdtempSync(join(tmpdir(), 'lx-runner-'));
  t.after(() => rmSync(dir, { recursive: true, force: true }));
  const file = join(dir, 'report.json');
  for (const [project, app, ids] of [
    ['web', 'lingxia-showcase-web', ['BRIDGE-002', 'BRIDGE-003']],
    ['gallery', 'liuli-gallery', ['GALLERY-SEARCH-001', 'GALLERY-SLIDER-001']],
  ]) {
    for (const [target, machine, status] of [['runner', 'macos', 0], ['macos', 'macos', 1], ['runner', 'windows', 1]]) {
      writeFileSync(file, JSON.stringify({
        meta: { args: { showcaseSha: 'abc', platform: machine }, platform: target, run: { profile: 'isolated' } },
        partial: false, total: 2, cases: ids.map(id => ({ id, status: 'passed', app_id: app,
          assertions: [{ passed: true }], renderers: ['gpu'], steps: [{ kind: 'action', status: 'passed',
            ...(id === 'GALLERY-SEARCH-001' ? { name: 'page.fill', detail: '[data-testid="home-search"] value="date"' }
              : { name: 'gesture.drag', detail: '[role="slider"] name="Volume"' }) }] })),
      }));
      const output = join(dir, 'gallery-evidence.json');
      const run = spawnSync(process.execPath, [check, file, 'abc', 'macos', project, output], { encoding: 'utf8' });
      assert.equal(run.status, status, run.stderr);
      if (project === 'gallery' && status === 0) {
        const { buildMatrix } = await import('./showcase-matrix.mjs');
        const matrix = buildMatrix('abc', [JSON.parse(readFileSync(output))]);
        for (const member of ['view:slider', 'view:input']) {
          const { cells } = matrix.rows.find(row => row.member === member);
          assert.equal(cells.runner[0].status, 'passed');
          assert.equal(cells.runner[0].machine, 'macos');
          assert.equal(cells.macos.length, 0);
        }
        writeFileSync(file, readFileSync(file, 'utf8').replace('home-search', 'wrong-field'));
        assert.equal(spawnSync(process.execPath, [check, file, 'abc', 'macos', project]).status, 1);
      }
    }
  }
});
