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

test('gate requires every planned job, case, exact selection and a verified outcome', () => {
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

test('earlier failures are warnings and never complete the current run', () => {
  const old = clean();
  old.source = 'previous';
  old.targets[0].results['TODO-001'] = 'flaky';
  assert.match(assess(clean(), [old]).warnings.join(), /TODO-001 previously failed/);
  old.targets[0].results['TODO-001'] = 'passed';
  old.targets[0].first.failures = 1;
  assert.match(assess(clean(), [old]).warnings.join(), /earlier suite failure/);
  old.targets[0].first = { problem: 'interrupted or run error' };
  old.targets[0].results['TODO-001'] = 'incomplete';
  assert.ok(assess(clean(), [old]).passed);
  old.targets[0].first = { problem: 'no report' };
  assert.ok(assess(clean(), [old]).passed);
  old.plan.sha = 'different';
  assert.ok(assess(clean(), [old]).passed);
  const missing = clean();
  missing.targets.length = 0;
  assert.equal(assess(missing, [clean()]).passed, false);
});

test('only a complete desktop retry can recover every failure, including cases outside the plan', () => {
  const app = 'lingxia-showcase';
  const ids = ['TODO-001', 'other'];
  const retry = { ids, failures: 0, total: 2, cases: ids.map(id => ({ id, app, status: 'passed' })) };
  const first = { ids: [], failures: 2, cases: ids.map(id => ({ id, app, status: 'failed' })) };
  const check = (patch = {}, platform = 'windows', initial = first) => {
    const target = { platform, shard: '' };
    const plan = { sha: 'head', ids: [ids[0]], suites: [], targets: [target] };
    const result = summarize(plan, [{ ...target, sha: plan.sha, first: initial, retry: { ...retry, ...patch } }]);
    return assess(result);
  };
  const gate = check();
  assert.ok(gate.passed);
  assert.match(gate.warnings.join(), /passed on retry/);
  assert.ok(check({}, 'macos').passed);
  assert.ok(!check({}, 'android').passed);
  assert.ok(!check({}, 'windows', { ...first, problem: 'interrupted or run error' }).passed);
  for (const patch of [
    { problem: 'no report' }, { failures: 1 }, { flaky: 1 }, { ids: ['another', 'other'] },
    { ids: [ids[0]], total: 1, cases: retry.cases.slice(0, 1) },
    { cases: [retry.cases[0], retry.cases[0]] },
    ...[{ app: 'wrong' }, { status: 'skipped' }, { status: 'xfail' }].map(change =>
      ({ cases: [retry.cases[0], { ...retry.cases[1], ...change }] })),
  ]) assert.ok(!check(patch).passed, JSON.stringify(patch));
});
