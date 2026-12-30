import { test } from 'node:test';
import assert from 'node:assert/strict';
import { createWorld, installFakeHost } from '../../../../../packages/lingxia-test/tests/helpers/fake-host.mjs';
import { test as spec } from '@lingxia/test';
import { reset, run } from '@lingxia/test/runner';
import { evidence, interactions, interactive, view } from '../scripts/public-surface.mjs';

test('every interactive element has a designated action', () => {
  const targets = Object.values(interactions).flatMap(Object.keys);
  for (const tag of interactive) assert.ok(targets.includes(tag), tag);
  for (const tag of targets) assert.ok(view.includes(tag), tag);
  // Layout, paint and text runs have wire checks but no direct input requirement.
  assert.deepEqual(view.filter(tag => !targets.includes(tag)),
    ['view:image', 'view:page', 'view:span', 'view:text', 'view:vector', 'view:view']);
});

test('the runner records the requested editor and slider independently', async t => {
  t.after(() => {
    reset();
    delete globalThis.__LINGXIA_AUTOMATION_HOST__;
    delete globalThis.lx;
  });
  const world = createWorld({ appId: 'lingxia-showcase' });
  world.gestureHost.inputs = ['touch'];
  world.add({ testId: 'lab-controls-volume', rect: { left: 100, top: 200, width: 50, height: 40 }, inViewport: true });
  world.add({ testId: 'lab-controls-notes', value: '', inViewport: true });
  spec('controls', { id: 'VIEW-CONTROLS-001', covers: ['view:slider', 'view:textarea'] }, async t => {
    await t.app.view.testId('lab-controls-notes').fill('hello');
    await t.app.view.drag(t.app.view.testId('lab-controls-volume'), { dx: 30, dy: 0 });
  });
  installFakeHost(world);
  const { cases } = await run();
  assert.equal(cases[0].status, 'passed', JSON.stringify(cases[0].error));
  assert.deepEqual(evidence(cases), ['view:slider', 'view:textarea']);
  cases[0].steps = cases[0].steps.filter(s => s.name !== 'gesture.drag');
  assert.deepEqual(evidence(cases), ['view:textarea']);
});
