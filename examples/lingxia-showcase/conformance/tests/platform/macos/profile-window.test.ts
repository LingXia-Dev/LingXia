import { expect, test } from '@lingxia/test';
import { SHOWCASE_APP_ID } from '@lingxia/test/showcase/helpers/app.js';
import { hostDesktopWindow } from '../desktop/only.js';

const platform = globalThis.__LINGXIA_AUTOMATION_HOST__?.control?.platform?.toLowerCase();

test('switching isolated profiles reopens the lxapp in the same macOS host window', {
  id: 'MACOS-PROFILE-WINDOW-001', app: SHOWCASE_APP_ID, start: { page: 'home' },
  skip: platform && platform !== 'macos' ? 'macOS only' : undefined,
  covers: ['DesktopDriver.windows', 'ProfileDriver.checkpoint', 'ProfileDriver.restore'],
}, async t => {
  const session = async () => {
    const info = (await t.automation.lxapps.list()).find(item => item.appId === SHOWCASE_APP_ID);
    if (!info) throw new Error('Showcase session missing');
    return info.sessionId;
  };
  const host = await hostDesktopWindow(t.automation);
  if (!host) throw new Error('Showcase host window missing');
  const initial = await session();
  const checkpoint = await t.app.profile.checkpoint();
  t.defer(() => t.app.profile.drop(checkpoint));

  const reopened = await session();
  expect(reopened).not.toBe(initial);
  expect((await hostDesktopWindow(t.automation))?.id).toBe(host.id);
  await t.app.profile.restore(checkpoint);
  expect(await session()).not.toBe(reopened);
  expect((await hostDesktopWindow(t.automation))?.id).toBe(host.id);
  await expect(t.app.view.testId('home-name')).toBeEnabled();
});
