import { expect, test } from '@lingxia/test';
import type { PageDefinition } from '@lingxia/logic/page';
import { CONFORMANCE_APP_ID } from './conformance.js';

interface ReplaceEvent {
  event: 'load' | 'unload';
  inst: number;
  step?: string;
  initialCount?: number;
}

interface SpecReplaceData {
  inst: number;
  step: string;
  logicCount: number;
  events: ReplaceEvent[];
}

test.configure({ app: CONFORMANCE_APP_ID });

test('same-page replace creates a fresh GPU View and Logic instance', {
  id: 'NAV-REPLACE-SELF-001',
  covers: ['lx.nav.go'],
  start: { page: 'spec-replace', params: { step: 'first' } },
}, async (t) => {
  const app = t.app;
  const view = app.view;
  await expect(view.testId('spec-replace')).toBeVisible();
  await expect(view.testId('spec-replace-step')).toHaveText('first');
  const firstInst = Number(await view.testId('spec-replace-inst').textContent());
  expect(firstInst).toBeGreaterThan(0);

  // Mutate both View hook state and Logic page.data before replacing.
  await view.testId('spec-replace-bump-local').click();
  await expect(view.testId('spec-replace-local-count')).toHaveText('1');
  await view.testId('spec-replace-bump-logic').click();
  await expect(view.testId('spec-replace-logic-count')).toHaveText('2');

  // Replace the current page with itself and new params.
  await view.testId('spec-replace-go').click();

  await expect(view.testId('spec-replace-step')).toHaveText('replaced', { timeout: 5_000 });
  await expect(view.testId('spec-replace')).toBeVisible();
  await expect(view.testId('spec-replace-local-count')).toHaveText('0');
  await expect(view.testId('spec-replace-logic-count')).toHaveText('1');

  const secondInst = Number(await view.testId('spec-replace-inst').textContent());
  expect(secondInst).toBeGreaterThan(firstInst);

  // Verify the new page actually presented a frame (not blank / white screen).
  // `lastPresentAt` is relative to this page instance's open time, so a non-null
  // value on the replaced instance proves it has presented.
  const afterMetrics = await t.waitFor(() => app.metrics({ page: 'spec-replace' }), {
    until: m => m.lastPresentAt !== null,
    timeout: 5_000,
  });
  expect(afterMetrics.lastPresentAt).not.toBeNull();

  // Verify lifecycle order: old instance unloaded, new instance loaded once from initial data.
  const page = await app.page<PageDefinition<SpecReplaceData>>({ name: 'spec-replace' });
  const data = await page.data();
  const tail = data.events.slice(-3);
  expect(tail).toEqual([
    { event: 'load', inst: firstInst, step: 'first', initialCount: 0 },
    { event: 'unload', inst: firstInst },
    { event: 'load', inst: secondInst, step: 'replaced', initialCount: 0 },
  ]);
});
