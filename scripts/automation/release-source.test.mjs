import { spawnSync } from 'node:child_process';
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { makePlan, requireFull } from './showcase-plan.mjs';
import { expectedApp, interactions, argumentsById } from '../../examples/lingxia-showcase/conformance/tests/scripts/public-surface.mjs';
import { requiredReads } from './showcase-results.mjs';
import { verifySource } from './release-source.mjs';

test('source release rechecks full desktop coverage independently of the submitted plan', () => {
  const plan = requireFull(makePlan('sha', [], 3));
  const suites = Object.fromEntries([...plan.suites, 'browserPages', 'terminalSettings', 'charts', 'jinshu', 'galleryTypes', 'galleryHost', 'webHost', 'contractHost']
    .map(name => [name, 'success']));
  const first = { ids: [], cases: plan.ids.map(id => ({ id, assertions: 1, renderers: ['gpu'],
    argumentClaims: ['args:' + argumentsById.get(id)], reached: requiredReads[id] ?? Object.keys(interactions[id] ?? {}), status: 'passed', app: expectedApp(id) })) };
  const result = { plan, suites, gate: { passed: true }, targets: plan.targets.map(t => ({ ...t, first })) };
  verifySource(result, 'sha');
  assert.throws(() => verifySource(result, 'stale'));
  first.cases.pop();
  assert.throws(() => verifySource(result, 'sha'));
  result.targets.pop();
  assert.throws(() => verifySource(result, 'sha'));
});

test('source selection ignores cancellations, never newer failures or unrelated manual runs', () => {
  const check = (branch, runs) => spawnSync('bash', ['-c', `
    git() { echo commit; }
    gh() {
      if [[ "$1" == api ]]; then
        [[ "$2" == *'head_sha=commit&per_page='* ]] || return 1
        echo "$RUNS"
      else
        [[ "$*" == 'run download 12 --name showcase-quality-2 --dir '* ]]
      fi
    }
    node() { [[ "$1" == scripts/automation/release-source.mjs && "$3" == commit ]]; }
    source scripts/automation/release-source.sh
  `], {
    encoding: 'utf8',
    env: { PATH: process.env.PATH, RUNS: JSON.stringify({ workflow_runs: runs }),
      GITHUB_REF_NAME: branch, GITHUB_REPOSITORY: 'owner/repo', GITHUB_SERVER_URL: 'https://example.org' },
  });
  const push = { id: 12, run_attempt: 2, event: 'push', conclusion: 'success' };
  const nightly = { ...push, id: 13, event: 'schedule', conclusion: 'cancelled' };
  const manual = { ...push, event: 'workflow_dispatch', head_branch: 'patch/041' };
  const result = check('main', [nightly, push]);
  assert.equal(result.status, 0, result.stderr);
  assert.match(result.stdout, /runs\/12\/attempts\/2/);
  assert.equal(check('main', [{ ...nightly, conclusion: 'failure' }, push]).status, 1);
  assert.equal(check('patch/041', [manual]).status, 0);
  assert.equal(check('patch/042', [manual]).status, 1);
  assert.equal(check('main', [{ ...manual, head_branch: 'main' }]).status, 1);
  assert.equal(check('main', [nightly]).status, 1);
  // The API lists by creation time, even when an older run was just rerun.
  for (const conclusion of ['failure', null]) {
    const rerun = { ...push, id: 10, updated_at: '2026-01-02T00:00:00Z', conclusion };
    assert.equal(check('main', [{ ...push, updated_at: '2026-01-01T00:00:00Z' }, rerun]).status, 1);
  }
});
