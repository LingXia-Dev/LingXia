import { expect, test } from '@lingxia/test';
import { SHOWCASE_APP_ID } from '@lingxia/test/showcase/helpers/app.js';

test('a phone page float preserves local state, replies to its opener and releases its key', {
  id: 'PAGE-FLOAT-LIFE-001', app: SHOWCASE_APP_ID, start: { page: 'home' },
  covers: ['PageSurface.kind', 'PageSurface.placement', 'PageSurface.visible', 'PageSurface.closed',
    'PageSurface.show', 'PageSurface.hide', 'PageSurface.onMessage', 'PageSurface.opened',
    'PageSurface.alive', 'PageHandle.close', 'lx.nav.open', 'lx.nav.surface'],
}, async t => {
  if (!['android', 'ios', 'harmony'].includes(t.arg('platform') ?? '')) return t.skip('mobile hosts');
  const key = 'phone-float-' + Date.now();
  const { app } = t;
  t.defer(() => app.logic.eval(async ({ lx }, key) => {
    const page = lx.nav.surface(key);
    if (page?.kind === 'page') await page.close();
    await lx.storage.delete(key);
  }, key));
  await expect(app.view.testId('home-page')).toBeVisible();
  const opened = await app.logic.eval(async ({ lx }, key) => {
    const page = lx.nav.open({ page: 'surface', params: { fixture: key } }, { placement: 'float', key });
    page.onMessage(message => lx.storage.set(key, message));
    await page.opened;
    return [page.kind, page.placement, page.visible.get(), page.alive];
  }, key);
  expect(opened).toEqual(['page', 'float', true, true]);
  const surface = (await app.page({ name: 'surface' })).view;
  await expect(surface.testId('surface-query')).toHaveText('fixture=' + key);
  await expect(surface.testId('surface-message')).toBeAttached();
  await surface.testId('surface-increment').click();
  await expect(surface.testId('surface-counter')).toHaveText('1');
  const visibility = await app.logic.eval(async ({ lx }, key) => {
    const page = lx.nav.surface(key);
    if (page?.kind !== 'page') throw new Error('missing page handle');
    await page.hide();
    const hidden = [page.visible.get(), page.alive];
    await page.show();
    page.send({ ping: key });
    return [...hidden, page.visible.get(), page.alive];
  }, key);
  expect(visibility).toEqual([false, true, true, true]);
  await expect(surface.testId('surface-counter')).toHaveText('1');
  // The counter is local View state. Verify the restored opener independently.
  await expect(surface.testId('surface-inbound')).toHaveText(JSON.stringify({ ping: key }));
  await expect(surface.testId('surface-message')).toBeAttached();
  await surface.testId('surface-message').scrollIntoView();
  await surface.testId('surface-message').fill(key);
  await surface.testId('surface-send-message').click();
  await expect.poll(() => app.logic.eval(async ({ lx }, key) => {
    const reply = await lx.storage.get(key) as { message?: string } | undefined;
    return [reply?.message ?? null, lx.nav.surface(key) == null];
  }, key)).toEqual([key, true]);

  const closed = await app.logic.eval(async ({ lx }, key) => {
    const page = lx.nav.open({ page: 'surface' }, { placement: 'float', key });
    await page.opened;
    await page.close();
    const event = await page.closed;
    await page.close();
    try { await page.show(); return ['unexpectedly restored']; }
    catch (error) {
      return [event.reason, page.alive, lx.nav.surface(key) == null, (error as { code: string }).code];
    }
  }, key);
  expect(closed).toEqual(['api', false, true, 'E_INVALID_STATE']);
  if (t.arg('platform') === 'ios') {
    // Keep the host error observer on the originating case through the native
    // mount retry window (40 × 50 ms). A closed float must not report a timeout.
    await new Promise<void>(resolve => setTimeout(resolve, 2500));
    await expect(app.view.testId('home-page')).toBeVisible();
  }
});
