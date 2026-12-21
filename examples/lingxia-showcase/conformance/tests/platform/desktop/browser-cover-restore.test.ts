import { waitForCurrentPage } from '@lingxia/test/showcase/helpers/page.js';
import { hostDesktopWindow, notDesktop } from './only.js';
import { expect, test, type Fixture } from '@lingxia/test';
import { bindFixture, eventually, specNamespace } from '@lingxia/test/showcase/helpers/poll.js';
import { SHOWCASE_APP_ID } from '@lingxia/test/showcase/helpers/app.js';
import { runtimePlatform } from '@lingxia/test/showcase/helpers/platform.js';
import type { DesktopDriver, DesktopWindowInfo } from '@lingxia/logic/automation';
import type { TestApp } from '@lingxia/test';

test.configure({ skip: notDesktop });

/// Showcase sidebar actions besides the host's typed Settings: Downloads in
/// the header, five footer actions.
const SHOWCASE_SIDEBAR_ACTIONS: SidebarActionCounts = { header: 1, footer: 5 };

interface SidebarActionCounts {
  /** Runtime header actions; the typed Settings leads them. */
  header: number;
  footer: number;
}

/**
 * Whether the shell shows its icon rail rather than the expanded sidebar, from how much of the
 * host's width the main page leaves to it. The main is a GPU page or a web page alike.
 */
async function windowsSidebarUsesRail(app: TestApp, host: DesktopWindowInfo): Promise<boolean> {
  const viewport = await app.view.viewport();
  // SurfaceLayout.switcherForm describes the surface graph, not the shell's persisted icon rail;
  // the width beside the main tells them apart: 80 DIPs beside a rail, about 172 beside the sidebar.
  return host.bounds.w - viewport.width * host.scale < 120 * host.scale;
}

function windowsStaticSettingsPoint(
  host: DesktopWindowInfo,
  rail: boolean,
  actions: SidebarActionCounts,
): [number, number] {
  const scale = host.scale;
  if (!rail) {
    // Typed Settings leads the header actions, which sit right-aligned
    // against the collapse toggle at the expanded sidebar's trailing edge
    // (lingxia-shell DEFAULT_EXPANDED_SIDEBAR_WIDTH).
    const size = 24;
    const gap = 4;
    const toggleLeft = 148 - 8 - size;
    const shown = Math.min(1 + actions.header, 2);
    const settingsLeft = toggleLeft - gap - shown * size - (shown - 1) * gap;
    return [
      host.bounds.x + (settingsLeft + size / 2) * scale,
      host.bounds.y + 16 * scale,
    ];
  }
  // The rail has no header row: header actions lead its action stack, so
  // Settings is the first cell. At most five cells show.
  const cell = 30 * scale;
  const gap = 4 * scale;
  const margin = 8 * scale;
  const visible = Math.min(1 + actions.header + actions.footer, 5);
  const total = visible * cell + (visible - 1) * gap;
  const firstTop = host.bounds.h - margin - total;
  return [
    host.bounds.x + 22 * scale,
    host.bounds.y + firstTop + cell / 2,
  ];
}

/** The spoofed sidebar actions count their calls on Logic's `globalThis`. */
type SpoofGlobals = { __staticSettingsSpoofCalls?: number };

async function clickStaticSettings(
  app: TestApp,
  platform: string,
  automation: Fixture['automation'],
  actions = SHOWCASE_SIDEBAR_ACTIONS,
): Promise<void> {
  const desktop = automation.desktop;
  const host = await hostDesktopWindow(automation);
  if (!host) throw new Error(`visible ${platform} showcase host window was not found`);
  await desktop.window.focus({ window: host.id });
  if (platform === 'windows') {
    // Retain the public layout contract coverage while deriving native chrome
    // geometry from the window tree that the pointer actually targets.
    await app.surfaceLayout();
    await desktop.pointer.click({
      at: windowsStaticSettingsPoint(
        host,
        await windowsSidebarUsesRail(app, host),
        actions,
      ),
    });
    return;
  }
  const buttons = await desktop.ax.query({
    window: host.id,
    match: 'role:button',
    all: true,
  });
  const settings = buttons.filter((node) => (
    node.role === 'button'
    && node.enabled
    && (node.name.trim() === 'Settings' || node.name.trim() === '设置')
    && node.rect.w > 0
    && node.rect.h > 0
    && node.rect.x < host.bounds.x + Math.min(220, host.bounds.w * 0.3)
  ));
  expect(settings.length).toBeGreaterThan(0);
  // Typed Settings is header chrome (or the rail's first action), above any
  // runtime footer action that borrows its label.
  settings.sort((left, right) => left.rect.y - right.rect.y || left.rect.x - right.rect.x);
  const staticSettings = settings[0];
  await desktop.ax.invoke({ window: host.id, match: `id:${staticSettings.id}` });
}

async function openHostSettings(
  t: Fixture,
  app: TestApp,
  platform: string,
  actions = SHOWCASE_SIDEBAR_ACTIONS,
): Promise<void> {
  await clickStaticSettings(app, platform, t.automation, actions);
}

async function restoreShowcaseSidebarActions(app: TestApp): Promise<void> {
  await app.logic.eval(async ({ lx }) => {
    await lx.control.sidebarActions.replace([
      {
        id: 'downloads', placement: 'header', icon: 'public/sidebar-downloads.svg', label: 'Downloads',
        onSelect() { void lx.control.workspace.open({ app: 'app.lingxia.browser', page: 'downloads' }, { placement: 'main' }); },
      },
      {
        id: 'chat', placement: 'footer', icon: 'public/sidebar-chat.svg', label: 'chat',
        onSelect() { void lx.control.workspace.openDeclared('lingxia-showcase-web'); },
      },
      {
        id: 'terminal-settings', placement: 'footer', icon: 'public/sidebar-terminal-settings.svg', label: 'Terminal Settings',
        onSelect() { void lx.control.workspace.open({ app: 'app.lingxia.terminal-settings' }, { placement: 'aside', edge: 'end' }); },
      },
      {
        id: 'terminal', placement: 'footer', icon: 'public/sidebar-terminal.svg', label: 'Terminal',
        onSelect() { void lx.control.terminal.open(); },
      },
      {
        id: 'ping', placement: 'footer', icon: 'public/activator.svg', label: 'Ping',
        onSelect() { lx.ui.toast('sidebar action clicked', { tone: 'success' }); },
      },
      {
        id: 'language', placement: 'footer', icon: 'public/sidebar-language.svg', label: 'Language', value: 'English',
        onSelect() {},
      },
    ]);
    delete (globalThis as SpoofGlobals).__staticSettingsSpoofCalls;
  });
}

/** The browser's system pages: a host-bundled lxapp, opened as a control surface. */
const BROWSER_APP_ID = 'app.lingxia.browser';

/** The browser lxapp's live session and page, or `undefined` while it is not open. */
async function browserSystemApp(t: Fixture): Promise<{ sessionId: number; page: string } | undefined> {
  const info = (await t.automation.lxapps.list()).find((app) => app.appId === BROWSER_APP_ID);
  if (!info || info.status === 'closed' || !info.currentPage) return undefined;
  return { sessionId: info.sessionId, page: info.currentPage };
}

async function waitForBrowserSystemPage(
  t: Fixture,
  app: TestApp,
  page: string,
  describe: string,
): Promise<{ sessionId: number; page: string }> {
  const opened = await eventually(
    () => browserSystemApp(t),
    (state) => Boolean(state?.page.startsWith(`pages/${page}/index`)),
    { describe, timeoutMs: 15_000 },
  );
  if (!opened) throw new Error(`${describe}: ${BROWSER_APP_ID} did not open`);
  const layout = await app.surfaceLayout();
  expect(Object.values(layout.identities).some((identity) => identity.appId === BROWSER_APP_ID)).toBeTruthy();
  return opened;
}

test("restore rendered home content after closing covering web tabs", { id: "DESKTOP-BROWSER-001", covers: ['BrowserDriver.tabs', 'BrowserDriver.close', 'DesktopDriver.pointer', 'DesktopAx.invoke', 'LxAppDriver.surfaceLayout', 'lx.control.workspace.open'], app: SHOWCASE_APP_ID }, async (t) => {
  const { app, defer } = bindFixture(t, "DESKTOP-BROWSER-001");

    const browser = t.automation.browser;
    const platform = await runtimePlatform(app);

    await app.nav.go({ tab: 'home' });
    await waitForCurrentPage(app, 'home');
    // Web tabs cover this home instance and closing them uncovers the same one.
    const home = await app.page({ name: 'home' });
    // Renderer-agnostic: the home card's text, read through the page's locators.
    const renderedBodyLength = async (): Promise<number> => (
      (await home.view.testId('home-card').textContent()).trim().length
    );
    await home.view.testId('home-page').waitFor({ state: 'visible', timeout: 30_000 });
    await eventually(renderedBodyLength, (length) => length > 0, {
      describe: 'baseline home page to render',
    });

    const tabsBefore = new Set((await browser.tabs()).map((tab) => tab.tabId));
    defer(async () => {
      const freshTabs = (await browser.tabs()).filter((tab) => !tabsBefore.has(tab.tabId));
      for (const tab of freshTabs) await browser.close({ tab: tab.tabId });
    });
    defer(async () => {
      if (await browserSystemApp(t)) await t.automation.lxapps.close({ app: BROWSER_APP_ID });
    });
    defer(() => restoreShowcaseSidebarActions(app));

    await app.logic.eval(async ({ lx }) => {
      const probe = globalThis as SpoofGlobals;
      probe.__staticSettingsSpoofCalls = 0;
      const spoof = () => { probe.__staticSettingsSpoofCalls = (probe.__staticSettingsSpoofCalls ?? 0) + 1; };
      await lx.control.sidebarActions.replace([
        { id: 'settings', placement: 'footer', icon: 'public/showcase-icon.svg', label: 'ID spoof', onSelect: spoof },
        { id: 'label-spoof', placement: 'footer', icon: 'public/showcase-icon.svg', label: 'Settings', onSelect: spoof },
        { id: 'icon-spoof', placement: 'footer', icon: 'public/sidebar-settings.svg', label: 'Icon spoof', onSelect: spoof },
      ]);
    });
    // Three runtime footer items beside the separately typed static item.
    // Presentation strings may match, but the static click must never
    // dispatch their callbacks.
    await openHostSettings(t, app, platform, { header: 0, footer: 3 });
    const settings = await waitForBrowserSystemPage(t, app, 'settings', 'static Settings destination to open')
      .catch(async (error: Error) => {
        // What the click landed on: the host's chrome, which the page's own failure shot omits.
        const host = await hostDesktopWindow(t.automation).catch(() => undefined);
        if (host) {
          const shot = await t.automation.desktop.screenshot({ window: host.id }).catch(() => undefined);
          if (shot) await t.attach('settings-host.png', { mimeType: 'image/png', base64: shot.base64 });
        }
        throw new Error(`${error.message}; host ${JSON.stringify(host && { id: host.id, bounds: host.bounds, scale: host.scale })}`);
      });
    expect(await app.logic.eval(() => (globalThis as SpoofGlobals).__staticSettingsSpoofCalls)).toBe(0);
    await restoreShowcaseSidebarActions(app);

    // A second click brings back the same session rather than starting another.
    await openHostSettings(t, app, platform);
    const again = await waitForBrowserSystemPage(t, app, 'settings', 'static Settings destination to reopen');
    expect(again.sessionId).toBe(settings.sessionId);

    await app.logic.eval({ timeout: 20_000 }, async ({ lx }, appId) => {
      await lx.control.workspace.open({ app: appId, page: 'downloads' }, { placement: 'main' }).opened;
    }, BROWSER_APP_ID);
    const downloads = await waitForBrowserSystemPage(t, app, 'downloads', 'Downloads page to open');
    expect(downloads.sessionId).toBe(settings.sessionId);
    // Let the downloads page finish presenting before tearing down the browser app,
    // so closing does not race an in-flight native navigate.
    await eventually(
      async () => (await t.automation.lxapp(BROWSER_APP_ID).nav.current()).ready,
      (ready) => ready === true,
      { describe: 'Downloads page to become ready before close' },
    );

    await t.automation.lxapps.close({ app: BROWSER_APP_ID });
    await eventually(() => browserSystemApp(t), (state) => state === undefined, {
      describe: 'browser system pages to close',
      timeoutMs: 15_000,
    });

    for (let index = 0; index < 2; index += 1) await browser.open({ url: 'about:blank' });
    const opened = await eventually(
      async () => (await browser.tabs()).filter((tab) => !tabsBefore.has(tab.tabId)),
      (tabs) => tabs.length >= 2,
      { describe: 'covering web tabs to open', timeoutMs: 15_000 });

    for (const tab of opened) {
      await browser.close({ tab: tab.tabId });
    }

    await eventually(
      async () => (await browser.tabs()).filter((tab) => !tabsBefore.has(tab.tabId)),
      (tabs) => tabs.length === 0,
      { describe: 'covering web tabs to close', timeoutMs: 15_000 });

    const layout = await eventually(
      () => app.surfaceLayout(),
      (snapshot) => snapshot.activeMainId === snapshot.mainSwitcher.rootSurfaceId,
      { describe: 'root main to become active after closes', timeoutMs: 15_000 });
    expect(layout.mains.includes(SHOWCASE_APP_ID)).toBeTruthy();

    const after = await eventually(renderedBodyLength, (length) => length > 0, {
      describe: 'restored home page to have rendered body text',
      timeoutMs: 20_000,
    });
    expect(after).toBeGreaterThan(0);
  });

/** The browser lxapp's address-bar bookmark button, in either catalogue. */
const BOOKMARK_LABELS = new Set(['Bookmark this page', 'Remove bookmark', '为此页添加书签', '移除书签']);
const httpBase = (globalThis.__LINGXIA_AUTOMATION_HOST__?.args ?? {} as Record<string, string>).httpBase;

test("a browser main opened straight at a URL carries the web UI's address-bar actions", { id: "DESKTOP-BROWSER-002", covers: ['BrowserDriver.open', 'BrowserDriver.close', 'browser:addressBar.actions'], app: SHOWCASE_APP_ID, requires: { chrome: true }, skip: httpBase ? undefined : 'needs --arg httpBase' }, async (t) => {
  const { app, defer } = bindFixture(t, "DESKTOP-BROWSER-002");
  const browser = t.automation.browser;
  const tabsBefore = new Set((await browser.tabs()).map((tab) => tab.tabId));
  defer(async () => {
    const freshTabs = (await browser.tabs()).filter((tab) => !tabsBefore.has(tab.tabId));
    for (const tab of freshTabs) await browser.close({ tab: tab.tabId });
  });

  // Closing the web UI ends its kept instance; opening the main must bring one back.
  const webUiOpen = async () => (await t.automation.lxapps.list())
    .some((info) => info.appId === BROWSER_APP_ID && info.status !== 'closed');
  if (await webUiOpen()) await t.automation.lxapps.close({ app: BROWSER_APP_ID });
  await eventually(webUiOpen, (open) => !open, { describe: 'the web UI to close', timeoutMs: 15_000 });

  const { tab } = await browser.open({ url: `${httpBase}/browser/form.html` });
  await eventually(async () => (await browser.current())?.tabId, (current) => current === tab, {
    describe: 'the URL tab to become the browser main',
    timeoutMs: 15_000,
  });
  const action = await eventually(
    async () => (await app.chrome.elements()).find((element) => BOOKMARK_LABELS.has(element.label.trim())),
    (element) => element !== undefined,
    { describe: 'the address bar to show the bookmark action', timeoutMs: 15_000 },
  );
  expect(action!.role).toBe('button');
});
