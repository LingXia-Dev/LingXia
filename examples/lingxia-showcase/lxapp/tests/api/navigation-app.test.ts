import { expect, test } from '@lingxia/test';
import type { appState } from '../../logic/app.js';
import type { LxAppRuntimeInfo } from '@lingxia/logic/automation';
import { SHOWCASE_APP_ID } from '@lingxia/test/showcase/helpers/app.js';
import { waitForCurrentPageVisible } from '@lingxia/test/showcase/helpers/page.js';
import { bindFixture, eventually } from '@lingxia/test/showcase/helpers/poll.js';

const CHAT_APP_ID = 'lingxia-showcase-web';

const isOpen = (list: readonly LxAppRuntimeInfo[], appid: string): boolean => (
  list.some((row) => row.appId === appid && row.status === 'opened')
);

/**
 * The host bundles lingxia-showcase-web beside the Showcase, so a cross-lxapp hop needs
 * no fixture — but only where the hop is reversible. On Windows
 * `navigateBackApp` leaves the target current instead of returning to the
 * caller, and the desktop suite composes that same chat lxapp into its
 * workspaces, so a half-finished hop poisons every case after it. The contract
 * is proven where it holds and the desktop gap is tracked as
 * PEND-NAVAPP-DESKTOP-001.
 */
const platform = globalThis.__LINGXIA_AUTOMATION_HOST__?.control?.platform?.toLowerCase();
test.configure({ skip: platform === 'android' ? undefined : 'Android only' });

test('hop to the bundled chat lxapp and back', {
  id: 'NAV-APP-001',
  covers: ['App.onLaunch', 'App.onShow', 'App.onHide', 'lx.nav.go', 'lx.nav.leaveApp', 'LxAppManager.list', 'LxAppManager.current'],
  app: SHOWCASE_APP_ID,
  timeout: 60_000,
  reason: 'navigateBackApp does not return to the caller on Windows, and the hop disturbs the chat lxapp the desktop workspace cases reuse',
}, async (t) => {
  const { app, namespace, defer } = bindFixture(t, 'NAV-APP-001');
  const manager = t.automation.lxapps;
  const rows = (): Promise<readonly LxAppRuntimeInfo[]> => manager.list();
  const lifecycle = () => app.logic.eval(({ appInstance }) => {
    const instance = appInstance() as unknown as { state: typeof appState } | null;
    if (!instance) throw new Error('App instance missing');
    // The counts only: the last launch options are not JSON.
    const { lastShow: _lastShow, ...counts } = instance.state.lifecycle;
    return counts;
  });

  const currentApp = async (): Promise<string> => (await manager.current()).appId;

  // A navigation another case scheduled but did not wait for can land here and
  // take the route back, so settle on home rather than assuming one relaunch wins.
  await eventually(
    async () => {
      const current = await app.nav.current().catch(() => null);
      if (current?.name === 'home' && current.current) return 'home';
      await app.nav.reset({ page: 'home' }).catch(() => undefined);
      return current?.name ?? 'unknown';
    },
    (name) => name === 'home',
    { describe: 'home to stay the current page before the hop', timeoutMs: 30_000 },
  );
  await waitForCurrentPageVisible(app, 'home', '[data-testid="home-page"]');
  defer(async () => {
    if (isOpen(await rows(), CHAT_APP_ID)) {
      await manager.close({ app: CHAT_APP_ID }).catch(() => undefined);
    }
    await eventually(currentApp, (appid) => appid === SHOWCASE_APP_ID, {
      describe: 'showcase to be current again after cleanup',
    });
  });

  // An earlier spec may have left chat parked; start from a closed target so
  // this proves an open, not a switch to something already running.
  if (isOpen(await rows(), CHAT_APP_ID)) {
    await manager.close({ app: CHAT_APP_ID });
    await eventually(rows, (list) => !isOpen(list, CHAT_APP_ID), { describe: 'parked chat to close first' });
  }
  const baseline = await lifecycle();
  expect(baseline.launches).toBe(1);
  // Dev hot reload recreates Logic without reopening the retained host view.
  // Compare visibility deltas; the real hop below must deliver hide then show.
  // Recreating pages must not relaunch or hide/show the App instance.
  // The relaunch shows a new home page, so only App-level counts stay put.
  const appLevel = ({ launches, shows, hides }: typeof baseline) => ({ launches, shows, hides });
  await app.nav.reset({ page: 'home' });
  expect(appLevel(await lifecycle())).toEqual(appLevel(baseline));
  await app.nav.go({ page: 'ui' });
  // The reset showed a new home and the push hid it. Home stays hidden under
  // ui for the hop, so the hop moves only the App counts.
  const atUi = { ...baseline, pageShows: baseline.pageShows + 1, pageHides: baseline.pageHides + 1 };
  await expect.poll(lifecycle).toEqual(atUi);

  const stateKey = `__lingxiaNavApp_${namespace.replace(/-/g, '_')}`;
  defer(async () => {
    await app.logic.eval((_scope, key) => {
      delete (globalThis as Record<string, unknown>)[key];
    }, stateKey).catch(() => undefined);
  });

  await t.step('navigateToApp makes the target current and keeps the caller alive', async () => {
    // Fire without awaiting: the promise settles after the main switches away
    // from the caller, which is the transition this eval is part of. Keep the
    // rejection, so a failure names the cause instead of just timing out.
    await app.logic.eval(({ lx }, key, appId) => {
      type Settled = { ok: boolean; code?: string; message?: string };
      const state: { settled: Settled | null } = { settled: null };
      (globalThis as Record<string, unknown>)[key] = state;
      lx.nav.go({ app: appId })
        .then(() => { state.settled = { ok: true }; })
        .catch((error: { code?: string; message?: string } | null) => {
          state.settled = { ok: false, code: error?.code ?? '', message: String(error?.message) };
        });
      return 'scheduled';
    }, stateKey, CHAT_APP_ID);
    await eventually(
      async () => ({
        current: await currentApp(),
        settled: await app.logic.eval((_scope, key) => {
          const state = (globalThis as Record<string, unknown>)[key] as
            { settled: { ok: boolean; code?: string; message?: string } | null } | undefined;
          return state?.settled ?? null;
        }, stateKey),
      }),
      ({ current, settled }) => current === CHAT_APP_ID || (settled !== null && !settled.ok),
      { describe: 'chat to become the current lxapp', timeoutMs: 20_000 },
    ).then(({ settled }) => {
      if (settled && !settled.ok) throw new Error(`navigateToApp rejected: ${settled.code} ${settled.message}`);
    });
    const list = await rows();
    expect(isOpen(list, CHAT_APP_ID)).toBe(true);
    // The caller is parked, not torn down.
    expect(isOpen(list, SHOWCASE_APP_ID)).toBe(true);
    await expect.poll(lifecycle).toEqual({ ...atUi, hides: atUi.hides + 1, last: 'hide' });
  });

  await t.step('guest cache APIs are refused', async () => {
    const chat = t.automation.lxapp(CHAT_APP_ID);
    await eventually(() => chat.logic.eval(() => true), (ready) => ready === true, {
      describe: 'chat Logic runtime to answer for cache presence',
      retryIf: () => true,
    });
    const refused = await chat.logic.eval(async ({ lx }) =>
      lx.control.cache.size().then(() => 'ok', (error: { code?: string }) => error.code));
    expect(refused).toBe('E_PERMISSION_DENIED');
  });

  await t.step('navigateBackApp from the target returns to the caller and closes the target', async () => {
    const chat = t.automation.lxapp(CHAT_APP_ID);
    await eventually(() => chat.logic.eval({ timeout: 20_000 }, () => true), (ready) => ready === true, {
      describe: 'chat Logic runtime to answer',
      timeoutMs: 20_000,
      retryIf: () => true,
    });
    await chat.logic.eval(({ lx }) => {
      void lx.nav.leaveApp();
      return 'scheduled';
    });
    await eventually(currentApp, (appid) => appid === SHOWCASE_APP_ID, {
      describe: 'showcase to be current again after navigateBackApp',
      timeoutMs: 20_000,
    });
    await eventually(rows, (list) => !isOpen(list, CHAT_APP_ID), {
      describe: 'chat to close after navigateBackApp',
      timeoutMs: 10_000,
    });
    await waitForCurrentPageVisible(app, 'ui', '[data-testid="ui-page"]');
  });

  const returned = { ...atUi, hides: atUi.hides + 1, shows: atUi.shows + 1, last: 'show' };
  await expect.poll(lifecycle).toEqual(returned);

  await t.step('navigateToApp rejects an unknown page name without leaving the caller', async () => {
    const rejected = await app.logic.eval(async ({ lx }, appId) => {
      try {
        await lx.nav.go({ app: appId, page: 'no-such-page' });
        return { ok: true };
      } catch (error) {
        return { ok: false, code: (error as { code?: string } | null)?.code };
      }
    }, CHAT_APP_ID);
    expect(rejected.ok).toBe(false);
    expect(rejected.code).toBe('E_NOT_FOUND');
    expect(await currentApp()).toBe(SHOWCASE_APP_ID);
    expect(await lifecycle()).toEqual(returned);
  });
});
