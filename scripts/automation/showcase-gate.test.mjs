import assert from 'node:assert/strict';
import { test } from 'node:test';
import { assess } from './showcase-gate.mjs';
import { makePlan } from './showcase-plan.mjs';
import { summarize } from './showcase-results.mjs';

function clean() {
  const plan = makePlan('head', ['examples/lingxia-showcase/tests/todo-page.test.mjs']);
  plan.selected = plan.ids;
  const first = { ids: plan.ids, cases: plan.ids.map(id => ({ id, app: 'lingxia-showcase', status: 'passed' })) };
  return summarize(plan, plan.targets.map(target => ({ ...target, sha: plan.sha, first: structuredClone(first) })),
    { logic: 'success', pages: 'success', view: 'success' });
}

test('gate requires every planned job, case, exact selection and a clean first attempt', () => {
  assert.ok(assess(clean()).passed);
  for (const change of [
    r => r.targets.pop(), r => delete r.suites.pages, r => r.suites.logic = 'skipped',
    r => r.targets[0].results['TODO-001'] = 'skipped', r => r.targets[0].first.ids = [],
    r => r.targets[0].first.failures = 1, r => r.targets[0].first.flaky = 1,
    r => r.targets[0].retry = { failures: 0 }, r => r.targets[0].first.problem = 'partial',
  ]) {
    const result = clean();
    change(result);
    assert.equal(assess(result).passed, false, String(change));
  }
});

test('earlier failures persist for the same revision and never complete the current run', () => {
  const old = clean();
  old.source = 'previous';
  old.targets[0].results['TODO-001'] = 'flaky';
  assert.match(assess(clean(), [old]).problems.join(), /TODO-001 previously failed/);
  old.targets[0].results['TODO-001'] = 'passed';
  old.targets[0].first.failures = 1;
  assert.match(assess(clean(), [old]).problems.join(), /earlier suite failure/);
  old.targets[0].first = { problem: 'interrupted or run error' };
  old.targets[0].results['TODO-001'] = 'incomplete';
  assert.equal(assess(clean(), [old]).passed, false);
  old.targets[0].first = { problem: 'no report' };
  assert.ok(assess(clean(), [old]).passed);
  old.plan.sha = 'different';
  assert.ok(assess(clean(), [old]).passed);
  const missing = clean();
  missing.targets.length = 0;
  assert.equal(assess(missing, [clean()]).passed, false);
});
