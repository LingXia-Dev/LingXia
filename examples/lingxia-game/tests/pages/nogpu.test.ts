import { expect, test } from '@lingxia/test';

// Without an adapter, or with an adapter that cannot give a device, each game shows its
// "needs a newer device" screen instead of a blank canvas, and its button leads back.
for (const refuse of ['adapter', 'device'] as const) {
  for (const page of ['pond', 'coaster', 'marble', 'planet'] as const) {
    test(`${page} without a WebGPU ${refuse}`, { start: { page: 'home' } }, async (t) => {
      const view = t.app.view;
      await view.refuseWebGPU(refuse);
      await view.testId(`home-${page}`).click();
      await expect(view.testId(page)).toHaveAttribute('data-state', 'unsupported', { timeout: 20_000 });
      await expect(view.testId('needs-gpu')).toBeVisible();
      await view.testId('needs-gpu-back').click();
      await expect(view.testId('home-pond')).toBeVisible();
    });
  }
}

test('home marks all four games unavailable without a WebGPU adapter', { start: { page: 'home' } }, async (t) => {
  const view = t.app.view;
  await view.refuseWebGPU('adapter');
  // A fresh home asks again; pushed, since unloading the refusing page lifts the refusal.
  await t.app.logic.eval(async ({ lx }) => { await lx.nav.go({ page: 'home' }); });
  await expect(view.testId('home-unavailable')).toHaveCount(4, { timeout: 10_000 });
  await expect(view.testId('home-pond')).toBeDisabled();
  await expect(view.testId('home-planet')).toBeDisabled();
  await expect(view.testId('home-marble')).toBeDisabled();
  await expect(view.testId('home-coaster')).toBeDisabled();
});

test('a game opened directly leads back to the list', { start: { page: 'pond' } }, async (t) => {
  const view = t.app.view;
  await view.refuseWebGPU('adapter');
  // A fresh pond as the only page: nothing below it to go back to.
  await t.app.logic.eval(async ({ lx }) => { await lx.nav.reset({ page: 'pond' }); });
  await expect(view.testId('pond')).toHaveAttribute('data-state', 'unsupported', { timeout: 20_000 });
  await view.testId('needs-gpu-back').click();
  await expect(view.testId('home-pond')).toBeVisible();
});
