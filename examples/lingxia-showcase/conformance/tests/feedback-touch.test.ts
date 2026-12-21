import { expect, test, type Fixture } from '@lingxia/test';

// A press on the feedback layer, injected at window points: the platform's input dispatch routes
// it as it routes a finger or the mouse, so a layer the system passes over fails here as it does
// for the user. An automation click reaches the layer through its semantics and would not.

type Point = [number, number];

/** The window point at the centre of a feedback-layer element once it has settled. Skips where
 *  the host cannot report its window, or the layer covers only part of it (a desktop page card),
 *  so the layer's points are not window points. */
async function layerPoint(t: Fixture, testId: string): Promise<Point> {
  const element = t.app.feedback.view.testId(testId);
  await element.first().waitFor({ state: 'visible', timeout: 30_000 });
  // A sheet slides in from below; its box is only where a finger lands once the entrance ends.
  await t.app.feedback.view.settled();
  const window = await t.app.chrome.viewport().catch(() => null);
  if (!window) t.skip('the host does not report its window, so a layer point cannot be placed in it');
  const layer = await t.app.feedback.view.testId('lx-feedback').boundingBox().catch(() => null);
  if (layer && (Math.abs(layer.width - window!.width) > 1 || Math.abs(layer.height - window!.height) > 1)) {
    t.skip('the feedback layer covers part of the window (a desktop page card); window points are offset there');
  }
  const box = await element.first().boundingBox();
  return [box.x + box.width / 2, box.y + box.height / 2];
}

async function tapWindow(t: Fixture, at: Point) {
  try {
    await t.app.gesture.tap(at);
  } catch (error) {
    if ((error as { code?: string }).code === 'E_NOT_SUPPORTED') t.skip('the host cannot inject input');
    throw error;
  }
}

async function pressOnLayer(t: Fixture, testId: string) {
  await tapWindow(t, await layerPoint(t, testId));
}

test('a press answers an action sheet item and its Cancel on the feedback layer', {
  id: 'UI-FEEDBACK-PRESS-001', covers: ['lx.ui.actionSheet'],
  start: { page: 'ui', params: { type: 'actionsheet' } },
}, async (t) => {
  const app = t.app;
  const picked = app.logic.eval(({ lx }) =>
    lx.ui.actionSheet({ items: ['View Details', 'Send Email'].map((label) => ({ id: label, label })) }));
  await pressOnLayer(t, 'lx-action-sheet-item-1');
  const selected = await picked;
  expect(selected.status === 'ok' ? selected.id : selected.status).toBe('Send Email');
  await expect(app.feedback.view.testId('lx-action-sheet')).toHaveCount(0, { timeout: 10_000 });

  const dismissed = app.logic.eval(({ lx }) =>
    lx.ui.actionSheet({ items: ['One', 'Two'].map((label) => ({ id: label, label })) }));
  await pressOnLayer(t, 'lx-action-sheet-cancel');
  expect((await dismissed).status).toBe('canceled');
  await expect(app.feedback.view.testId('lx-action-sheet')).toHaveCount(0, { timeout: 10_000 });
});

test('a press answers a confirm with its confirm and its cancel button on the feedback layer', {
  id: 'UI-FEEDBACK-PRESS-002', covers: ['lx.ui.confirm'],
  start: { page: 'ui', params: { type: 'modal' } },
}, async (t) => {
  const app = t.app;
  const confirmed = app.logic.eval(({ lx }) => lx.ui.confirm('Press', { message: 'Confirm with a press' }));
  await pressOnLayer(t, 'lx-modal-confirm');
  expect(await confirmed).toBe(true);
  await expect(app.feedback.view.testId('lx-modal')).toHaveCount(0, { timeout: 10_000 });

  const declined = app.logic.eval(({ lx }) => lx.ui.confirm('Press', { message: 'Cancel with a press' }));
  await pressOnLayer(t, 'lx-modal-cancel');
  expect(await declined).toBe(false);
  await expect(app.feedback.view.testId('lx-modal')).toHaveCount(0, { timeout: 10_000 });
});

test('a press on an alert\'s button closes it on the feedback layer', {
  id: 'UI-FEEDBACK-PRESS-003', covers: ['lx.ui.alert'],
  start: { page: 'ui', params: { type: 'modal' } },
}, async (t) => {
  const app = t.app;
  const closed = app.logic.eval(async ({ lx }) => { await lx.ui.alert('Press', { message: 'Close with a press' }); return 'closed'; });
  await pressOnLayer(t, 'lx-modal-confirm');
  expect(await closed).toBe('closed');
  await expect(app.feedback.view.testId('lx-modal')).toHaveCount(0, { timeout: 10_000 });
});

test('a modal toast keeps a press from the page beneath, a plain toast lets it through', {
  id: 'UI-FEEDBACK-PRESS-004', covers: ['lx.ui.toast'],
  start: { page: 'ui', params: { type: 'toast' } },
  requires: { input: ['touch', 'mouse'] },
}, async (t) => {
  const app = t.app;
  const page = await app.page({ name: 'ui' });
  const box = page.view.testId('toast-modal');
  await box.waitFor({ state: 'visible', timeout: 30_000 });
  // Checked resolves at once; unchecked waits out the short timeout.
  const checked = () => expect(box).toBeChecked({ timeout: 300 }).then(() => true, () => false);
  const shown = () => expect(app.feedback.view.testId('lx-toast')).toBeVisible({ timeout: 10_000 });

  // A locator click is a real press: the host asks its own dispatch who takes it, and a modal
  // toast's layer does, so the click is refused as covered; a host that cannot tell presses
  // anyway and the layer swallows it.
  const modalBefore = await checked();
  await app.logic.eval(({ lx }) => { (globalThis as any).pressToast = lx.ui.toast('Blocking', { modal: true, durationMs: 20_000 }); return 'shown'; });
  await shown();
  const refused = await box.click({ timeout: 2_000 }).then(() => null, (error: Error) => error);
  if (refused) expect(refused.message).toMatch(/covered: .* is under feedback/);
  expect(await checked(), 'a modal toast keeps the press from the page').toBe(modalBefore);
  await app.logic.eval(() => { (globalThis as any).pressToast.dismiss(); return 'dismissed'; });
  await expect(app.feedback.view.testId('lx-toast')).toHaveCount(0, { timeout: 10_000 });

  const plainBefore = await checked();
  await app.logic.eval(({ lx }) => { (globalThis as any).pressToast = lx.ui.toast('Passing', { durationMs: 20_000 }); return 'shown'; });
  await shown();
  await box.click();
  await expect.poll(() => checked(), { timeout: 5_000, message: 'a plain toast lets the press reach the page' }).toBe(!plainBefore);
  await app.logic.eval(() => { (globalThis as any).pressToast.dismiss(); return 'dismissed'; });
});
