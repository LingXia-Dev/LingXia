import { expect, test } from '@lingxia/test';
import { SHOWCASE_APP_ID } from '@lingxia/test/showcase/helpers/app.js';
import { bindFixture, eventually } from '@lingxia/test/showcase/helpers/poll.js';
import { hostDesktopWindow, notDesktop } from './only.js';

test.configure({ skip: notDesktop });

test('minimizing the host window hides the lxapp and restoring it shows it again', {
  id: 'DESKTOP-APP-LIFECYCLE-001',
  covers: ['App.onHide', 'App.onShow'],
  app: SHOWCASE_APP_ID,
  timeout: 60_000,
}, async (t) => {
  const { app, defer } = bindFixture(t, 'DESKTOP-APP-LIFECYCLE-001');
  const desktop = t.automation.desktop;
  const host = await hostDesktopWindow(t.automation);
  if (!host) throw new Error('the host window is not on the desktop');
  // A later spec lays out against a window in front.
  defer(async () => {
    await desktop.window.restore({ window: host.id }).catch(() => undefined);
    await desktop.window.raise({ window: host.id }).catch(() => undefined);
  });

  const lifecycle = () => app.logic.eval(() => {
    const counts = (globalThis as unknown as {
      showcaseAppState?: { lifecycle?: { shows?: number; hides?: number; last?: string } };
    }).showcaseAppState?.lifecycle;
    return { shows: counts?.shows ?? 0, hides: counts?.hides ?? 0, last: counts?.last ?? '' };
  });
  const before = await lifecycle();

  await desktop.window.minimize({ window: host.id });
  const hidden = await eventually(lifecycle, (now) => now.hides > before.hides, {
    describe: 'App onHide after minimizing the host window',
  });
  expect(hidden.last).toBe('hide');
  // Minimizing is one transition, however many window messages report it.
  expect(hidden.hides).toBe(before.hides + 1);
  expect(hidden.shows).toBe(before.shows);

  await desktop.window.restore({ window: host.id });
  const shown = await eventually(lifecycle, (now) => now.shows > hidden.shows, {
    describe: 'App onShow after restoring the host window',
  });
  expect(shown.last).toBe('show');
  expect(shown.shows).toBe(hidden.shows + 1);
  expect(shown.hides).toBe(hidden.hides);
});
