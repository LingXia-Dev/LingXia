import { expect, test, type Fixture } from '@lingxia/test';
import type { LxAppRuntimeInfo } from '@lingxia/logic/automation';
import { SHOWCASE_APP_ID } from '@lingxia/test/showcase/helpers/app.js';
import { eventually } from '@lingxia/test/showcase/helpers/poll.js';
import type { appState } from '../../../lxapp/logic/app.js';

// `lx.nav.open({ app }, { placement: 'sheet' })`: another lxapp rises as a bottom sheet over this
// one. Hosts with `nav.appSheet` run the sheet contract; hosts without it (desktop) open the app
// as usual, so a new platform's implementation is checked by the same file.

const CHAT = 'lingxia-showcase-web';
const GALLERY = 'liuli-gallery';
const LOG = '__lingxiaSheetLog';

type Opened = { kind: string; placement: string; alive: boolean; ms: number };
type Refused = { code: string; reason: string | null; message: string };

const pick = (opened: Opened, ...keys: (keyof Opened)[]) =>
  Object.fromEntries(keys.map((key) => [key, opened[key]]));

const isOpen = (list: readonly LxAppRuntimeInfo[], appid: string): boolean =>
  list.some((row) => row.appId === appid && row.status === 'opened');

async function supportsSheets(t: Fixture): Promise<boolean> {
  return t.app.logic.eval(({ lx }) => lx.supports('nav.appSheet'));
}

/** Open `app` from the showcase's Logic and keep its handle; the reasons it closed with land in a log.
 *  The first WebView of a run can take over 10 s on a slow machine. One that takes longer than 25 s
 *  fails, and closes once it opens, so it does not cover the tests after. */
function open(t: Fixture, app: string, options: Record<string, unknown>, page?: string): Promise<Opened> {
  return t.app.logic.eval({ timeout: 30_000 }, async ({ lx }, app, options, page, log) => {
    const g = globalThis as Record<string, unknown>;
    const reasons = (g[log] ??= {}) as Record<string, string[]>;
    const started = Date.now();
    const target = page ? { app, page } : { app };
    const sheet = lx.nav.open(target, options as { placement: 'sheet' });
    let late: ReturnType<typeof setTimeout> | undefined;
    await Promise.race([sheet.opened, new Promise<never>((_, reject) => {
      late = setTimeout(() => {
        void sheet.opened.then(() => sheet.close()).catch(() => undefined);
        reject(new Error(`${app} did not open in 25 s`));
      }, 25_000);
    })]).finally(() => { if (late !== undefined) clearTimeout(late); });
    const ms = Date.now() - started;
    void sheet.closed.then((event) => { (reasons[app] ??= []).push(event.reason); });
    (g[`${log}:${app}`] as unknown) = sheet;
    return { kind: sheet.kind, placement: sheet.placement, alive: sheet.alive, ms };
  }, app, options, page ?? '', LOG);
}

function reasons(t: Fixture, app: string): Promise<string[]> {
  return t.app.logic.eval((_scope, app, log) => {
    const all = (globalThis as Record<string, unknown>)[log] as Record<string, string[]> | undefined;
    return all?.[app] ?? [];
  }, app, LOG);
}

function closeHandle(t: Fixture, app: string): Promise<boolean> {
  return t.app.logic.eval(async (_scope, app, log) => {
    const sheet = (globalThis as Record<string, unknown>)[`${log}:${app}`] as
      { close(): Promise<void>; alive: boolean } | undefined;
    if (!sheet) throw new Error(`no handle for ${app}`);
    await sheet.close();
    return sheet.alive;
  }, app, LOG);
}

function refusal(t: Fixture, options: unknown, target: Record<string, unknown> = { app: CHAT }): Promise<Refused | null> {
  return t.app.logic.eval(async ({ lx }, options, target) => {
    try {
      await lx.nav.open(target as { app: string }, options as { placement: 'sheet' }).opened;
      return null;
    } catch (error) {
      const e = error as { code?: string; reason?: string; message?: string };
      return { code: e.code ?? '', reason: e.reason ?? null, message: String(e.message) };
    }
  }, options, target);
}

/** Drop the handles and close reasons a test kept, so the next one starts from an empty log. */
function forgetHandles(t: Fixture): Promise<void> {
  return t.app.logic.eval((_scope, log) => {
    for (const key of Object.keys(globalThis)) if (key.startsWith(log)) delete (globalThis as Record<string, unknown>)[key];
  }, LOG);
}

async function closeAll(t: Fixture): Promise<void> {
  const manager = t.automation.lxapps;
  for (const appid of [CHAT, GALLERY]) {
    if (isOpen(await manager.list(), appid)) await manager.close({ app: appid }).catch(() => undefined);
  }
  await eventually(() => manager.list(), (list) => !isOpen(list, CHAT) && !isOpen(list, GALLERY), {
    describe: 'the sheet lxapps to be closed',
  });
  await eventually(async () => (await manager.current()).appId, (appid) => appid === SHOWCASE_APP_ID, {
    describe: 'the showcase to be current',
  });
}

/** The middle band of the window shows the page, not an empty WebView. */
async function windowShowsContent(t: Fixture, what: string): Promise<void> {
  const window = await t.app.chrome.viewport();
  let last: { base64: string } | undefined;
  try {
    await t.waitFor(async () => {
      const shot = await t.automation.lxapps.screenshot();
      last = shot;
      const region = {
        x: Math.round(shot.width * 0.1), y: Math.round(shot.height * 0.4),
        width: Math.round(shot.width * 0.8), height: Math.round(shot.height * 0.3),
      };
      await expect(shot, what).toShowContent({ region, scale: shot.width / window.width });
      return true;
    }, { until: (shown) => shown, timeout: 10_000 });
  } catch (error) {
    if (last) await t.attach(`${what.replace(/\W+/g, '-')}.png`, { mimeType: 'image/png', base64: last.base64 });
    throw error;
  }
}

test('a sheet rises over its opener, reports how it closed, and keeps one at a time', {
  id: 'NAV-SHEET-001',
  covers: ['lx.nav.open', 'AppSurface.opened', 'AppSurface.closed', 'AppSurface.close'],
  app: SHOWCASE_APP_ID,
  timeout: 120_000,
}, async (t) => {
  if (!await supportsSheets(t)) return t.skip('the host has no app sheets (nav.appSheet); NAV-SHEET-003 covers it');
  await closeAll(t);
  t.defer(() => closeAll(t));
  t.defer(() => forgetHandles(t));
  const manager = t.automation.lxapps;

  await t.step('opens over the opener: a sheet handle, the opener stays current', async () => {
    const opened = await open(t, CHAT, { placement: 'sheet' }, 'chat');
    expect(pick(opened, 'kind', 'placement', 'alive')).toEqual({ kind: 'app', placement: 'sheet', alive: true });
    // A host may still be presenting it when `opened` settles.
    await eventually(() => manager.list(), (list) => isOpen(list, CHAT), { describe: 'the sheet to open' });
    // Off the lxapp stack: the opener is still the current lxapp under it.
    expect((await manager.current()).appId).toBe(SHOWCASE_APP_ID);
    const chat = t.automation.lxapp(CHAT);
    await eventually(() => chat.nav.current(), (page) => page.name === 'chat', {
      describe: 'the sheet to show the chat page', retryIf: () => true,
    });
    await windowShowsContent(t, 'chat sheet');
  });

  await t.step('another sheet replaces it: the first reports replaced', async () => {
    expect((await open(t, GALLERY, { placement: 'sheet' })).placement).toBe('sheet');
    await expect.poll(() => reasons(t, CHAT)).toEqual(['replaced']);
    await eventually(() => manager.list(), (list) => !isOpen(list, CHAT), { describe: 'the replaced sheet to close' });
  });

  await t.step('close() closes it: api', async () => {
    expect(await closeHandle(t, GALLERY)).toBe(false);
    await expect.poll(() => reasons(t, GALLERY)).toEqual(['api']);
    await eventually(() => manager.list(), (list) => !isOpen(list, GALLERY), { describe: 'the sheet to close' });
  });

  await t.step('reopening an lxapp the user closed is quick', async () => {
    // The launch budget is 1500 ms: a reopen that waited for a launch decision would hit it.
    const opened = await open(t, GALLERY, { placement: 'sheet' });
    expect(opened.ms).toBeLessThan(1200);
  });

  await t.step('a full-screen open dismisses the sheet', async () => {
    await t.app.logic.eval(({ lx }, app) => {
      void lx.nav.go({ app });
      return 'scheduled';
    }, CHAT);
    await expect.poll(() => reasons(t, GALLERY)).toEqual(['api', 'replaced']);
    await eventually(async () => (await manager.current()).appId, (appid) => appid === CHAT, {
      describe: 'chat to be current full screen',
    });
    await windowShowsContent(t, 'chat full screen after the sheet');
  });

  await t.step('the sheet closes with the lxapp it was opened over', async () => {
    const chat = t.automation.lxapp(CHAT);
    await eventually(() => chat.logic.eval(() => true), (ready) => ready, { describe: 'chat Logic', retryIf: () => true });
    const placement = await chat.logic.eval(async ({ lx }, app) => {
      const sheet = lx.nav.open({ app }, { placement: 'sheet' });
      await sheet.opened;
      return sheet.placement;
    }, GALLERY);
    expect(placement).toBe('sheet');
    await manager.close({ app: CHAT });
    await eventually(() => manager.list(), (list) => !isOpen(list, CHAT) && !isOpen(list, GALLERY), {
      describe: 'the opener and its sheet to close together',
    });
  });
});

/** Gallery stays closed: it is not open now, nor a moment later. */
async function galleryStaysClosed(t: Fixture, what: string): Promise<void> {
  const manager = t.automation.lxapps;
  await eventually(() => manager.list(), (list) => !isOpen(list, GALLERY), { describe: what });
  await new Promise<void>((resolve) => setTimeout(resolve, 2_000));
  expect(isOpen(await manager.list(), GALLERY), `${what}, 2 s later`).toBe(false);
}

test('a sheet whose opener closes before it shows never shows', {
  id: 'NAV-SHEET-007',
  covers: ['lx.nav.open', 'AppSurface.opened', 'AppSurface.closed'],
  app: SHOWCASE_APP_ID,
  timeout: 120_000,
}, async (t) => {
  if (!await supportsSheets(t)) return t.skip('the host has no app sheets (nav.appSheet)');
  await closeAll(t);
  t.defer(() => closeAll(t));
  const manager = t.automation.lxapps;
  const chat = t.automation.lxapp(CHAT);
  const openChat = async () => {
    await t.app.logic.eval(({ lx }, app) => { void lx.nav.go({ app }); return 'scheduled'; }, CHAT);
    await eventually(async () => (await manager.current()).appId, (appid) => appid === CHAT, { describe: 'chat full screen' });
    await eventually(() => chat.logic.eval(() => true), (ready) => ready, { describe: 'chat Logic', retryIf: () => true });
  };

  await t.step('the opener leaves at once: the handle settles with opener', async () => {
    await openChat();
    // Chat leaves in the same turn it asks for the sheet; its Logic outlives the close.
    await chat.logic.eval(({ lx }, app) => {
      const g = globalThis as Record<string, unknown>;
      const outcome: { opened?: string; closed?: string } = {};
      g.__sheetOutcome = outcome;
      const sheet = lx.nav.open({ app }, { placement: 'sheet' });
      sheet.opened.then(
        () => { outcome.opened = 'resolved'; },
        (error: { code?: string; reason?: string }) => { outcome.opened = `${error.code}/${error.reason}`; },
      );
      void sheet.closed.then((event) => { outcome.closed = event.reason; });
      void lx.nav.leaveApp();
      return 'asked';
    }, GALLERY);
    const outcome = await eventually(
      () => chat.logic.eval(() => (globalThis as Record<string, unknown>).__sheetOutcome as { opened?: string; closed?: string }),
      (outcome) => outcome.opened !== undefined && outcome.closed !== undefined,
      { describe: 'the sheet handle to settle', retryIf: () => true },
    );
    // Refused before it showed, or shown first and closed with its opener: either way the opener took it.
    expect(['E_INVALID_STATE/appClosed', 'resolved']).toContain(outcome.opened);
    expect(outcome.closed).toBe('opener');
    await galleryStaysClosed(t, 'the sheet not to show over the lxapp in front');
    expect((await manager.current()).appId).toBe(SHOWCASE_APP_ID);
  });

  await t.step('the opener is closed at once: the sheet does not show over the next lxapp', async () => {
    await closeAll(t);
    await openChat();
    await chat.logic.eval(({ lx }, app) => {
      void lx.nav.open({ app }, { placement: 'sheet' }).closed;
      return 'asked';
    }, GALLERY);
    await manager.close({ app: CHAT });
    await galleryStaysClosed(t, 'the sheet not to show once its opener closed');
    expect((await manager.current()).appId).toBe(SHOWCASE_APP_ID);
  });
});

test('the opener keeps running under its sheet, and a reopen returns the same handle', {
  id: 'NAV-SHEET-006',
  covers: ['lx.nav.open', 'AppSurface.closed'],
  app: SHOWCASE_APP_ID,
  timeout: 60_000,
}, async (t) => {
  if (!await supportsSheets(t)) return t.skip('the host has no app sheets (nav.appSheet)');
  await closeAll(t);
  t.defer(() => closeAll(t));
  t.defer(() => forgetHandles(t));
  const lifecycle = () => t.app.logic.eval(() => {
    const state = (globalThis as unknown as { showcaseAppState?: typeof appState }).showcaseAppState;
    if (!state) throw new Error('App state missing');
    return { shows: state.lifecycle.shows, hides: state.lifecycle.hides };
  });
  const before = await lifecycle();

  await t.step('the opener gets no onHide or onShow around a sheet', async () => {
    await open(t, GALLERY, { placement: 'sheet' });
    await closeHandle(t, GALLERY);
    await expect.poll(() => reasons(t, GALLERY)).toEqual(['api']);
    expect(await lifecycle()).toEqual(before);
  });

  await t.step('opening the shown sheet again returns the same handle', async () => {
    const same = await t.app.logic.eval(async ({ lx }, app) => {
      const first = lx.nav.open({ app }, { placement: 'sheet' });
      await first.opened;
      const second = lx.nav.open({ app }, { placement: 'sheet', size: { height: '50%' } });
      await second.opened;
      const same = first === second && second.alive;
      await second.close();
      return same;
    }, CHAT);
    expect(same).toBe(true);
  });

  await t.step('a sheet has no show, hide or focus: it is shown until it closes', async () => {
    const codes = await t.app.logic.eval(async ({ lx }, app) => {
      const sheet = lx.nav.open({ app }, { placement: 'sheet' });
      await sheet.opened;
      const codes: string[] = [];
      for (const method of ['show', 'hide', 'focus']) {
        try {
          await (sheet as unknown as Record<string, () => Promise<void>>)[method]();
          codes.push('resolved');
        } catch (error) {
          codes.push((error as { code?: string }).code ?? '');
        }
      }
      await sheet.close();
      return codes;
    }, GALLERY);
    expect(codes).toEqual(['E_NOT_SUPPORTED', 'E_NOT_SUPPORTED', 'E_NOT_SUPPORTED']);
  });
});

test('the same lxapp moves between sheet and full screen and shows its page each time', {
  id: 'NAV-SHEET-002',
  covers: ['lx.nav.go', 'lx.nav.open'],
  app: SHOWCASE_APP_ID,
  timeout: 120_000,
}, async (t) => {
  if (!await supportsSheets(t)) return t.skip('the host has no app sheets (nav.appSheet)');
  await closeAll(t);
  t.defer(() => closeAll(t));
  t.defer(() => forgetHandles(t));
  const manager = t.automation.lxapps;
  for (let round = 1; round <= 2; round++) {
    await t.step(`round ${round}: full screen`, async () => {
      await t.app.logic.eval(({ lx }, app) => { void lx.nav.go({ app }); return 'scheduled'; }, CHAT);
      await eventually(async () => (await manager.current()).appId, (appid) => appid === CHAT, { describe: 'chat full screen' });
      await windowShowsContent(t, `round ${round} full screen`);
      await t.automation.lxapp(CHAT).logic.eval(({ lx }) => { void lx.nav.leaveApp(); return 'scheduled'; });
      await eventually(async () => (await manager.current()).appId, (appid) => appid === SHOWCASE_APP_ID, { describe: 'back to the showcase' });
    });
    await t.step(`round ${round}: sheet`, async () => {
      expect((await open(t, CHAT, { placement: 'sheet' }, 'chat')).placement).toBe('sheet');
      await eventually(() => t.automation.lxapp(CHAT).nav.current(), (page) => page.name === 'chat', {
        describe: 'the sheet to show the chat page', retryIf: () => true,
      });
      await windowShowsContent(t, `round ${round} sheet`);
      await closeHandle(t, CHAT);
    });
  }
});

/** Tap outside the sheet once it takes the tap: a sheet still rising, or waiting for the
 *  one before it to slide out, takes none. */
async function tapOutside(t: Fixture, at: [number, number]): Promise<void> {
  const deadline = Date.now() + 5_000;
  for (;;) {
    try {
      await t.app.gesture.tap(at);
      return;
    } catch (error) {
      if ((error as { code?: string }).code === 'E_NOT_SUPPORTED' || Date.now() > deadline) throw error;
      await new Promise<void>((resolve) => setTimeout(resolve, 100));
    }
  }
}

test('a user dismisses a sheet by tapping outside it, unless it is not dismissible', {
  id: 'NAV-SHEET-004',
  covers: ['lx.nav.open', 'AppSurface.closed'],
  app: SHOWCASE_APP_ID,
  timeout: 60_000,
}, async (t) => {
  if (!await supportsSheets(t)) return t.skip('the host has no app sheets (nav.appSheet)');
  await closeAll(t);
  t.defer(() => closeAll(t));
  t.defer(() => forgetHandles(t));
  const window = await t.app.chrome.viewport();
  // Above a 40% sheet, below the status bar.
  const outside: [number, number] = [window.width / 2, window.height * 0.2];

  await open(t, GALLERY, { placement: 'sheet', size: { height: '40%' }, dismissible: false });
  try {
    await tapOutside(t, outside);
  } catch (error) {
    if ((error as { code?: string }).code !== 'E_NOT_SUPPORTED') throw error;
    return t.skip(`the host cannot tap its window: ${String((error as Error).message)}`);
  }

  await t.step('not dismissible: a tap outside leaves it open', async () => {
    await new Promise<void>((resolve) => setTimeout(resolve, 800));
    expect(await reasons(t, GALLERY)).toEqual([]);
    await closeHandle(t, GALLERY);
  });

  await t.step('opened again, a sheet takes the options of the new call', async () => {
    await open(t, GALLERY, { placement: 'sheet', size: { height: '40%' }, dismissible: false });
    await open(t, GALLERY, { placement: 'sheet', size: { height: '40%' } });
    await tapOutside(t, outside);
    await expect.poll(() => reasons(t, GALLERY)).toContain('user');
  });

  await t.step('dismissible: a tap outside closes it as the user', async () => {
    await open(t, CHAT, { placement: 'sheet', size: { height: '40%' } });
    await tapOutside(t, outside);
    await expect.poll(() => reasons(t, CHAT)).toEqual(['user']);
  });

  await t.step('the sheet carries a capsule, and its close button closes it as the user', async () => {
    const earlier = (await reasons(t, GALLERY)).length;
    await open(t, GALLERY, { placement: 'sheet', size: { height: '70%' } });
    // The capsule's buttons in reading order: more, then close.
    const capsule = await t.waitFor(() => t.app.chrome.elements({ scope: 'capsule' }), {
      until: (buttons) => buttons.length === 2 && buttons.every((button) => button.label !== ''),
      timeout: 10_000,
    });
    const [, close] = [...capsule].sort((a, b) => a.bounds[0] - b.bounds[0]);
    expect(close.bounds[1], 'the capsule sits inside the sheet, under its top edge').toBeGreaterThan(window.height * 0.3);
    await t.app.chrome.tap({ label: close.label, scope: 'capsule' });
    await expect.poll(async () => (await reasons(t, GALLERY)).slice(earlier)).toEqual(['user']);
  });
});

test('a host without sheets opens the app as usual', {
  id: 'NAV-SHEET-003',
  covers: ['lx.nav.open'],
  app: SHOWCASE_APP_ID,
  timeout: 60_000,
}, async (t) => {
  if (await supportsSheets(t)) return t.skip('the host shows app sheets; NAV-SHEET-001 covers it');
  await closeAll(t);
  t.defer(() => closeAll(t));
  const opened = await open(t, CHAT, { placement: 'sheet', size: { height: '50%' } });
  expect(pick(opened, 'kind', 'placement', 'alive')).toEqual({ kind: 'app', placement: 'main', alive: true });
});

test('sheet options are checked before anything opens', {
  id: 'NAV-SHEET-005',
  covers: ['lx.nav.open'],
  app: SHOWCASE_APP_ID,
}, async (t) => {
  const cases: [string, unknown][] = [
    ['a height outside 40% to 90%', { placement: 'sheet', size: { height: '95%' } }],
    ['a height that is not a percentage', { placement: 'sheet', size: { height: 0.7 } }],
    ['a size key other than height', { placement: 'sheet', size: { width: '50%' } }],
    ['an option a sheet does not take', { placement: 'sheet', key: 'x' }],
    ['a non-boolean dismissible', { placement: 'sheet', dismissible: 'no' }],
  ];
  for (const [what, options] of cases) {
    const refused = await refusal(t, options);
    expect(refused?.code, what).toBe('E_INVALID_ARG');
  }
  expect((await t.automation.lxapps.current()).appId).toBe(SHOWCASE_APP_ID);
  expect(isOpen(await t.automation.lxapps.list(), CHAT)).toBe(false);
});
