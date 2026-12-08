import { expect, test } from '@lingxia/test';
import { SHOWCASE_APP_ID } from '@lingxia/test/showcase/helpers/app.js';
import { bindFixture } from '@lingxia/test/showcase/helpers/poll.js';

/**
 * Capability profile for device APIs whose contract differs by platform. On a
 * desktop the haptics and the dialer are absent, and the published contract
 * is a stable synchronous E_NOT_SUPPORTED — that rejection is the behaviour
 * this suite proves. On a phone they are real and belong to the device lab.
 */
const platform = globalThis.__LINGXIA_AUTOMATION_HOST__?.control?.platform?.toLowerCase();
const DESKTOP = ['macos', 'windows'];
const desktopSkip = platform && DESKTOP.includes(platform) ? undefined : 'desktop hosts only';

test('reject haptics with E_NOT_SUPPORTED on a desktop', {
  skip: desktopSkip,
  id: 'DEVICE-ABSENT-001',
  covers: ['lx.device.haptics'],
  app: SHOWCASE_APP_ID,
  reason: 'absent-proven contract is desktop-only; PEND-DEVICE-FB-001 owns the mobile behaviour',
}, async (t) => {
  const { app } = bindFixture(t, 'DEVICE-ABSENT-001');
  const stackBefore = (await app.nav.stack()).map((page) => page.name);

  const outcomes = await app.logic.eval(({ lx }) => {
    const attempt = (fn: () => unknown): { threw: boolean; code?: string; message?: string } => {
      try { fn(); return { threw: false }; }
      catch (error) {
        const failure = error as { code?: string; message?: string } | null;
        return { threw: true, code: failure?.code ?? '', message: String(failure?.message) };
      }
    };
    return {
      selection: attempt(() => lx.device.haptics()),
      short: attempt(() => lx.device.haptics('short')),
      long: attempt(() => lx.device.haptics('long')),
    };
  });

  for (const [name, outcome] of Object.entries(outcomes)) {
    // Synchronous, not a rejected promise: a caller with no try/catch sees it immediately.
    expect(outcome.threw).toBe(true);
    expect(`${name}:${outcome.code}`).toBe(`${name}:E_NOT_SUPPORTED`);
  }
  // An unsupported call must not have moved the app anywhere.
  expect((await app.nav.stack()).map((page) => page.name)).toEqual(stackBefore);
});

/** Orientation is a real setting on a phone and on macOS, and absent on Windows. */
const ORIENTATION_SUPPORT: Record<string, boolean> = {
  macos: true,
  android: true,
  ios: true,
  harmony: true,
  windows: false,
};

test('accept both device orientations and reject an unknown one', {
  id: 'DEVICE-ORIENTATION-001',
  covers: ['page.orientation.lock', 'page.orientation.unlock', 'lx.device.orientation.get'],
  app: SHOWCASE_APP_ID,
}, async (t) => {
  const { app, defer } = bindFixture(t, 'DEVICE-ORIENTATION-001');
  // The Runner reports its own target, not the OS it runs on; ask the host.
  const os = platform === 'runner'
    ? (await app.logic.eval(({ lx }) => lx.host.info.os)).toLowerCase()
    : platform ?? '';
  const supported = ORIENTATION_SUPPORT[os] ?? true;
  defer(async () => {
    // Removing the lock hands each page its own `config.orientation` back.
    await app.logic.eval(({ currentPage }) => { currentPage()?.orientation.unlock(); return true; }).catch(() => undefined);
  });

  const result = await app.logic.eval(({ lx, currentPage }) => {
    const page = currentPage();
    if (!page) throw new Error('no current page');
    // 'sideways' is not an orientation: the probe passes it on purpose.
    const setOrientation = page.orientation.lock as (value: string) => void;
    const attempt = (value: string): { ok: boolean; code?: string } => {
      try { setOrientation(value); return { ok: true }; }
      catch (error) { return { ok: false, code: (error as { code?: string } | null)?.code }; }
    };
    const landscape = attempt('landscape');
    // `get` reports the lock itself, so it answers before the window turns.
    const lockedTo = lx.device.orientation.get();
    return {
      landscape,
      lockedTo,
      portrait: attempt('portrait'),
      unlock: (() => {
        try { page.orientation.unlock(); return { ok: true }; }
        catch (error) { return { ok: false, code: (error as { code?: string } | null)?.code }; }
      })(),
      invalid: attempt('sideways'),
    };
  });

  if (!supported) {
    // Absent-proven: a host without orientation rejects with a stable code
    // rather than silently pretending it rotated.
    expect(result.landscape.ok).toBe(false);
    expect(result.landscape.code).toBe('E_NOT_SUPPORTED');
    expect(result.portrait.code).toBe('E_NOT_SUPPORTED');
    return;
  }
  expect(result.landscape.ok).toBe(true);
  expect(result.lockedTo).toBe('landscape');
  expect(result.portrait.ok).toBe(true);
  expect(result.unlock.ok).toBe(true);
  expect(result.invalid.ok).toBe(false);
  expect(result.invalid.code).toBe('E_INVALID_ARG');
});
