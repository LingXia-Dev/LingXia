import { expect, test } from '@lingxia/test';
import { notDesktop } from './only.js';
import { SHOWCASE_APP_ID } from '@lingxia/test/showcase/helpers/app.js';
import { runtimePlatform } from '@lingxia/test/showcase/helpers/platform.js';
import { bindFixture, eventually } from '@lingxia/test/showcase/helpers/poll.js';
import type { AppSurface } from '@lingxia/logic';
import type { ControlSurfaceTerminalApi, TerminalSettingsApi } from '@lingxia/logic/internal/terminal-settings';

/** What the settings probe keeps on the terminal app's Logic `globalThis`. */
interface TerminalProbeState {
  overrides: Parameters<TerminalSettingsApi['update']>[0] | null;
  off: (() => void) | null;
  events: number[];
}
type TerminalProbeStates = Record<string, TerminalProbeState | undefined>;

const testArgs = globalThis.__LINGXIA_AUTOMATION_HOST__?.args ?? {} as Record<string, string>;
const selectedGate = testArgs.gate?.toLocaleLowerCase();
test.configure({ skip: notDesktop ?? (selectedGate ? 'a --arg gate run selects only its gate' : undefined) });

/**
 * `lx.control.terminal`'s settings members exist only inside the host-bundled Terminal Settings lxapp.
 * The Showcase host bundles it (lingxia.yaml), so the suite opens it and
 * evaluates there — the automation channel is not limited to the Showcase.
 */
const TERMINAL_APP_ID = 'app.lingxia.terminal-settings';
const PROBE_SCHEME = 'showcase-automation-probe';

interface SettingsRoundTrip {
  revision: number;
  size: number;
  defaultSize: number;
  hasOverrides: boolean;
  updated: { outcome: 'saved' | 'conflict'; revision: number; size: number };
  stale: { outcome: 'saved' | 'conflict'; revision: number };
  reset: { outcome: 'saved' | 'conflict'; revision: number; size: number; fontOverride: unknown };
  fonts: { count: number; monospace: boolean; family: string };
  schemes: { count: number; first: string; background: string };
  imported: { name: string; source: string; listed: boolean };
  preview: string;
  conpty: { type: string; supported: boolean };
}

test('read, revise, reset, and preview terminal settings inside the bundled settings lxapp', {
  id: 'TERMINAL-API-001',
  covers: ['lx.control.workspace.open', 'LxAppManager.close'],
  app: SHOWCASE_APP_ID,
  timeout: 60_000,
}, async (t) => {
  const { app, namespace, defer } = bindFixture(t, 'TERMINAL-API-001');
  const platform = await runtimePlatform(app);
  if (!['macos', 'windows'].includes(platform)) {
    throw new Error(`terminal settings require macOS or Windows; got ${platform || 'unknown'}`);
  }
  const manager = t.automation.lxapps;
  const currentApp = async (): Promise<string> => (await manager.current()).appId;
  const stateKey = `__lingxiaTerminal_${namespace.replace(/-/g, '_')}`;

  // The automation manager resolves an lxapp from the dev directory, which a
  // host-bundled one is not in, so the shell is the way to open this.
  // Keep the handle: closing the lxapp leaves its entry in the main switcher,
  // and the surface handle is what closes the workspace with it.
  const surfaceKey = `${stateKey}_surface`;
  await app.logic.eval({ timeout: 20_000 }, async ({ lx }, key, appId) => {
    const surface = lx.control.workspace.open({ app: appId }, { placement: 'main' });
    await surface.opened;
    (globalThis as unknown as Record<string, AppSurface | undefined>)[key] = surface;
  }, surfaceKey, TERMINAL_APP_ID);
  await eventually(currentApp, (appid) => appid === TERMINAL_APP_ID, {
    describe: 'terminal settings to become the current lxapp',
    timeoutMs: 20_000,
  });
  const terminal = t.automation.lxapp(TERMINAL_APP_ID);
  await eventually(() => terminal.logic.eval({ timeout: 5_000 }, () => true), (ready) => ready === true, {
    describe: 'terminal settings Logic runtime to answer',
    timeoutMs: 20_000,
    retryIf: () => true,
  });
  // Handing the workspace back is asserted at the end of the body, where it has
  // the case's own budget; the cleanup hook is only the safety net for a body
  // that failed earlier, and it must stay inside the short defer budget.
  defer(async () => {
    // The handle, not the lxapp close, takes its main out of the switcher.
    await app.logic.eval({ timeout: 5_000 }, async (_, key) => {
      const surfaces = globalThis as unknown as Record<string, AppSurface | undefined>;
      const surface = surfaces[key];
      delete surfaces[key];
      if (surface?.alive) await surface.close();
    }, surfaceKey).catch(() => undefined);
    await manager.close({ app: TERMINAL_APP_ID }).catch(() => undefined);
  });

  await t.step('the ControlSurface follows host language updates', async () => {
    const settings = await terminal.page({ name: 'settings' }, { timeout: 30_000 });
    await expect(settings.view.testId('settings-type')).toBeVisible({ timeout: 30_000 });
    const preference = await app.logic.eval(({ lx }) => lx.control.preferences.language.get());
    try {
      for (const language of ['zh-CN', 'en-US']) {
        await app.logic.eval(async ({ lx }, language) => {
          await lx.control.preferences.language.set(language);
        }, language);
        const heading = language === 'zh-CN' ? '字体' : 'Type';
        await expect(settings.view.getByRole('heading', { name: heading })).toBeVisible({ timeout: 10_000 });
      }
    } finally {
      await app.logic.eval(async ({ lx }, preference) => {
        await lx.control.preferences.language.set(preference);
      }, preference);
    }
  });

  const result: SettingsRoundTrip = await terminal.logic.eval({ timeout: 30_000 }, async ({ lx }, key, probeScheme) => {
    const t = lx.control.terminal as ControlSurfaceTerminalApi;
    const state: TerminalProbeState = { overrides: null, off: null, events: [] };
    (globalThis as unknown as TerminalProbeStates)[key] = state;

    const first = await t.settings.get();
    state.overrides = JSON.parse(JSON.stringify(first.overrides));
    state.off = t.settings.onChange((snapshot) => state.events.push(snapshot.revision));

    const nextSize = first.value.font.size + 1;
    const updated = await t.settings.update({ font: { size: nextSize }, baseRevision: first.revision });
    const stale = await t.settings.update({ font: { size: nextSize }, baseRevision: first.revision });
    const reset = await t.settings.reset({ baseRevision: updated.snapshot.revision, scope: 'font' });

    const fonts = await t.fonts.list();
    const schemes = await t.colorSchemes.list();
    const source = schemes[0];
    const imported = await t.colorSchemes.import({
      text: JSON.stringify(source.scheme),
      name: probeScheme,
      overwrite: true,
    });
    const listed = (await t.colorSchemes.list()).some((entry) => entry.name === probeScheme);

    const preview = t.colorSchemes.createPreview();
    await preview.show(source.name);
    await preview.clear();
    await preview.close();

    return {
      revision: first.revision,
      size: first.value.font.size,
      defaultSize: first.defaults.font.size,
      hasOverrides: Object.keys(first.overrides).length > 0,
      updated: { outcome: updated.outcome, revision: updated.snapshot.revision, size: updated.snapshot.value.font.size },
      stale: { outcome: stale.outcome, revision: stale.snapshot.revision },
      reset: { outcome: reset.outcome, revision: reset.snapshot.revision, size: reset.snapshot.value.font.size, fontOverride: reset.snapshot.overrides.font ?? null },
      fonts: { count: fonts.length, monospace: fonts.every((font) => typeof font.monospace === 'boolean'), family: fonts[0]?.family ?? '' },
      schemes: { count: schemes.length, first: source.name, background: source.scheme.background ?? null },
      imported: { name: imported.name, source: imported.source, listed },
      preview: 'shown, cleared, closed',
      conpty: { type: typeof t.conpty, supported: lx.supports('control.terminal.conpty') },
    };
  }, stateKey, PROBE_SCHEME);

  await t.step('settings: revision-checked update, change event, stale rejection, scoped reset', async () => {
    expect(typeof result.revision).toBe('number');
    expect(result.updated.outcome).toBe('saved');
    expect(result.updated.revision).toBe(result.revision + 1);
    expect(result.updated.size).toBe(result.size + 1);
    // onChange is delivered after the writes return and coalesces to the latest
    // snapshot, so the reset's revision is what a listener must eventually see.
    const events = await eventually(
      () => terminal.logic.eval((_, key) => (globalThis as unknown as TerminalProbeStates)[key]?.events ?? [], stateKey),
      (revisions) => revisions.includes(result.reset.revision),
      { describe: 'onChange to report the latest revision', timeoutMs: 10_000 },
    );
    expect(events.length).toBeGreaterThanOrEqual(1);
    expect(result.stale.outcome).toBe('conflict');
    expect(result.stale.revision).toBe(result.updated.revision);
    expect(result.reset.outcome).toBe('saved');
    expect(result.reset.revision).toBeGreaterThan(result.updated.revision);
    expect(result.reset.size).toBe(result.defaultSize);
    expect(result.reset.fontOverride).toBe(null);
  });

  await t.step('fonts and colour schemes are real inventories', async () => {
    expect(result.fonts.count).toBeGreaterThan(0);
    expect(result.fonts.monospace).toBe(true);
    expect(result.fonts.family.length).toBeGreaterThan(0);
    expect(result.schemes.count).toBeGreaterThan(0);
    expect(result.schemes.background.startsWith('#')).toBe(true);
    expect(result.imported.name).toBe(PROBE_SCHEME);
    expect(result.imported.source).toBe('imported');
    expect(result.imported.listed).toBe(true);
    expect(result.preview).toBe('shown, cleared, closed');
  });

  await t.step('the Windows runtime namespace is always there; support follows the platform', async () => {
    expect(result.conpty).toEqual({ type: 'object', supported: platform === 'windows' });
  });

  await t.step('hand the host back its own settings and its root main', async () => {
    await terminal.logic.eval({ timeout: 15_000 }, async ({ lx }, key) => {
      const states = globalThis as unknown as TerminalProbeStates;
      const state = states[key];
      state?.off?.();
      if (state?.overrides) {
        const { settings } = lx.control.terminal as ControlSurfaceTerminalApi;
        const latest = await settings.get();
        await settings.update({ ...state.overrides, baseRevision: latest.revision });
      }
      delete states[key];
    }, stateKey);
    await app.logic.eval({ timeout: 20_000 }, async (_, key) => {
      const surfaces = globalThis as unknown as Record<string, AppSurface | undefined>;
      const surface = surfaces[key];
      if (surface) await surface.close();
      delete surfaces[key];
    }, surfaceKey);
    await eventually(currentApp, (appid) => appid === SHOWCASE_APP_ID, {
      describe: 'showcase to be current again after closing terminal settings',
      timeoutMs: 15_000,
    });
    // Opening an lxapp as a main puts it in the host's main switcher, and the
    // current-lxapp answer returns to the Showcase before that switcher does.
    // Every workspace case after this one starts from the root main, so this
    // case has to hand it back — or say plainly that it could not.
    const layout = await eventually(
      () => app.surfaceLayout(),
      (snapshot) => snapshot.activeMainId === snapshot.mainSwitcher.rootSurfaceId,
      { describe: 'the root main to be active again after closing terminal settings', timeoutMs: 20_000 },
    );
    expect(layout.mains.includes(TERMINAL_APP_ID)).toBe(false);
  });
});
