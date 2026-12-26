import { expect, test, type Fixture, type TestApp, type TestView } from '@lingxia/test';
import { hostDesktopWindow, notDesktop } from './only.js';
import type { Automation, DesktopAxNode, DesktopWindowInfo } from '@lingxia/logic/automation';
import { runtimePlatform } from '@lingxia/test/showcase/helpers/platform.js';
import { bindFixture, eventually } from '@lingxia/test/showcase/helpers/poll.js';
import { SHOWCASE_APP_ID } from '@lingxia/test/showcase/helpers/app.js';
import { openDemo } from '../../open-demo';

const testArgs = globalThis.__LINGXIA_AUTOMATION_HOST__?.args ?? {} as Record<string, string>;
const targetPlatform = globalThis.__LINGXIA_AUTOMATION_HOST__?.control?.platform?.toLocaleLowerCase();
const selectedGate = testArgs.gate?.toLocaleLowerCase();

const FULL_DRAG_STRIP_HEIGHT = 28;

/**
 * The top inset a page in a full-chrome window gets: the runtime's drag strip, or the macOS
 * title bar it lies under when that is taller (28 pt before macOS 26, 32 from it). AppKit
 * centres the traffic lights in the title bar, so the close button gives its height; both
 * rects come from the window's accessibility tree, which places them consistently.
 */
async function fullChromeTopInset(
  desktop: Automation['desktop'],
  platform: string,
  window: DesktopWindowInfo,
): Promise<number> {
  if (platform !== 'macos') return FULL_DRAG_STRIP_HEIGHT;
  // An opening window grows into its requested width; measure it once it is there.
  const frame = await eventually(
    async () => (await desktop.ax.query({ window: window.id, match: 'role:window', all: true })
      .catch(() => [] as DesktopAxNode[]))[0],
    (node) => node !== undefined && node.rect.w === 480,
    { timeoutMs: 10_000, describe: `window ${window.id} at its requested width` },
  );
  const close = await captionButton(desktop, window, captionTarget(platform, 'close'));
  const titleBar = 2 * (close.rect.y - frame.rect.y) + close.rect.h;
  return Math.max(FULL_DRAG_STRIP_HEIGHT, titleBar);
}

interface OpenedWindow {
  key: string | null;
  kind: string;
  realized: string;
  visible: boolean;
  alive: boolean;
  chrome: string;
}

/** The members of a page surface handle these probes use. */
interface SurfaceHandle {
  readonly alive: boolean;
  readonly visible: { get(): boolean };
  readonly closed: Promise<{ reason?: string }>;
  close(): Promise<void>;
  send(message: unknown): void;
  onMessage(handler: (message: { message?: string; timestamp?: number }) => void): () => void;
}

/** What a spec keeps on Logic's `globalThis` between evals. */
interface HeldSurface {
  handle?: SurfaceHandle | null;
  closed?: number | Array<{ reason?: string }>;
  messages?: Array<{ message?: string; timestamp?: number }>;
  off?: (() => void) | null;
}

interface SurfacePageSnapshot {
  text: string;
  topInset: number;
  showCount: number;
}

async function desktopPlatform(t: Fixture): Promise<string> {
  const app = t.automation.lxapp(SHOWCASE_APP_ID);
  const actual = await runtimePlatform(app);
  if (!['macos', 'windows'].includes(actual)) {
    throw new Error(
      `surface window tests require macOS or Windows; got ${actual || 'unknown'}`,
    );
  }
  if (targetPlatform && targetPlatform !== actual) {
    throw new Error(`requested ${targetPlatform}, but the running showcase reports ${actual}`);
  }
  return actual;
}

async function closeKeyedSurface(app: TestApp, key: string): Promise<void> {
  await app.logic.eval({ timeout: 15_000 }, async ({ lx }, key) => {
    const handle = lx.nav.surface(key) as unknown as SurfaceHandle | null;
    if (handle) await handle.close();
  }, key);
}

async function openWindow(
  app: TestApp,
  chrome: 'system' | 'full',
  key: string,
): Promise<OpenedWindow> {
  return await app.logic.eval({ timeout: 20_000 }, async ({ lx }, chrome, key): Promise<OpenedWindow> => {
    const handle = lx.nav.open({ page: 'surface', params: { fixture: key, chrome } }, {
      placement: 'window',
      chrome,
      key,
      size: { width: 480, height: 640 },
    });
    // The handle comes back at once; it is visible once its window opened.
    await handle.opened;
    return {
      key: handle.key ?? null,
      kind: handle.kind,
      realized: handle.placement,
      visible: handle.visible.get(),
      alive: handle.alive,
      chrome,
    };
  }, chrome, key);
}

/** Bind the page the surface window just opened (one at a time) and wait for it to render. */
async function waitForSurfacePage(
  app: TestApp,
  fixture: string,
  expectedTopInset: number,
): Promise<{ view: TestView; snapshot: SurfacePageSnapshot }> {
  const { view } = await app.page({ name: 'surface' }, { timeout: 15_000 });
  await view.testId('surface-page').waitFor({ state: 'visible', timeout: 15_000 });
  const snapshot = await eventually(
    async (): Promise<SurfacePageSnapshot> => ({
      text: await view.testId('surface-query').textContent(),
      topInset: Number(await view.testId('surface-top-inset').textContent()),
      showCount: Number((await view.testId('surface-show-count').textContent()).trim() || 0),
    }),
    (snapshot) => (
      typeof snapshot?.text === 'string'
      && snapshot.text.includes(fixture)
      && snapshot.topInset === expectedTopInset
      && snapshot.showCount >= 1
    ),
    {
      timeoutMs: 10_000,
      describe: `surface window page ${fixture} with topInset ${expectedTopInset}`,
    });
  return { view, snapshot };
}

async function hostPidOf(automation: Pick<Automation, 'lxapps' | 'desktop'>): Promise<number> {
  const host = await hostDesktopWindow(automation);
  if (!host) throw new Error('the host window is not on the desktop');
  return host.pid;
}

/** A window the host opened since `before`; another app's window can join the list any time. */
function newSurfaceWindow(
  hostPid: number,
  before: readonly DesktopWindowInfo[],
  after: readonly DesktopWindowInfo[],
): DesktopWindowInfo | undefined {
  const known = new Set(before.map((window) => window.id));
  const requestedSizeDistance = (window: DesktopWindowInfo): number => (
    Math.abs(window.bounds.w - 480) + Math.abs(window.bounds.h - 640)
  );
  return after
    .filter((window) => (
      window.visible
      && !window.minimized
      && window.pid === hostPid
      && !known.has(window.id)
      && window.process.toLocaleLowerCase() !== 'msedgewebview2'
      && window.bounds.w >= 400
      && window.bounds.h >= 400
    ))
    // The surface window was just presented with activate: true, so it is the
    // frontmost of any new window; size proximity only breaks ties.
    .sort((left, right) => (
      left.z - right.z || requestedSizeDistance(left) - requestedSizeDistance(right)
    ))[0];
}

test.configure({ skip: notDesktop ?? (selectedGate ? 'a --arg gate run selects only its gate' : undefined) });

test('native close disposes a secondary window in the dock and tray host', {
  id: 'DESKTOP-SURFACE-NATIVE-CLOSE-001',
  covers: ['PageSurface.closed', 'PageSurface.alive', 'PageSurface.visible'],
  app: SHOWCASE_APP_ID,
}, async (t) => {
  const { app, namespace, defer } = bindFixture(t, 'DESKTOP-SURFACE-NATIVE-CLOSE-001');
  await desktopPlatform(t);
  const desktop = t.automation.desktop;
  const hostPid = await hostPidOf(t.automation);
  const key = `${namespace}-native-close`;
  const stateKey = `__surfaceNativeClose_${namespace.replace(/-/g, '_')}`;
  defer(() => closeKeyedSurface(app, key));
  defer(async () => {
    await app.logic.eval((_, stateKey) => { delete (globalThis as unknown as Record<string, HeldSurface | undefined>)[stateKey]; }, stateKey);
  });
  const before = await desktop.windows();
  await openWindow(app, 'system', key);
  await waitForSurfacePage(app, key, 0);
  const window = await eventually(
    async () => newSurfaceWindow(hostPid, before, await desktop.windows()),
    (window) => !!window,
    { describe: 'secondary native window to appear', timeoutMs: 10_000 },
  );
  if (!window) throw new Error('secondary native window was not found');
  await app.logic.eval(({ lx }, key, stateKey) => {
    const handle = lx.nav.surface(key) as unknown as SurfaceHandle;
    const state = { handle, closed: 0 };
    void handle.closed.then(() => { state.closed++; });
    (globalThis as unknown as Record<string, HeldSurface | undefined>)[stateKey] = state;
  }, key, stateKey);
  // Showcase declares a nonexclusive tray. Native close must reach the surface
  // close handler, rather than merely hiding its HWND because a tray exists.
  await desktop.window.close({ window: window.id });
  const state = await eventually(
    () => app.logic.eval((_, stateKey) => {
      const state = (globalThis as unknown as Record<string, HeldSurface | undefined>)[stateKey]!;
      return { alive: state.handle!.alive, visible: state.handle!.visible.get(), closed: state.closed as number };
    }, stateKey),
    (state) => !state.alive && !state.visible && state.closed > 0,
    { describe: 'native close to dispose the surface and notify its owner', timeoutMs: 10_000 },
  );
  expect(state.closed).toBe(1);
});

test('open a page window with system chrome and with full chrome', {
  id: 'DESKTOP-SURFACE-WINDOW-001',
  covers: [
    'lx.nav.go',
    'lx.nav.open',
    'lx.nav.surface',
    'lx.supports',
    'PageSurface.kind',
    'PageSurface.placement',
    'PageSurface.opened',
    'PageSurface.key',
    'PageSurface.alive',
    'PageSurface.visible',
  ],
  app: SHOWCASE_APP_ID,
  timeout: 90_000,
}, async (t) => {
  const { app, namespace, defer } = bindFixture(t, 'DESKTOP-SURFACE-WINDOW-001');
  const platform = await desktopPlatform(t);
  const desktop = t.automation.desktop;
  const hostPid = await hostPidOf(t.automation);
  const fullOffered = await app.logic.eval(({ lx }) => !!lx.supports('nav.window.fullChrome'));
  expect(fullOffered).toBeTruthy();

  const chromes: Array<'system' | 'full'> = ['system', 'full'];
  const seen = new Map<string, { topInset: number; window: DesktopWindowInfo }>();

  for (const chrome of chromes) {
    const key = `${namespace}-${chrome}`;
    defer(() => closeKeyedSurface(app, key));

    const before = await desktop.windows();
    const opened = await openWindow(app, chrome, key);
    expect(opened.kind).toBe('page');
    expect(opened.realized).toBe('window');
    expect(opened.key).toBe(key);
    expect(opened.visible).toBeTruthy();
    expect(opened.alive).toBeTruthy();

    const window = await eventually(
      () => desktop.windows(),
      (windows) => newSurfaceWindow(hostPid, before, windows) !== undefined,
      {
        timeoutMs: 10_000,
        describe: `${chrome} chrome surface window on ${platform}`,
      },
    ).then((windows) => newSurfaceWindow(hostPid, before, windows));
    if (!window) {
      throw new Error(`${chrome} chrome did not create a visible top-level window`);
    }
    const topInset = chrome === 'full' ? await fullChromeTopInset(desktop, platform, window) : 0;
    const { snapshot } = await waitForSurfacePage(app, key, topInset);
    expect(snapshot.text).toContain(key);
    expect(snapshot.topInset).toBe(topInset);
    // Presenting a window drives exactly one visibility transition, however
    // many times the platform and the opener report it.
    expect(snapshot.showCount).toBe(1);
    // The window shows before it takes the requested content size: read its frame once the page
    // inside is up, not the frame it first appeared with.
    const sized = (await desktop.windows()).find((candidate) => candidate.id === window.id) ?? window;
    seen.set(chrome, { topInset: snapshot.topInset, window: sized });

    await closeKeyedSurface(app, key);
    await eventually(
      () => app.logic.eval(({ lx }, key) => lx.nav.surface(key) == null, key),
      (closed) => closed === true,
      { describe: `${chrome} chrome surface to close`, timeoutMs: 10_000 });
  }

  const system = seen.get('system');
  const full = seen.get('full');
  if (!system || !full) {
    throw new Error('expected both system and full chrome windows');
  }
  expect(system.topInset).toBe(0);
  expect(full.topInset).toBeGreaterThanOrEqual(FULL_DRAG_STRIP_HEIGHT);
  // Both windows belong to this host process; a stranger's window matching the
  // size filter would not.
  expect(full.window.pid).toBe(system.window.pid);
  if (platform === 'windows') {
    // Full chrome has no system title bar, so the same requested content
    // size yields a shorter outer frame than system chrome.
    expect(full.window.bounds.h).toBeLessThan(system.window.bounds.h);
  }
});

/**
 * How a caption button is found. macOS names its traffic lights in the system language,
 * so they are found by their fixed order (close, minimize, zoom); Windows by name.
 */
type CaptionTarget = { label: string; names: string[] } | { label: string; order: number };

function captionTarget(
  platform: string,
  kind: 'minimize' | 'maximize' | 'close',
  maximized = false,
): CaptionTarget {
  if (platform === 'macos') {
    return { label: kind, order: kind === 'close' ? 0 : kind === 'minimize' ? 1 : 2 };
  }
  if (kind === 'close') return { label: kind, names: ['Close', '关闭'] };
  if (kind === 'minimize') return { label: kind, names: ['Minimize', '最小化'] };
  return { label: kind, names: maximized ? ['Restore', '还原'] : ['Maximize', '最大化'] };
}

function nameMatchesKeyword(name: string, keyword: string): boolean {
  return name.toLocaleLowerCase().includes(keyword.toLocaleLowerCase());
}

function inWindowCaption(window: DesktopWindowInfo, node: DesktopAxNode): boolean {
  // macOS traffic lights sit a few points past the reported frame.
  const slop = 12;
  const top = window.bounds.y - slop;
  const bottom = window.bounds.y + Math.min(48, Math.max(28, Math.round(window.bounds.h * 0.12))) + slop;
  return node.role === 'button'
    && node.enabled
    && node.rect.w > 0
    && node.rect.h > 0
    && node.rect.y + node.rect.h > top
    && node.rect.y < bottom
    && node.rect.x >= window.bounds.x - slop
    && node.rect.x + node.rect.w <= window.bounds.x + window.bounds.w + slop;
}

async function captionButton(
  desktop: Automation['desktop'],
  window: DesktopWindowInfo,
  target: CaptionTarget,
): Promise<DesktopAxNode> {
  let observation = 'no caption button';
  const node = await eventually(
    async () => {
      const current = await desktop.window.status({ window: window.id });
      if ('order' in target) {
        const nodes = await desktop.ax.query({ window: current.id, match: 'role:button', all: true })
          .catch(() => [] as DesktopAxNode[]);
        // The tree may list a button more than once; one per place.
        const caption = nodes
          .filter((candidate) => inWindowCaption(current, candidate))
          .filter((candidate, index, all) => all.findIndex((other) => (
            other.rect.x === candidate.rect.x && other.rect.y === candidate.rect.y
          )) === index)
          .sort((a, b) => a.rect.x - b.rect.x);
        observation = caption.map((node) => `${node.name}@${node.rect.x}`).join(', ') || 'none';
        return caption.length >= 3 ? caption[target.order] : undefined;
      }
      for (const name of target.names) {
        const nodes = await desktop.ax.query({
          window: current.id,
          match: `name:${name}`,
          all: true,
        }).catch(() => [] as DesktopAxNode[]);
        const match = nodes.find((candidate) => (
          nameMatchesKeyword(candidate.name, name) && inWindowCaption(current, candidate)
        ));
        if (match) return match;
        observation = `${name}: ${nodes.map((node) => `${node.role}/${node.name}`).join(', ') || 'none'}`;
      }
      return undefined;
    },
    (node): node is DesktopAxNode => node !== undefined,
    { timeoutMs: 10_000, describe: `caption ${target.label}` },
  );
  if (!node) throw new Error(`caption ${target.label} was not found; last AX: ${observation}`);
  return node;
}

async function invokeCaption(
  desktop: Automation['desktop'],
  window: DesktopWindowInfo,
  target: CaptionTarget,
): Promise<void> {
  const node = await captionButton(desktop, window, target);
  await desktop.ax.invoke({ window: window.id, match: `id:${node.id}` });
}

test('caption buttons stay on top and can close both chrome modes', {
  id: 'DESKTOP-SURFACE-WINDOW-CHROME-001',
  covers: ['lx.nav.go', 'PageSurface.alive', 'PageSurface.visible', 'PageSurface.closed'],
  app: SHOWCASE_APP_ID,
  timeout: 120_000,
}, async (t) => {
  const { app, namespace, defer } = bindFixture(t, 'DESKTOP-SURFACE-WINDOW-CHROME-001');
  const platform = await desktopPlatform(t);
  const desktop = t.automation.desktop;
  const hostPid = await hostPidOf(t.automation);
  const chromes: Array<'system' | 'full'> = ['system', 'full'];

  for (const chrome of chromes) {
    const key = `${namespace}-${chrome}`;
    defer(() => closeKeyedSurface(app, key));
    const captionKey = `__surfaceCaption_${namespace}_${chrome}`;
    defer(async () => {
      await app.logic.eval((_, captionKey) => { delete (globalThis as unknown as Record<string, HeldSurface | undefined>)[captionKey]; }, captionKey);
    });
    const before = await desktop.windows();
    await openWindow(app, chrome, key);
    const opened = await eventually(
      () => desktop.windows(),
      (windows) => newSurfaceWindow(hostPid, before, windows) !== undefined,
      { timeoutMs: 10_000, describe: `${chrome} chrome window for caption checks` },
    ).then((windows) => newSurfaceWindow(hostPid, before, windows));
    if (!opened) throw new Error(`${chrome} chrome window was not found`);
    await waitForSurfacePage(app, key, chrome === 'full' ? await fullChromeTopInset(desktop, platform, opened) : 0);

    await desktop.window.activate({ window: opened.id });
    const current = await desktop.window.status({ window: opened.id });
    expect((await captionButton(
      desktop,
      current,
      captionTarget(platform, 'close'),
    )).name.trim().length).toBeGreaterThan(0);

    if (platform === 'windows') {
      await invokeCaption(desktop, current, captionTarget(platform, 'maximize', false));
      await eventually(
        () => desktop.window.status({ window: opened.id }),
        (status) => status.maximized,
        { timeoutMs: 8_000, describe: `${chrome} caption maximize` },
      );
      await invokeCaption(
        desktop,
        await desktop.window.status({ window: opened.id }),
        captionTarget(platform, 'maximize', true),
      );
      await eventually(
        () => desktop.window.status({ window: opened.id }),
        (status) => !status.maximized,
        { timeoutMs: 8_000, describe: `${chrome} caption restore` },
      );
      await invokeCaption(
        desktop,
        await desktop.window.status({ window: opened.id }),
        captionTarget(platform, 'minimize'),
      );
      await eventually(
        () => desktop.window.status({ window: opened.id }),
        (status) => status.minimized,
        { timeoutMs: 8_000, describe: `${chrome} caption minimize` },
      );
      await desktop.window.activate({ window: opened.id });
      await eventually(
        () => desktop.window.status({ window: opened.id }),
        (status) => !status.minimized && status.visible,
        { timeoutMs: 8_000, describe: `${chrome} window restored after minimize` },
      );
    }

    await app.logic.eval(({ lx }, key, captionKey) => {
      const handle = lx.nav.surface(key) as unknown as SurfaceHandle;
      const state = { handle, closed: 0 };
      void handle.closed.then(() => { state.closed++; });
      (globalThis as unknown as Record<string, HeldSurface | undefined>)[captionKey] = state;
    }, key, captionKey);
    const closable = await desktop.window.status({ window: opened.id });
    await desktop.window.activate({ window: closable.id });
    await invokeCaption(desktop, closable, captionTarget(platform, 'close'));
    const state = await eventually(
      () => app.logic.eval((_, captionKey) => {
        const state = (globalThis as unknown as Record<string, HeldSurface | undefined>)[captionKey]!;
        return { alive: state.handle!.alive, visible: state.handle!.visible.get(), closed: state.closed as number };
      }, captionKey),
      (state) => !state.alive && !state.visible && state.closed > 0,
      { timeoutMs: 10_000, describe: `${chrome} chrome caption close to dispose the surface` },
    );
    expect(state.closed).toBe(1);
    await app.logic.eval((_, captionKey) => { delete (globalThis as unknown as Record<string, HeldSurface | undefined>)[captionKey]; }, captionKey)
      .catch(() => undefined);
  }
});

test('deliver a child page message to its opener before closing', {
  id: 'DESKTOP-SURFACE-MESSAGE-001',
  covers: ['PageSurface.onMessage', 'PageHandle.onMessage', 'PageHandle.send'],
  app: SHOWCASE_APP_ID,
}, async (t) => {
  const { app, namespace, defer } = bindFixture(t, 'DESKTOP-SURFACE-MESSAGE-001');
  await desktopPlatform(t);
  const key = `${namespace}-message`;
  const stateKey = `__lingxiaSurfaceMessage_${namespace.replace(/-/g, '_')}`;
  const marker = `surface-message-${namespace}`;

  defer(() => closeKeyedSurface(app, key));
  defer(async () => {
    await app.logic.eval((_, stateKey) => {
      const held = globalThis as unknown as Record<string, HeldSurface | undefined>;
      const state = held[stateKey];
      if (state?.off) state.off();
      delete held[stateKey];
    }, stateKey).catch(() => undefined);
  });

  const opened = await openWindow(app, 'system', key);
  expect(opened.kind).toBe('page');
  const { view: surface } = await waitForSurfacePage(app, key, 0);

  await app.logic.eval(({ lx }, key, stateKey) => {
    const handle = lx.nav.surface(key) as unknown as SurfaceHandle | null;
    if (!handle) throw new Error('message surface was not registered');
    const state: HeldSurface = { messages: [], off: null };
    state.off = handle.onMessage((message) => state.messages!.push(message));
    (globalThis as unknown as Record<string, HeldSurface | undefined>)[stateKey] = state;
  }, key, stateKey);

  await surface.testId('surface-message').fill(marker);
  await surface.testId("surface-send-message").click();

  const messages = await eventually(
    () => app.logic.eval((_, stateKey) => (globalThis as unknown as Record<string, HeldSurface | undefined>)[stateKey]?.messages ?? [], stateKey),
    (value) => value.some((message) => message.message === marker),
    { describe: 'surface message delivered to opener', timeoutMs: 10_000 },
  );
  const received = messages.find((message) => message.message === marker);
  expect(typeof received?.timestamp).toBe('number');

  await eventually(
    () => app.logic.eval(({ lx }, key) => lx.nav.surface(key) == null, key),
    (closed) => closed === true,
    { describe: 'messaging surface to close itself', timeoutMs: 10_000 },
  );
});

test('push a message from the opener into its page window', {
  id: 'DESKTOP-SURFACE-POST-001',
  covers: ['PageSurface.send', 'PageSurface.close', 'PageHandle.close', 'PageSurface.closed', 'PageSurface.alive'],
  app: SHOWCASE_APP_ID,
}, async (t) => {
  const { app, namespace, defer } = bindFixture(t, 'DESKTOP-SURFACE-POST-001');
  await desktopPlatform(t);
  const key = `${namespace}-post`;
  const stateKey = `__lingxiaSurfacePost_${namespace.replace(/-/g, '_')}`;
  defer(() => closeKeyedSurface(app, key));

  const opened = await openWindow(app, 'system', key);
  expect(opened.alive).toBeTruthy();
  const { view: surface } = await waitForSurfacePage(app, key, 0);

  await app.logic.eval(({ lx }, key, namespace) => {
    const handle = lx.nav.surface(key) as unknown as SurfaceHandle | null;
    if (!handle) throw new Error('post surface was not registered');
    handle.send({ ping: namespace });
  }, key, namespace);
  const inbound = await eventually(
    async () => ({
      text: (await surface.testId('surface-inbound').textContent()).trim(),
      count: (await surface.testId('surface-received-count').textContent()).trim(),
    }),
    (value) => value.text.includes(namespace),
    { describe: 'opener message to reach the surface page', timeoutMs: 10_000 },
  );
  expect(JSON.parse(inbound.text)).toEqual({ ping: namespace });
  expect(inbound.count).toBe('1');

  // Closing from the opener flips `alive` on the same handle once the native
  // close lands — after close() itself resolves, so observe rather than read.
  await app.logic.eval({ timeout: 15_000 }, async ({ lx }, key, stateKey) => {
    const handle = lx.nav.surface(key) as unknown as SurfaceHandle;
    const closed: Array<{ reason?: string }> = [];
    void handle.closed.then((event) => closed.push(event));
    (globalThis as unknown as Record<string, HeldSurface | undefined>)[stateKey] = { handle, closed };
    await handle.close();
  }, key, stateKey);
  defer(async () => {
    await app.logic.eval((_, stateKey) => { delete (globalThis as unknown as Record<string, HeldSurface | undefined>)[stateKey]; }, stateKey)
      .catch(() => undefined);
  });
  const closed = await eventually(
    () => app.logic.eval((_, stateKey) => {
      const state = (globalThis as unknown as Record<string, HeldSurface | undefined>)[stateKey]!;
      return {
        alive: state.handle!.alive,
        visible: state.handle!.visible.get(),
        closed: (state.closed as Array<{ reason?: string }>).map((event) => ({ reason: event.reason ?? null })),
      };
    }, stateKey),
    (state) => !state.alive && !state.visible && state.closed.length >= 1,
    { describe: 'closed surface handle to report alive=false, visible=false, and settle closed', timeoutMs: 10_000 },
  );
  expect(closed.closed.length).toBe(1);
  expect(closed.closed[0]?.reason).toBe('api');
});

// Appearance is product state: one change repaints every window, not just the one in front.
test('the product appearance switches every window together', {
  id: 'DESKTOP-APPEARANCE-WINDOWS-001',
  covers: ['lx.control.preferences.appearance.set'],
  start: openDemo('theme'),
  timeout: 60_000,
}, async (t) => {
  await desktopPlatform(t);
  const app = t.app;
  const preference = await app.logic.eval(({ lx }) => lx.control.preferences.appearance.get() ?? null);
  if (preference === null) t.skip('this host does not let an lxapp set its appearance');
  t.defer(() => app.logic.eval(({ lx }, look) => lx.control.preferences.appearance.set(look), preference!));
  await app.logic.eval(({ lx }) => lx.control.preferences.appearance.set('light'));

  // The main window's page starts reading the appearance, so its state names the scheme it renders.
  // Bound to this page instance: `app.view` follows the window in front once the other one opens.
  const { view: lab } = await app.page();
  const main = lab.testId('lab-appearance-runs');
  await lab.testId('lab-appearance-toggle').click();
  await expect(main).toHaveAttribute('data-state', /theme=light$/);

  const key = 'appearance-windows';
  t.defer(() => closeKeyedSurface(app, key));
  await openWindow(app, 'system', key);
  const { view: other } = await waitForSurfacePage(app, key, 0);
  // The run is in en-US: the row names the scheme in words.
  const word = { light: 'Light', dark: 'Dark' } as const;
  await expect(other.testId('surface-appearance')).toHaveText(word.light);

  for (const look of ['dark', 'light'] as const) {
    await app.logic.eval(({ lx }, look) => lx.control.preferences.appearance.set(look), look);
    await expect(other.testId('surface-appearance'), `the other window in ${look}`).toHaveText(word[look]);
    await expect(main, `the main window in ${look}`).toHaveAttribute('data-state', new RegExp(`theme=${look}$`));
  }
});
