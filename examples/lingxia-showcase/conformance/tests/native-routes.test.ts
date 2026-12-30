import { expect, test } from '@lingxia/test';
import { SHOWCASE_APP_ID } from '@lingxia/test/showcase/helpers/app.js';
import { inLanguage, recordLanguageFrame } from './language';

// The native page calls notes.* routes in native/src/notes.rs: a call, an app error, a stream.
test('native routes: call, app error, and stream result', {
  id: 'NATIVE-ROUTES-001',
  app: SHOWCASE_APP_ID,
  start: { page: 'native' },
}, async (t) => {
  // The status lines are the app's own English words.
  await inLanguage(t, 'en-US');
  const view = t.app.view;
  await t.step('an empty title fails with the app code', async () => {
    await view.testId('native-add').click();
    await expect(view.testId('native-status')).toHaveText('EMPTY_TITLE: a note needs a title');
  });
  await t.step('a call returns the new note', async () => {
    await view.testId('native-title').fill('Buy milk');
    await view.testId('native-add').click();
    await expect(view.testId('native-status')).toContainText('Added note');
  }).finally(() => recordLanguageFrame(t, view.testId('native-status')));
  await t.step('a missing note fails with NOT_FOUND and its id', async () => {
    await view.testId('native-missing').click();
    await expect(view.testId('native-status')).toContainText('NOT_FOUND: no note');
  });
  await t.step('the stream reports progress and returns the text', async () => {
    await view.testId('native-export').click();
    await expect(view.testId('native-status')).toHaveText('Export finished');
    await expect(view.testId('native-exported')).toContainText('Buy milk');
  });
  await t.step('a native extension the host links answers', async () => {
    await view.testId('native-echo').click();
    await expect(view.testId('native-echoed')).toContainText('hello from Logic');
  });
});

// routes.rs sits in a private module: `lingxia::host!` must still register its routes.
test('a route in a private module is registered on this platform', {
  id: 'NATIVE-ROUTES-002',
  app: SHOWCASE_APP_ID,
  start: { page: 'native' },
}, async (t) => {
  const result = await t.app.logic.eval(async ({ currentPage }) => {
    const page = currentPage() as { native?: { showcase?: { ping(): Promise<string>; uptime(): Promise<number> } } } | undefined;
    const showcase = page?.native?.showcase;
    if (!showcase) throw new Error('no generated showcase native client on currentPage');
    return { ping: await showcase.ping(), uptime: await showcase.uptime() };
  });
  expect(result.ping).toBe('pong');
  expect(typeof result.uptime).toBe('number');
});
