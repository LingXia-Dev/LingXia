import { assertionCount, evidence, galleryActions, verifiedOwner } from '../../examples/lingxia-showcase/conformance/tests/scripts/public-surface.mjs';
import { readFileSync, writeFileSync } from 'node:fs';
import assert from 'node:assert/strict';

const [file, sha, platform, project, output] = process.argv.slice(2);
const report = JSON.parse(readFileSync(file, 'utf8'));
const { app, ids } = {
  contract: { app: 'lingxia-showcase', ids: ['CONTRACT-001', 'CONTRACT-002', 'CONTRACT-003'] },
  web: { app: 'lingxia-showcase-web', ids: ['BRIDGE-002', 'BRIDGE-003'] },
  gallery: { app: 'liuli-gallery', ids: ['GALLERY-SEARCH-001', 'GALLERY-SLIDER-001'] },
}[project];
assert.equal(report.meta.args.showcaseSha, sha);
assert.equal(report.meta.args.platform, platform);
assert.equal(report.meta.platform, project === 'contract' ? platform : 'runner');
assert.equal(report.meta.run.profile, 'isolated');
assert.equal(report.partial, false);
assert.ok(!report.error && !report.run_errors?.length && (!report.state || report.state === 'passed'));
assert.equal(report.total, ids.length);
assert.deepEqual(report.cases.map(c => c.id).sort(), ids);
if (project === 'contract') {
  assert.equal(report.openapi?.routed.validated, 3);
  assert.equal(report.openapi.routed.failed, 1);
}
for (const c of report.cases) {
  if (project === 'contract') {
    assert.equal(c.contract?.checked, 1);
    assert.equal(c.contract.violations.length, c.id === 'CONTRACT-003' ? 1 : 0);
    assert.equal(c.contract.warnings.length, 0);
  }
  assert.equal(c.app_id, app);
  assert.equal(c.status, c.id === 'CONTRACT-003' ? 'xfail' : 'passed', c.reason);
  assert.ok(!c.flaky && !(c.attempts?.length > 1));
}

if (project === 'gallery') {
  const cases = report.cases.map(c => {
    const claims = Object.keys(galleryActions[c.id]);
    const owner = { ...c, covers: claims };
    assert.ok(verifiedOwner(owner), 'Missing Gallery interaction for ' + c.id);
    return { id: c.id, app: c.app_id, status: c.status, claims, reached: evidence([owner]),
      assertions: assertionCount(c), renderers: c.renderers, pressed: c.act_pressed, dispatched: c.act_dispatched };
  });
  if (output) writeFileSync(output, JSON.stringify({ sha, platform: 'runner', machine: platform, shard: '',
    first: { cases, runId: report.run_id } }, null, 2));
}
