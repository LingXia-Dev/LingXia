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
