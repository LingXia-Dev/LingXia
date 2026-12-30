import { expect, test } from '@lingxia/test';
import { SHOWCASE_APP_ID } from '@lingxia/test/showcase/helpers/app.js';
import { bindFixture, type Caught } from '@lingxia/test/showcase/helpers/poll.js';


// Autostart refuses on mobile hosts. Keep the
// behavioral case for desktop hosts, where the login-item contract exists.
const MOBILE_HOSTS = new Set(['android', 'ios']);
const autostartSkip = MOBILE_HOSTS.has(globalThis.__LINGXIA_AUTOMATION_HOST__?.control?.platform?.toLocaleLowerCase() ?? '')
  ? 'autostart is desktop only'
  : undefined;
const DESKTOP_HOSTS = new Set(['macos', 'windows']);
const bannerSkip = DESKTOP_HOSTS.has(globalThis.__LINGXIA_AUTOMATION_HOST__?.control?.platform?.toLocaleLowerCase() ?? '')
  ? undefined
  : 'host banners are desktop only';

test('publish the lxapp sandbox roots on lx.fs', {
  id: 'ENV-001',
  covers: ['lx.fs.userData', 'lx.fs.userCache'],
  app: SHOWCASE_APP_ID,
}, async (t) => {
  const { app } = bindFixture(t, 'ENV-001');

  const env = await app.logic.eval(async ({ lx }) => {
    return {
      data: lx.fs.userData,
      cache: lx.fs.userCache,
      // A second read must return the same roots: they are constants, not probes.
      stable: lx.fs.userData === lx.fs.userData,
    };
  });

  expect(env.data).toMatch(/^lx:\/\//);
  expect(env.cache).toMatch(/^lx:\/\//);
  expect(env.data).not.toBe(env.cache);
  expect(env.stable).toBeTruthy();
});

test('capture a host app screenshot into the lxapp sandbox', {
  id: 'HOSTAPP-SHOT-001',
  covers: ['lx.host', 'lx.control.screenshot'],
  app: SHOWCASE_APP_ID,
}, async (t) => {
  const { app } = bindFixture(t, 'HOSTAPP-SHOT-001');

  const shot = await app.logic.eval(async ({ lx }) => {
    const result = await lx.control.screenshot();
    const stat = await lx.fs.stat(result.path);
    return {
      path: result.path,
      width: result.width ?? null,
      height: result.height ?? null,
      bytes: stat.size,
    };
  });
  t.defer(async () => {
    await app.logic.eval(async ({ lx }, path) => {
      try { await lx.fs.remove(path); } catch {} return true;
    }, shot.path);
  });

  // A screenshot the app cannot read back is not a screenshot.
  expect(shot.path).toMatch(/^lx:\/\//);
  expect(shot.width).toBeGreaterThan(0);
  expect(shot.height).toBeGreaterThan(0);
  expect(shot.bytes).toBeGreaterThan(0);
});

test('set and clear the host app badge without leaving one behind', {
  id: 'HOSTAPP-BADGE-001',
  covers: ['lx.control.badge.set', 'lx.control.badge.clear'],
  app: SHOWCASE_APP_ID,
}, async (t) => {
  const { app } = bindFixture(t, 'HOSTAPP-BADGE-001');
  // Android has no badge surface; HOSTAPP-BADGE-003 covers the refusal.
  if (!await app.logic.eval(({ lx }) => !!lx.supports('control.badge'))) {
    return t.skip('the host has no badge surface; HOSTAPP-BADGE-003 checks refusal');
  }
  t.defer(async () => {
    await app.logic.eval(({ lx }) => lx.control.badge.clear());
  });

  const painted = await app.logic.eval(async ({ lx }) => {
    const first = await lx.control.badge.set(12);
    const cleared = await lx.control.badge.clear();
    // Clearing an already-clear badge must stay a no-op, not an error.
    const clearedAgain = await lx.control.badge.clear();
    // A count of 0 clears, like clear().
    await lx.control.badge.set(3);
    const zero = await lx.control.badge.set(0);
    return [first, cleared, clearedAgain, zero];
  });

  // Support does not guarantee painting: permission and visible chrome vary.
  expect(painted.length).toBe(4);
  for (const result of painted) {
    expect(typeof result.painted).toBe('boolean');
  }
});

test('tell a hidden tray from a shown one in what badge.set reports', {
  id: 'HOSTAPP-BADGE-004',
  covers: ['lx.control.badge.set', 'lx.control.tray.update'],
  app: SHOWCASE_APP_ID,
}, async (t) => {
  const { app } = bindFixture(t, 'HOSTAPP-BADGE-004');
  if (!await app.logic.eval(({ lx }) => !!lx.supports('control.badge') && !!lx.supports('control.tray'))) {
    return t.skip('requires both the tray and badge surfaces');
  }
  t.defer(async () => {
    await app.logic.eval(async ({ lx }) => {
      try { await lx.control.badge.clear(); }
      finally { await lx.control.tray.update({ visible: false }); }
      return true;
    });
  });

  const paint = (visible: boolean) => app.logic.eval(async ({ lx }, visible) => {
    await lx.control.tray.update({ visible });
    return (await lx.control.badge.set(4, { surface: 'tray' })).painted;
  }, visible);
  expect(await paint(false)).toBe(false);
  // A visible surface can still decline the badge.
  expect(typeof await paint(true)).toBe('boolean');
});

test('reject a surface this platform does not have with E_NOT_SUPPORTED', {
  id: 'HOSTAPP-BADGE-003',
  covers: ['lx.control.badge.set'],
  app: SHOWCASE_APP_ID,
}, async (t) => {
  const { app } = bindFixture(t, 'HOSTAPP-BADGE-003');
  t.defer(async () => {
    await app.logic.eval(async ({ lx }) => {
      try { await lx.control.badge.clear(); } catch {} return true;
    });
  });

  // A named surface that is absent rejects `E_NOT_SUPPORTED`; one that exists
  // but declines resolves `painted: false`.
  const outcome = await app.logic.eval(async ({ lx }): Promise<Caught> => {
    try {
      const value = await lx.control.badge.set(2, { surface: 'tray' });
      return { ok: true, value: value.painted ? 'painted' : 'declined' };
    } catch (error) {
      const { code, message, data } = error as { code?: string; message?: string; data?: unknown };
      return { ok: false, code: code ?? '', message: String(message ?? error), data: data ?? null };
    }
  });
  if (outcome.ok) expect(['painted', 'declined']).toContain(outcome.value);
  else expect(outcome.code).toBe('E_NOT_SUPPORTED');

  const bad = await app.logic.eval(async ({ lx }): Promise<Caught> => {
    try {
      // `dock` is not a surface the typings offer; the probe asks for it on purpose.
      const value = await (lx.control.badge.set as unknown as (value: number, options: { surface: string }) => Promise<unknown>)(2, { surface: 'dock' });
      return { ok: true, value };
    } catch (error) {
      const { code, message, data } = error as { code?: string; message?: string; data?: unknown };
      return { ok: false, code: code ?? '', message: String(message ?? error), data: data ?? null };
    }
  });
  expect(bad.ok).toBeFalsy();
  expect(bad.code).toBe('E_INVALID_ARG');
});

test('reject an empty badge, or one that is neither a string nor a number', {
  id: 'HOSTAPP-BADGE-002',
  covers: ['lx.control.badge.set'],
  app: SHOWCASE_APP_ID,
}, async (t) => {
  const { app } = bindFixture(t, 'HOSTAPP-BADGE-002');
  t.defer(async () => {
    await app.logic.eval(async ({ lx }) => {
      try { await lx.control.badge.clear(); } catch {} return true;
    });
  });

  // Coercing these would paint "[object Object]" on the dock instead of failing;
  // an empty one would be a second way to clear.
  for (const literal of ['{ text: \'7\' }', '[1, 2]', 'true', '() => {}', 'null', "''"]) {
    await t.step(`lx.control.badge.set(${literal})`, async () => {
      const outcome = await app.logic.eval(async ({ lx }, literal): Promise<Caught> => {
        // Values the typings refuse on purpose; a function cannot cross as JSON.
        const values: Record<string, unknown> = {
          "{ text: '7' }": { text: '7' },
          '[1, 2]': [1, 2],
          true: true,
          '() => {}': () => {},
          null: null,
          "''": '',
        };
        try {
          await (lx.control.badge.set as unknown as (value: unknown) => Promise<unknown>)(values[literal]);
          return { ok: true };
        } catch (error) {
          const { code, message, data } = error as { code?: string; message?: string; data?: unknown };
          return { ok: false, code: code ?? '', message: String(message ?? error), data: data ?? null };
        }
      }, literal);
      expect(outcome.ok).toBeFalsy();
      expect(outcome.code).toBe('E_INVALID_ARG');
    });
  }
});

test('answer update.check with an update or null instead of throwing', {
  id: 'HOSTAPP-UPDATE-001',
  covers: ['lx.control.update.check', 'lx.app.update.pending.get', 'lx.app.update.pending.watch', 'lx.app.update.onError'],
  app: SHOWCASE_APP_ID,
}, async (t) => {
  const { app } = bindFixture(t, 'HOSTAPP-UPDATE-001');

  const result = await app.logic.eval(async ({ lx }) => {
    const decision = await lx.control.update.check();
    const held = lx.app.update.pending.get();
    const seen: unknown[] = [];
    const ready = lx.app.update.pending.watch((update) => { seen.push(update); });
    const failed = lx.app.update.onError(() => {});
    ready();
    failed();
    // Unsubscribing twice must stay inert.
    ready();
    return {
      hasUpdate: decision !== null,
      version: decision ? decision.version : null,
      subscriptions: [typeof ready, typeof failed],
      // watch starts with what get() reads: the held update, or null.
      watchStartsWithGet: seen.length === 1 && seen[0] === held,
    };
  });

  expect(typeof result.hasUpdate).toBe('boolean');
  expect(result.subscriptions).toEqual(['function', 'function']);
  expect(result.watchStartsWithGet).toBe(true);
  if (result.hasUpdate) expect(typeof result.version).toBe('string');
  else expect(result.version).toBe(null);
});

test('reject an invalid host display language', {
  id: 'HOSTAPP-LANG-002',
  covers: ['lx.control.preferences.language.set'],
  app: SHOWCASE_APP_ID,
}, async (t) => {
  const { app } = bindFixture(t, 'HOSTAPP-LANG-002');

  const offered = await app.logic.eval(({ lx }) => typeof lx.control.preferences.language.set);
  expect(offered).toBe('function');

  for (const language of ['', 'en--US']) {
    const rejected = await app.logic.eval(async ({ lx }, language): Promise<Caught> => {
      try {
        await lx.control.preferences.language.set(language);
        return { ok: true };
      } catch (error) {
        const { code, message, data } = error as { code?: string; message?: string; data?: unknown };
        return { ok: false, code: code ?? '', message: String(message ?? error), data: data ?? null };
      }
    }, language);
    expect(rejected.ok).toBe(false);
    expect(String(rejected.code)).toBe('E_INVALID_ARG');
  }
});

test('subscribe to and release the display language listener', {
  id: 'HOSTAPP-LANG-001',
  covers: ['lx.app.language.watch'],
  app: SHOWCASE_APP_ID,
}, async (t) => {
  const { app } = bindFixture(t, 'HOSTAPP-LANG-001');

  const result = await app.logic.eval(async ({ lx }) => {
    const first = lx.app.language.watch(() => {});
    const second = lx.app.language.watch(() => {});
    first();
    second();
    first();
    return { kinds: [typeof first, typeof second], distinct: first !== second };
  });

  expect(result.kinds).toEqual(['function', 'function']);
  expect(result.distinct).toBeTruthy();
});

test('request permission and replace local notifications by id', {
  id: 'HOSTAPP-NOTIFICATION-001',
  covers: [
    'lx.host.notification',
    'lx.device.permission.get',
    'lx.device.permission.request',
    'lx.host.notification.show',
    'lx.host.notification.cancel',
    'lx.host.notification.cancelAll',
  ],
  app: SHOWCASE_APP_ID,
}, async (t) => {
  const { app } = bindFixture(t, 'HOSTAPP-NOTIFICATION-001');

  // The showcase host declares notifications, so every platform must report them.
  expect(await app.logic.eval(({ lx }) => lx.supports('host.notification'))).toBe(true);

  const result = await app.logic.eval({ timeout: 30_000 }, async ({ lx }) => {
    const n = lx.host.notification;
    const permission = await lx.device.permission.get('notifications');
    // A pending OS prompt has nobody to answer it here, so only ask when
    // the answer is already known.
    const requested = permission === 'prompt' ? null : await lx.device.permission.request('notifications');
    let immediate = null;
    // Skip n.show() while permission is undecided: if the host loses focus on a
    // headless CI VM, macOS falls through to requestAuthorization() and blocks
    // waiting for a system prompt nobody can answer.
    if (permission !== 'prompt') {
      try {
        immediate = await n.show({
          id: 'automation-local',
          title: 'LingXia automation',
          message: 'suppressed while frontmost',
          silent: true,
        });
      } catch (error) {
        if (permission === 'granted') throw error;
      }
    }
    let scheduled = null;
    let replaced = null;
    let scheduleUnsupported = false;
    // A platform that cannot schedule for this app says so with E_NOT_SUPPORTED
    // (HarmonyOS without the agent-reminder privilege), never a generic error.
    const orUnsupported = async <T,>(call: () => Promise<T>): Promise<T | null> => {
      try {
        return await call();
      } catch (error) {
        if ((error as { code?: string }).code !== 'E_NOT_SUPPORTED') throw error;
        scheduleUnsupported = true;
        return null;
      }
    };
    if (permission === 'granted') {
      scheduled = await orUnsupported(() => n.show({
        id: 'automation-local',
        title: 'LingXia automation',
        message: 'scheduled',
        schedule: { delayMs: 60_000 },
        silent: true,
      }));
      replaced = await orUnsupported(() => n.show({
        id: 'automation-local',
        title: 'LingXia automation',
        message: 'replaces the schedule',
        schedule: { at: Date.now() + 120_000 },
        silent: true,
      }));
    }
    await n.cancel('automation-local');
    await n.cancel('never-shown');
    await n.cancelAll();
    // Options the typings refuse on purpose.
    const show = (options: unknown) => (n.show as (options: unknown) => Promise<unknown>)(options);
    const rejects = async (options: unknown) => {
      try { await show(options); return false; } catch { return true; }
    };
    return {
      permission,
      requested,
      immediate,
      scheduled,
      replaced,
      scheduleUnsupported,
      rejected: {
        http: await rejects({ title: 'bad', applink: 'http://example.com/x' }),
        page: await rejects({ title: 'bad', target: { kind: 'page', page: '/pages/system/index' } }),
        title: await rejects({ message: 'no title' }),
        both: await rejects({ title: 'bad', schedule: { at: Date.now() + 1000, delayMs: 5 } }),
        emptyId: await rejects({ id: '', title: 'bad' }),
      },
    };
  });

  expect(['granted', 'denied', 'prompt']).toContain(result.permission);
  if (result.requested !== null) {
    expect(result.requested).toBe(result.permission);
  }
  if (result.immediate) {
    expect(result.immediate.id).toBe('automation-local');
    expect(['posted', 'presented', 'suppressed']).toContain(result.immediate.delivery);
  }
  if (result.permission === 'granted' && !result.scheduleUnsupported) {
    expect(result.scheduled).toEqual({ id: 'automation-local', delivery: 'scheduled' });
    expect(result.replaced).toEqual({ id: 'automation-local', delivery: 'scheduled' });
  }
  expect(result.rejected).toEqual({ http: true, page: true, title: true, both: true, emptyId: true });
});

test('show a toast, dismiss a prompt, and reject bad banner options', {
  skip: bannerSkip,
  id: 'HOSTAPP-BANNER-001',
  covers: [
    'lx.host.banner',
    'lx.host.banner.show',
    'lx.host.banner.dismiss',
  ],
  app: SHOWCASE_APP_ID,
  reason: 'Desktop banner is Control-app / macOS / Windows only.',
}, async (t) => {
  const { app } = bindFixture(t, 'HOSTAPP-BANNER-001');
  t.defer(async () => {
    await app.logic.eval(async ({ lx }) => {
      try {
        await lx.host.banner.dismiss('automation-banner-toast');
        await lx.host.banner.dismiss('automation-banner-prompt');
      } catch {}
            return true;
    });
  });

  const offered = await app.logic.eval(({ lx }) => !!(lx.host.banner && typeof lx.host.banner.show === 'function'));
  expect(offered).toBe(true);
  const supported = await app.logic.eval(({ lx }) => !!lx.supports('host.banner'));
  expect(supported).toBe(true);

  const result = await app.logic.eval({ timeout: 20_000 }, async ({ lx }) => {
    const banner = lx.host.banner;
    const toast = await banner.show({
      id: 'automation-banner-toast',
      title: 'LingXia automation',
      message: 'desktop card',
      durationMs: 800,
    });
    const prompt = banner.show({
      id: 'automation-banner-prompt',
      title: 'Allow this action?',
      message: 'agent consent',
      actions: [
        { id: 'deny', label: 'Deny' },
        { id: 'allow', label: 'Allow', tone: 'primary' },
      ],
      durationMs: 0,
    });
    await banner.dismiss('automation-banner-prompt');
    await banner.dismiss('never-shown');
    const promptResult = await prompt;
    // Options the typings refuse on purpose.
    const show = (options: unknown) => (banner.show as (options: unknown) => Promise<unknown>)(options);
    const rejects = async (options: unknown) => {
      try { await show(options); return false; } catch { return true; }
    };
    return {
      toast,
      prompt: promptResult,
      rejected: {
        title: await rejects({ message: 'no title' }),
        emptyId: await rejects({ id: '', title: 'bad' }),
        tooMany: await rejects({
          title: 'bad',
          actions: [
            { id: 'a', label: 'A' },
            { id: 'b', label: 'B' },
            { id: 'c', label: 'C' },
          ],
        }),
        background: await rejects({ title: 'bad', background: 'blurple' }),
      },
    };
  });

  expect(result.toast).toEqual({
    id: 'automation-banner-toast',
    status: 'canceled',
    reason: 'timeout',
  });
  expect(result.prompt).toEqual({
    id: 'automation-banner-prompt',
    status: 'canceled',
    reason: 'api',
  });
  expect(result.rejected).toEqual({ title: true, emptyId: true, tooMany: true, background: true });
});

test('show a frontmost notification unless told to suppress it', {
  id: 'HOSTAPP-NOTIFICATION-002',
  covers: ['lx.host.notification.show', 'lx.host.notification.cancel'],
  app: SHOWCASE_APP_ID,
}, async (t) => {
  const { app } = bindFixture(t, 'HOSTAPP-NOTIFICATION-002');
  t.defer(async () => {
    await app.logic.eval(async ({ lx }) => {
      try { await lx.host.notification.cancel('automation-frontmost'); } catch {} return true;
    });
  });

  const platform = globalThis.__LINGXIA_AUTOMATION_HOST__?.control?.platform?.toLocaleLowerCase() ?? '';
  if (DESKTOP_HOSTS.has(platform)) {
    // Windows may refuse a background process the foreground even when focus
    // reports success; a click on the title bar is a real user's.
    const desktop = t.automation.desktop;
    const host = (await desktop.windows())
      .filter((window) => window.visible && window.bounds.w >= 320 && window.bounds.h >= 320
        && (/lingxia/i.test(window.title) || /lingxiademo/i.test(window.process)))
      .sort((left, right) => right.bounds.w * right.bounds.h - left.bounds.w * left.bounds.h)[0];
    if (host) {
      await desktop.window.activate({ window: host.id }).catch(() => undefined);
      await desktop.window.raise({ window: host.id }).catch(() => undefined);
      await desktop.pointer.click({ at: [host.bounds.x + Math.round(host.bounds.w / 2), host.bounds.y + 12] }).catch(() => undefined);
      const focused = (await desktop.windows().catch(() => [])).find((w) => w.id === host.id)?.focused ?? false;
      if (!focused) {
        t.skip(`${platform} session refused foreground window activation (headless/minimized RDP or OS foreground lock)`);
      }
    }
  }

  const result = await app.logic.eval({ timeout: 20_000 }, async ({ lx }) => {
    await new Promise<void>((resolve) => setTimeout(resolve, 300));
    const n = lx.host.notification;
    const permission = await lx.device.permission.get('notifications');
    const base = { id: 'automation-frontmost', title: 'LingXia automation', target: { page: 'system' }, silent: true };
    const quiet = (await n.show({ ...base, whenFrontmost: 'suppress' })).delivery;
    // An unattended device cannot answer the first system prompt.
    const desktop = lx.host.info.os === 'macos' || lx.host.info.os === 'windows';
    const canShow = desktop || permission === 'granted';
    const shown = canShow ? (await n.show(base)).delivery : null;
    const banner = canShow ? (await n.show({ ...base, whenFrontmost: 'banner' })).delivery : null;
    const system = permission === 'granted' ? (await n.show({ ...base, whenFrontmost: 'system' })).delivery : null;
    await n.cancel('automation-frontmost');
    let bad = '';
    try {
      await (n.show as (options: unknown) => Promise<unknown>)({ ...base, whenFrontmost: 'always' });
    } catch (error) {
      bad = (error as { code?: string }).code ?? String(error);
    }
    return { permission, shown, banner, quiet, system, bad };
  });

  expect(result.quiet).toBe('suppressed');
  expect(result.bad).toBe('E_INVALID_ARG');
  if (DESKTOP_HOSTS.has(platform) || result.permission === 'granted') {
    const banner = DESKTOP_HOSTS.has(platform) ? 'presented' : 'posted';
    expect(result.shown).toBe(banner);
    expect(result.banner).toBe(banner);
  }
  if (result.permission === 'granted') expect(result.system).toBe('posted');
});

test('report autostart state and accept an idempotent write', {
  skip: autostartSkip,
  id: 'HOSTAPP-AUTOSTART-001',
  covers: ['lx.control.autostart', 'lx.control.autostart.isEnabled', 'lx.control.autostart.enable', 'lx.control.autostart.disable'],
  app: SHOWCASE_APP_ID,
  reason: 'Autostart is intentionally absent on mobile hosts.',
  // `SMAppService.mainApp.status` costs ~6s per call on macOS; the spec pays
  // that twice rather than pretending the API is cheap.
  timeout: 90_000,
}, async (t) => {
  const { app } = bindFixture(t, 'HOSTAPP-AUTOSTART-001');

  // The member is always present; a host without login items refuses the call.
  const probe = await app.logic.eval(async ({ lx }) => ({
    desktop: lx.host.info.os === 'macos' || lx.host.info.os === 'windows',
    supported: lx.supports('control.autostart'),
    refusal: lx.supports('control.autostart') ? null
      : await lx.control.autostart.isEnabled().then(() => 'resolved', (error: { code?: string }) => error?.code ?? String(error)),
  }));
  expect(probe.supported).toBe(probe.desktop);
  if (!probe.supported) {
    expect(probe.refusal).toBe('E_NOT_SUPPORTED');
    return;
  }

  // Writing the value the host already holds proves the setter without
  // registering or removing a real login item on the developer's machine.
  // The macOS login-item service answers well past an eval's default budget.
  const result = await app.logic.eval({ timeout: 45_000 }, async ({ lx }) => {
    const before = await lx.control.autostart.isEnabled();
    await (before ? lx.control.autostart.enable() : lx.control.autostart.disable());
    const after = await lx.control.autostart.isEnabled();
    return { before, after };
  });

  expect(typeof result.before).toBe('boolean');
  expect(result.after).toBe(result.before);
});

test('clear product caches while preserving live app storage', {
  id: 'HOSTAPP-CACHE-001',
  covers: ['lx.control.cache', 'lx.control.cache.size', 'lx.control.cache.clear'],
  app: SHOWCASE_APP_ID,
  // A clear walks every lxapp's storage and asks the WebView store to drop its
  // cache; both are slower than a plain property read.
  timeout: 90_000,
}, async (t) => {
  const { app } = bindFixture(t, 'HOSTAPP-CACHE-001');

  const result = await app.logic.eval({ timeout: 60_000 }, async ({ lx }) => {
    const payload = 'x'.repeat(256 * 1024);
    const cached = lx.fs.userCache + '/automation/cache-probe.txt';
    const durable = 'automation/cache-probe.txt';
    await lx.fs.write(cached, payload, { overwrite: true });
    await lx.fs.write(durable, payload, { overwrite: true });

    await lx.storage.set('automation-cache-probe', 'keep');
    const before = await lx.control.cache.size();
    const report = await lx.control.cache.clear();
    const after = await lx.control.cache.size();

    const cachedSurvived = await lx.fs.exists(cached);
    const durableSurvived = await lx.fs.exists(durable);
    const kv = await lx.storage.get('automation-cache-probe');
    await lx.storage.delete('automation-cache-probe');
    await lx.fs.remove(durable);
    await lx.fs.remove(cached);

    return { before, report, after, cachedSurvived, durableSurvived, kv: kv ?? null };
  });

  expect(result.before).toBeGreaterThanOrEqual(0);
  expect(result.report.freedBytes).toBeGreaterThanOrEqual(0);
  expect(result.report.skippedActivePaths).toBeGreaterThanOrEqual(1);
  expect(['cleared', 'unsupported', 'failed']).toContain(result.report.webview);
  expect(result.after).toBeGreaterThanOrEqual(0);
  expect(result.cachedSurvived).toBe(true);
  expect(result.durableSurvived).toBe(true);
  expect(result.kv).toBe('keep');
});

test('show, label, and retract the host tray item', {
  id: 'HOSTAPP-TRAY-001',
  covers: [
    'lx.control.tray',
    'lx.control.tray.update',
    'lx.control.tray.menu.replace',
    'lx.control.tray.onClick',
  ],
  app: SHOWCASE_APP_ID,
}, async (t) => {
  const { app } = bindFixture(t, 'HOSTAPP-TRAY-001');
  t.defer(async () => {
    await app.logic.eval(async ({ lx }) => {
      try { await lx.control.tray.update({ visible: false }); } catch {} return true;
    });
  });

  const result = await app.logic.eval(async ({ lx }) => {
    if (!lx.supports('control.tray')) {
      try {
        await lx.control.tray.update({ visible: true });
        return { supported: false, refusal: 'resolved' };
      } catch (error) {
        return { supported: false, refusal: (error as { code?: string }).code ?? String(error) };
      }
    }
    await lx.control.tray.update({ visible: true, title: 'LX', icon: 'public/showcase-icon.svg' });
    await lx.control.tray.menu.replace([
      { label: 'Open Showcase', onSelect: () => {} },
      { separator: true },
      { label: 'Disabled', disabled: true },
    ]);
    const off = lx.control.tray.onClick(() => {});
    off();
    await lx.control.tray.update({ title: null, visible: false });
    // Hiding a hidden tray stays a no-op.
    await lx.control.tray.update({ visible: false });
    return { supported: true, unsubscribe: typeof off };
  });

  if (result.supported) expect(result.unsubscribe).toBe('function');
  else expect(result.refusal).toBe('E_NOT_SUPPORTED');
});

test('declare, patch, and retract runtime sidebar actions atomically', {
  id: 'HOSTAPP-SIDEBAR-001',
  covers: [
    'lx.control',
    'lx.control.sidebarActions',
    'lx.control.sidebarActions.replace',
    'lx.control.sidebarActions.update',
    'lx.control.sidebarActions.remove',
  ],
  app: SHOWCASE_APP_ID,
}, async (t) => {
  const { app } = bindFixture(t, 'HOSTAPP-SIDEBAR-001');
  // The declaration is process-local shell chrome; drop it however the spec ends.
  t.defer(async () => {
    await app.logic.eval(async ({ lx }) => {
      const probe = globalThis as { __sidebarProbeIcon?: string };
      try { await lx.control.sidebarActions.replace([]); } catch {}
      if (probe.__sidebarProbeIcon) {
        try { await lx.fs.remove(probe.__sidebarProbeIcon); } catch {}
        delete probe.__sidebarProbeIcon;
      }
      return true;
    });
  });

  await t.step('declare a header and a footer action', async () => {
    const result = await app.logic.eval(async ({ lx }): Promise<Caught> => {
      try {
        await lx.control.sidebarActions.replace([
          { id: 'probe-header', placement: 'header', icon: 'public/showcase-icon.svg', label: 'Probe header', onSelect() {} },
          { id: 'probe-footer', placement: 'footer', icon: 'public/showcase-icon.svg', label: 'Probe footer', onSelect() {} },
        ]);
        return { ok: true };
      } catch (error) {
        const { code, message, data } = error as { code?: string; message?: string; data?: unknown };
        return { ok: false, code: code ?? '', message: String(message ?? error), data: data ?? null };
      }
    });
    expect(result.ok).toBeTruthy();
  });

  await t.step('patch presentation of one live id', async () => {
    const result = await app.logic.eval(async ({ lx }): Promise<Caught> => {
      try {
        await lx.control.sidebarActions.update('probe-footer', { label: 'Probe footer 2', disabled: true });
        return { ok: true };
      } catch (error) {
        const { code, message, data } = error as { code?: string; message?: string; data?: unknown };
        return { ok: false, code: code ?? '', message: String(message ?? error), data: data ?? null };
      }
    });
    expect(result.ok).toBeTruthy();
  });

  await t.step('accept a runtime-managed raster icon', async () => {
    const result = await app.logic.eval(async ({ lx }): Promise<Caught> => {
      try {
        const shot = await lx.control.screenshot();
        (globalThis as { __sidebarProbeIcon?: string }).__sidebarProbeIcon = shot.path;
        await lx.control.sidebarActions.update('probe-footer', { icon: shot.path });
        const value = shot.path;
        return { ok: true, value };
      } catch (error) {
        const { code, message, data } = error as { code?: string; message?: string; data?: unknown };
        return { ok: false, code: code ?? '', message: String(message ?? error), data: data ?? null };
      }
    });
    expect(result.ok).toBeTruthy();
    expect(result.value).toMatch(/^lx:\/\//);
  });

  await t.step('keep settings-shaped declarations on the generic runtime channel', async () => {
    const result = await app.logic.eval(async ({ lx }): Promise<Caught> => {
      try {
        await lx.control.sidebarActions.replace([
          { id: 'settings', placement: 'footer', icon: 'public/showcase-icon.svg', label: 'ID spoof', onSelect() {} },
          { id: 'label-spoof', placement: 'footer', icon: 'public/showcase-icon.svg', label: 'Settings', onSelect() {} },
          { id: 'icon-spoof', placement: 'footer', icon: 'public/sidebar-settings.svg', label: 'Icon spoof', onSelect() {} },
        ]);
        await lx.control.sidebarActions.update('settings', { label: 'ID spoof live' });
        await lx.control.sidebarActions.update('label-spoof', { disabled: true });
        await lx.control.sidebarActions.update('icon-spoof', { label: 'Icon spoof live' });
        return { ok: true };
      } catch (error) {
        const { code, message, data } = error as { code?: string; message?: string; data?: unknown };
        return { ok: false, code: code ?? '', message: String(message ?? error), data: data ?? null };
      }
    });
    expect(result.ok).toBeTruthy();

    // Restore the live set used by the following rollback assertions.
    const restored = await app.logic.eval(async ({ lx }): Promise<Caught> => {
      try {
        await lx.control.sidebarActions.replace([
          { id: 'probe-header', placement: 'header', icon: 'public/showcase-icon.svg', label: 'Probe header', onSelect() {} },
          { id: 'probe-footer', placement: 'footer', icon: 'public/showcase-icon.svg', label: 'Probe footer 2', disabled: true, onSelect() {} },
        ]);
        return { ok: true };
      } catch (error) {
        const { code, message, data } = error as { code?: string; message?: string; data?: unknown };
        return { ok: false, code: code ?? '', message: String(message ?? error), data: data ?? null };
      }
    });
    expect(restored.ok).toBeTruthy();
  });

  await t.step('reject a patch for an id outside the declaration', async () => {
    const result = await app.logic.eval(async ({ lx }): Promise<Caught> => {
      try {
        await lx.control.sidebarActions.update('probe-missing', { label: 'nope' });
        return { ok: true };
      } catch (error) {
        const { code, message, data } = error as { code?: string; message?: string; data?: unknown };
        return { ok: false, code: code ?? '', message: String(message ?? error), data: data ?? null };
      }
    });
    expect(result.ok).toBeFalsy();
    expect(result.code).toBe('E_NOT_FOUND');
  });

  await t.step('reject a third header action without disturbing the live set', async () => {
    const result = await app.logic.eval(async ({ lx }): Promise<Caught> => {
      // A refusal settles the returned promise; it never throws at the call.
      let pending: Promise<void>;
      try {
        pending = lx.control.sidebarActions.replace([
          { id: 'h1', placement: 'header', icon: 'public/showcase-icon.svg', label: 'One', onSelect() {} },
          { id: 'h2', placement: 'header', icon: 'public/showcase-icon.svg', label: 'Two', onSelect() {} },
          { id: 'h3', placement: 'header', icon: 'public/showcase-icon.svg', label: 'Three', onSelect() {} },
        ]);
      } catch (error) {
        return { ok: false, code: 'THREW', message: String(error), data: null };
      }
      try {
        await pending;
        return { ok: true };
      } catch (error) {
        const { code, message, data } = error as { code?: string; message?: string; data?: unknown };
        return { ok: false, code: code ?? '', message: String(message ?? error), data: data ?? null };
      }
    });
    expect(result.ok).toBeFalsy();
    expect(result.code).toBe('E_INVALID_ARG');
    // The rejected generation must not have replaced the live one.
    const survivor = await app.logic.eval(async ({ lx }): Promise<Caught> => {
      try {
        await lx.control.sidebarActions.update('probe-header', { label: 'Probe header 2' });
        return { ok: true };
      } catch (error) {
        const { code, message, data } = error as { code?: string; message?: string; data?: unknown };
        return { ok: false, code: code ?? '', message: String(message ?? error), data: data ?? null };
      }
    });
    expect(survivor.ok).toBeTruthy();
  });

  await t.step('set, clear, and reject footer values', async () => {
    const result = await app.logic.eval(async ({ lx }) => {
      const attempt = async (run: () => Promise<void>) => {
        try {
          await run();
          return { ok: true, code: '', message: '' };
        } catch (error) {
          const { code, message } = error as { code?: string; message?: string };
          return { ok: false, code: code ?? '', message: String(message ?? error) };
        }
      };
      const missing: { name: string } | undefined = undefined as { name: string } | undefined;
      return {
        set: await attempt(() => lx.control.sidebarActions.update('probe-footer', { value: 'Acme' })),
        // A present key clears even when its value is undefined.
        clearUndefined: await attempt(() => lx.control.sidebarActions.update('probe-footer', { value: missing?.name })),
        clearNull: await attempt(() => lx.control.sidebarActions.update('probe-footer', { value: null })),
        header: await attempt(() => lx.control.sidebarActions.update('probe-header', { value: 'Acme' })),
        third: await attempt(() => lx.control.sidebarActions.replace([
          { id: 'v1', placement: 'footer', icon: 'public/showcase-icon.svg', label: 'One', value: 'a', onSelect() {} },
          { id: 'v2', placement: 'footer', icon: 'public/showcase-icon.png', label: 'Two', value: 'b', onSelect() {} },
          { id: 'v3', placement: 'footer', icon: 'public/sidebar-chat.svg', label: 'Three', value: 'c', onSelect() {} },
        ])),
      };
    });
    expect(result.set.ok).toBeTruthy();
    expect(result.clearUndefined.ok).toBeTruthy();
    expect(result.clearNull.ok).toBeTruthy();
    expect(result.header.ok).toBeFalsy();
    expect(result.header.code).toBe('E_INVALID_ARG');
    expect(result.header.message).toContain('footer-only');
    expect(result.third.ok).toBeFalsy();
    expect(result.third.code).toBe('E_INVALID_ARG');
    expect(result.third.message).toContain('v1, v2, v3');
  });

  await t.step('remove one id, then clear the rest idempotently with replace([])', async () => {
    const removed = await app.logic.eval(async ({ lx }): Promise<Caught> => {
      try {
        await lx.control.sidebarActions.remove('probe-footer');
        return { ok: true };
      } catch (error) {
        const { code, message, data } = error as { code?: string; message?: string; data?: unknown };
        return { ok: false, code: code ?? '', message: String(message ?? error), data: data ?? null };
      }
    });
    expect(removed.ok).toBeTruthy();

    const removedTwice = await app.logic.eval(async ({ lx }): Promise<Caught> => {
      try {
        await lx.control.sidebarActions.remove('probe-footer');
        return { ok: true };
      } catch (error) {
        const { code, message, data } = error as { code?: string; message?: string; data?: unknown };
        return { ok: false, code: code ?? '', message: String(message ?? error), data: data ?? null };
      }
    });
    expect(removedTwice.ok).toBeFalsy();
    expect(removedTwice.code).toBe('E_NOT_FOUND');

    const cleared = await app.logic.eval(async ({ lx }): Promise<Caught> => {
      try {
        await lx.control.sidebarActions.replace([]);
        await lx.control.sidebarActions.replace([]);
        return { ok: true };
      } catch (error) {
        const { code, message, data } = error as { code?: string; message?: string; data?: unknown };
        return { ok: false, code: code ?? '', message: String(message ?? error), data: data ?? null };
      }
    });
    expect(cleared.ok).toBeTruthy();
  });
});

test('set and restore the name and icon the host shows for this app', {
  id: 'HOSTAPP-APP-DISPLAY-001',
  covers: ['lx.control.appDisplay.update', 'lx.control.appDisplay.get'],
  app: SHOWCASE_APP_ID,
}, async (t) => {
  const { app } = bindFixture(t, 'HOSTAPP-APP-DISPLAY-001');
  // The choice persists across launches; restore the defaults however the spec ends.
  t.defer(async () => {
    await app.logic.eval(async ({ lx }) => {
      try { await lx.control.appDisplay.update({ name: null, icon: null }); } catch {}
      return true;
    });
  });

  const result = await app.logic.eval(async ({ lx }) => {
    const setDisplay = lx.control.appDisplay.update as (patch: unknown) => Promise<void>;
    const attempt = async (patch: unknown) => {
      try {
        await setDisplay(patch);
        return { ok: true, code: '' };
      } catch (error) {
        return { ok: false, code: (error as { code?: string }).code ?? '' };
      }
    };
    const packageName = lx.app.info.name;
    const set = await attempt({ name: '  Showcase Brand  ', icon: 'public/showcase-icon.png' });
    const again = await attempt({ name: 'Showcase Brand', icon: 'public/showcase-icon.png' });
    const afterSet = await lx.control.appDisplay.get();
    return {
      set,
      again,
      afterSet,
      svg: await attempt({ icon: 'public/showcase-icon.svg' }),
      nameAfterSet: lx.app.info.name === packageName,
      empty: await attempt({}),
      unknown: await attempt({ title: 'x' }),
      notObject: await attempt('x'),
      multiline: await attempt({ name: 'a\nb' }),
      tooLong: await attempt({ name: 'x'.repeat(65) }),
      remote: await attempt({ icon: 'https://example.com/a.png' }),
      traversal: await attempt({ icon: '../a.png' }),
      notImage: await attempt({ icon: 'lxapp.json' }),
      blankClears: await attempt({ name: '   ', icon: '' }),
      afterClear: await lx.control.appDisplay.get(),
    };
  });
  expect(result.set.ok).toBeTruthy();
  expect(result.again.ok).toBeTruthy();
  expect(result.svg.ok).toBeTruthy();
  expect(result.nameAfterSet).toBeTruthy();
  for (const refused of [
    result.empty, result.unknown, result.notObject, result.multiline, result.tooLong,
    result.remote, result.traversal, result.notImage,
  ]) {
    expect(refused).toEqual({ ok: false, code: 'E_INVALID_ARG' });
  }
  expect(result.afterSet).toEqual({ name: 'Showcase Brand', icon: true });
  expect(result.blankClears.ok).toBeTruthy();
  expect(result.afterClear).toEqual({ name: null, icon: false });
});

test('refuse to move the root main out of main', {
  id: 'HOSTAPP-SHELL-OPENAPP-ROOT-001',
  covers: ['lx.control.workspace.open'],
  app: SHOWCASE_APP_ID,
}, async (t) => {
  const { app } = bindFixture(t, 'HOSTAPP-SHELL-OPENAPP-ROOT-001');

  const result = await app.logic.eval(async ({ lx }): Promise<Caught> => {
    try {
      await lx.control.workspace.open({ app: lx.app.info.appId }, { placement: 'aside' }).opened;
      return { ok: true };
    } catch (error) {
      const { code, message, data } = error as { code?: string; message?: string; data?: unknown };
      return { ok: false, code: code ?? '', message: String(message ?? error), data: data ?? null };
    }
  });

  expect(result.ok).toBeFalsy();
  expect(result.code).toBe('E_INVALID_STATE');
});

test('read the page size class and release its watcher', {
  id: 'HOSTAPP-SURFACE-CTX-001',
  covers: ['Page.env'],
  app: SHOWCASE_APP_ID,
}, async (t) => {
  const { app } = bindFixture(t, 'HOSTAPP-SURFACE-CTX-001');

  const result = await app.logic.eval(({ currentPage }) => {
    const env = currentPage()!.env;
    const first = env.watch(() => {});
    const second = env.watch(() => {});
    first();
    second();
    // Releasing twice must stay inert rather than throwing.
    first();
    return {
      kinds: [typeof first, typeof second], distinct: first !== second,
      sizeClass: env.get().sizeClass, canDock: typeof env.get().canDock,
    };
  });

  expect(result.kinds).toEqual(['function', 'function']);
  expect(result.distinct).toBeTruthy();
  expect(['compact', 'regular']).toContain(result.sizeClass);
  expect(result.canDock).toBe('boolean');
});

test('contrast changes notify once and restoring the original value stops at unsubscribe', {
  id: 'HOSTAPP-CONTRAST-001',
  covers: ['lx.control.preferences.contrast.get', 'lx.control.preferences.contrast.watch', 'lx.control.preferences.contrast.set'],
  app: SHOWCASE_APP_ID,
}, async t => {
  const { app } = bindFixture(t, 'HOSTAPP-CONTRAST-001');
  const result = await app.logic.eval(async ({ lx }) => {
    const contrast = lx.control.preferences.contrast;
    const initial = contrast.get();
    const next = initial === 'auto' ? 'more' : 'auto';
    const seen: string[] = [];
    const stop = contrast.watch(value => seen.push(value));
    const waitFor = async (predicate: () => boolean) => {
      const deadline = Date.now() + 3000;
      while (!predicate()) {
        if (Date.now() > deadline) throw new Error('Contrast change did not arrive');
        await new Promise<void>(resolve => setTimeout(() => resolve(), 25));
      }
    };
    let changed;
    try {
      await contrast.set(next);
      await waitFor(() => seen.includes(next));
      changed = contrast.get();
    } finally {
      stop();
      const restored: string[] = [];
      const off = contrast.watch(value => restored.push(value));
      try {
        await contrast.set(initial);
        await waitFor(() => restored.includes(initial));
      } finally {
        off();
      }
    }
    return { initial, next, changed, seen, restored: contrast.get() };
  });
  expect(result.changed).toBe(result.next);
  expect(result.seen).toEqual([result.initial, result.next]);
  expect(result.restored).toBe(result.initial);
});
