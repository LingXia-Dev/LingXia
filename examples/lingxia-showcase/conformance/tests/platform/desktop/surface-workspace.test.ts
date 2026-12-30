import type { TestApp, TestView } from '@lingxia/test';
import { closeKeyedTerminals, hostDesktopWindow, notDesktop } from './only.js';
import { expect, test, type Fixture } from '@lingxia/test';
import { rawAutomation } from '@lingxia/test/runner';
import type {
  AutomationShellPin,
  BrowserDriver,
  DesktopAxNode,
  DesktopDriver,
  DesktopPixel,
  DesktopWindowInfo,
  SurfaceLayoutAsideSlot,
  SurfaceLayoutSnapshot,
} from '@lingxia/logic/automation';
import { SHOWCASE_APP_ID } from '@lingxia/test/showcase/helpers/app.js';
import { runtimePlatform } from '@lingxia/test/showcase/helpers/platform.js';
import { attachShot } from '@lingxia/test/showcase/helpers/poll.js';
import type { ProbeDocument, ProbeElement } from '@lingxia/test/showcase/helpers/view.js';
import type { AppSurface } from '@lingxia/logic';

test.configure({ skip: notDesktop });
test.afterEach((t) => closeKeyedTerminals(t.automation.lxapp(SHOWCASE_APP_ID)));

function isLocalizedExpandSidebarLabel(name: string): boolean {
  const trimmed = name.trim();
  return trimmed === 'Expand sidebar' || trimmed === '展开侧栏';
}

/** One change of a handle's `visible`. */
type VisibilityEvent = Record<string, never>;

interface CloseEvent {
  reason: string;
}

interface RetainedAppSurfaceState {
  realized: string;
  visible: boolean;
  alive: boolean;
  events: Array<{
    type: 'show' | 'hide' | 'close';
    reason?: string;
  }>;
}

/** What the dynamic-main probes keep on Logic's `globalThis` between evals. */
interface DynamicHandleGlobals {
  __surfaceSwitcherDynamicHandleGate?: {
    handle: AppSurface;
    events: RetainedAppSurfaceState['events'];
    unsubscribe: Array<() => void>;
  };
}

const testArgs = globalThis.__LINGXIA_AUTOMATION_HOST__?.args ?? {} as Record<string, string>;
const targetPlatform = globalThis.__LINGXIA_AUTOMATION_HOST__?.control?.platform?.toLocaleLowerCase();
const selectedGate = testArgs.gate?.toLocaleLowerCase();
const desktopCapableSkip = targetPlatform && !['macos', 'windows'].includes(targetPlatform)
  ? 'macOS and Windows only'
  : undefined;
const desktopSkip = selectedGate ? 'a --arg gate run selects only its gate' : desktopCapableSkip;
const adaptiveDesktopSkip = !selectedGate || selectedGate === 'adaptive-compact'
  ? desktopCapableSkip
  : 'a --arg gate run selects only its gate';
const dynamicMainDesktopSkip = !selectedGate || selectedGate === 'dynamic-main'
  ? desktopCapableSkip
  : 'a --arg gate run selects only its gate';
const windowsHostSkip = targetPlatform === 'windows' && !selectedGate ? undefined : 'Windows only; not in a gate run';
const pinnedWindowsHostSkip = targetPlatform === 'windows'
  && (!selectedGate || selectedGate === 'pinned-main')
  ? undefined
  : 'Windows only; not in another gate run';
const DESKTOP_CASE_MS = 180_000;
// Windows @ 1.5 scale paints an ~37 DIP icon rail; 40 DIP is just above it.
const WINDOWS_RAIL_MIN_DIP = 32;
/** The Windows expanded sidebar's default width (lingxia-shell DEFAULT_EXPANDED_SIDEBAR_WIDTH). */
const WINDOWS_SIDEBAR_DIP = 148;
/** Pins per row in that sidebar: as many 36 + 5 tiles as fit from the icon axis. */
const WINDOWS_PIN_COLUMNS = Math.min(4, Math.max(1, Math.floor((WINDOWS_SIDEBAR_DIP - (24 - 18) - 8 + 5) / 41)));

// The running case's automation and platform, for helpers that read the Chat page.
let current: { automation: Fixture['automation']; platform: string; hostPid?: number } | undefined;

async function desktopApp(t: Fixture): Promise<TestApp> {
  const app = t.automation.lxapp(SHOWCASE_APP_ID);
  const actual = await runtimePlatform(app);
  current = { automation: t.automation, platform: actual, hostPid: (await hostDesktopWindow(t.automation))?.pid };
  if (!['macos', 'windows'].includes(actual)) {
    throw new Error(
      `surface-switcher tests require macOS or Windows; got ${actual || 'unknown'}. `
      + 'Pass --arg platform=<target> so non-desktop matrix jobs skip explicitly.',
    );
  }
  if (targetPlatform && targetPlatform !== actual) {
    throw new Error(`requested ${targetPlatform}, but the running showcase reports ${actual}`);
  }
  // Specs without their own start inherit the last spec's page; start from the shared home root.
  if ((await app.nav.current()).name !== 'home') await app.nav.go({ tab: 'home' });
  return app;
}

function switcherIds(layout: SurfaceLayoutSnapshot): string[] {
  return layout.mainSwitcher.items.map((item) => item.surfaceId);
}

function nativeSlot(layout: SurfaceLayoutSnapshot): SurfaceLayoutAsideSlot | undefined {
  return layout.asideSlots.find((slot) => slot.kind === 'native');
}

function containsSurface(layout: SurfaceLayoutSnapshot, id: string): boolean {
  return layout.mains.includes(id)
    || layout.asideSlots.some((slot) => slot.children.includes(id))
    || layout.floats.some((surface) => surface.id === id);
}

function topology(layout: SurfaceLayoutSnapshot): unknown {
  return {
    sizeClass: layout.sizeClass,
    switcherForm: layout.switcherForm,
    splitForm: layout.splitForm,
    mains: layout.mains,
    activeMainId: layout.activeMainId,
    rootSurfaceId: layout.mainSwitcher.rootSurfaceId,
    activeSurfaceId: layout.mainSwitcher.activeSurfaceId,
    switcher: layout.mainSwitcher.items.map((item) => ({
      surfaceId: item.surfaceId,
      active: item.active,
      root: item.root,
      closable: item.closable,
    })),
    asides: layout.asides,
    asideSlots: layout.asideSlots,
    floats: layout.floats,
    tree: layout.tree,
  };
}

function windowContains(outer: DesktopWindowInfo, inner: DesktopWindowInfo): boolean {
  const tolerance = 8;
  return inner.bounds.x >= outer.bounds.x - tolerance
    && inner.bounds.y >= outer.bounds.y - tolerance
    && inner.bounds.x + inner.bounds.w <= outer.bounds.x + outer.bounds.w + tolerance
    && inner.bounds.y + inner.bounds.h <= outer.bounds.y + outer.bounds.h + tolerance;
}

function windowsHost(windows: readonly DesktopWindowInfo[]): DesktopWindowInfo | undefined {
  return windows
    .filter((window) => (
      window.visible
      && window.process.toLocaleLowerCase().includes('lingxiademo')
      && window.title !== 'LingXia Dev'
      && window.bounds.w >= 320
      && window.bounds.h >= 320
    ))
    .sort((left, right) => (
      Number(right.focused) - Number(left.focused)
      || right.bounds.w * right.bounds.h - left.bounds.w * left.bounds.h
    ))[0];
}

function desktopShowcaseHost(
  platform: string,
  windows: readonly DesktopWindowInfo[],
): DesktopWindowInfo | undefined {
  if (platform === 'windows') return windowsHost(windows);
  if (current?.hostPid === undefined) throw new Error('the host process is not known; call desktopApp first');
  return windows
    .filter((window) => (
      window.visible
      && window.pid === current!.hostPid
      && window.bounds.w >= 320
      && window.bounds.h >= 320
    ))
    .sort((left, right) => (
      right.bounds.w * right.bounds.h - left.bounds.w * left.bounds.h
    ))[0];
}

/** The showcase workspace window: Windows has parked page parents beside it. */
async function showcaseHost(
  desktop: DesktopDriver,
  platform: string,
  windows?: readonly DesktopWindowInfo[],
): Promise<DesktopWindowInfo | undefined> {
  const live = windows ?? await desktop.windows();
  if (platform === 'windows' && current?.automation) {
    const own = await current.automation.lxapps.windows().catch(() => []);
    const main = own.find((window) => window.main)
      ?? own.find((window) => window.visible && (window.width ?? 0) > 0 && (window.height ?? 0) > 0);
    if (main) {
      const match = live.find((window) => window.id === main.id);
      if (match) return match;
    }
  }
  return desktopShowcaseHost(platform, live);
}

function nativeWindowExtent(
  platform: string,
  host: DesktopWindowInfo,
  logicalPoints: number,
): number {
  // Windows desktop bounds are physical pixels while the surface controller
  // consumes DIPs. macOS desktop bounds and surface widths are both points.
  return platform === 'windows'
    ? Math.round(logicalPoints * host.scale)
    : logicalPoints;
}

// The API page's first section, found by the label the page gives it. A theme sets the
// chrome colours, so a landmark the page names holds in any palette, language and renderer;
// its left edge sits a fixed padding inside the main content edge.
async function apiLandmarkLabel(app: TestApp): Promise<string> {
  const api = await app.page({ name: 'api' }, { timeout: 30_000 });
  const label = await api.view.testId('api-bridge-section').getAttribute('aria-label');
  if (!label) throw new Error('the API page bridge section has no accessible label');
  return label;
}

async function visibleApiLandmark(
  desktop: DesktopDriver,
  host: DesktopWindowInfo,
  label: string,
): Promise<DesktopAxNode | undefined> {
  const nodes = await desktop.ax.query({ window: host.id, match: label, all: true });
  return nodes.find((node) => (
    node.name === label
    && node.enabled
    && node.rect.w > 0
    && node.rect.h > 0
    && node.rect.x >= host.bounds.x
    && node.rect.y >= host.bounds.y
    && node.rect.x + node.rect.w <= host.bounds.x + host.bounds.w
    && node.rect.y + node.rect.h <= host.bounds.y + host.bounds.h
  ));
}

// On screen means on top: what the pointer would reach at its centre is the landmark itself.
async function apiLandmarkOnTop(
  desktop: DesktopDriver,
  host: DesktopWindowInfo,
  label: string,
): Promise<DesktopAxNode | undefined> {
  const node = await visibleApiLandmark(desktop, host, label);
  if (!node) return undefined;
  const probes: [number, number][] = [
    regionCenter([node.rect.x, node.rect.y, node.rect.w, node.rect.h]),
    [
      node.rect.x + Math.min(8, Math.max(1, Math.floor(node.rect.w / 4))),
      node.rect.y + Math.min(8, Math.max(1, Math.floor(node.rect.h / 4))),
    ],
  ];
  for (const at of probes) {
    const hit = await desktop.ax.hitTest({ at }).catch(() => undefined);
    if (hit?.name === label) return node;
  }
  return undefined;
}

// macOS AX reports the Chat placeholder a couple of pixels past the
// device-frame host. Capture already allows 2px; AX rounding is noisier.
const CHAT_INPUT_AX_SLOP_PX = 8;

interface ChatPageInput {
  visible: boolean;
  viewport: { width: number; height: number };
  input: { x: number; y: number; width: number; height: number; disabled: boolean; focused: boolean } | null;
}

// On macOS a web view's content is served by WebKit's own process, which native
// accessibility reaches only with the Accessibility grant. The page reports its
// input and whether WebKit shows it; the web view's own frame, which this app
// serves, places it on screen.
async function chatInputNode(
  desktop: DesktopDriver,
  host: DesktopWindowInfo,
  automation: Fixture['automation'],
): Promise<DesktopAxNode | undefined> {
  const chat = await automation.lxapp('lingxia-showcase-web').page({ name: 'chat' }, { timeout: 1_000 })
    .catch(() => undefined);
  if (!chat) return undefined;
  const page = JSON.parse(await chat.view.eval(({ document, window }) => {
    const doc = document as unknown as ProbeDocument & {
      visibilityState: string;
      hasFocus(): boolean;
      activeElement: unknown;
    };
    const input = document.querySelector('textarea[placeholder="Message..."]');
    const rect = input?.getBoundingClientRect();
    return JSON.stringify({
      visible: doc.visibilityState === 'visible',
      viewport: { width: window.innerWidth, height: window.innerHeight },
      input: input && rect ? {
        x: rect.left, y: rect.top, width: rect.width, height: rect.height,
        disabled: input.disabled,
        focused: doc.hasFocus() && doc.activeElement === input,
      } : null,
    });
  })) as ChatPageInput;
  if (!page.visible || !page.input) return undefined;
  const origin = await webViewOrigin(desktop, host, page.viewport);
  if (!origin) return undefined;
  const scale = current?.platform === 'windows' ? host.scale : 1;
  return {
    id: origin.id,
    role: 'textarea',
    name: 'Message',
    enabled: !page.input.disabled,
    focused: page.input.focused,
    rect: {
      x: origin.x + Math.round(page.input.x * scale),
      y: origin.y + Math.round(page.input.y * scale),
      w: Math.round(page.input.width * scale),
      h: Math.round(page.input.height * scale),
    },
  };
}

// The native frame of the web view showing a page with this viewport: the web view is
// this app's own element, so it is in the tree without the grant, sized to its page.
async function webViewOrigin(
  desktop: DesktopDriver,
  host: DesktopWindowInfo,
  viewport: { width: number; height: number },
): Promise<{ id: string; x: number; y: number } | undefined> {
  // WebView2 can drop its UIA subtree on focus changes. Only project DOM
  // coordinates when a single visible child matches the physical viewport.
  if (current?.platform === 'windows') {
    const views = visibleHostWebViews(host, await desktop.windows()).filter(({ bounds }) =>
      Math.abs(bounds.w - viewport.width * host.scale) <= host.scale &&
      Math.abs(bounds.h - viewport.height * host.scale) <= host.scale);
    if (views.length === 1) {
      const [view] = views;
      return { id: view.id, x: view.bounds.x, y: view.bounds.y };
    }
    if (views.length > 0) return undefined;
    // Composition-hosted WebViews are child surfaces of the workspace host and
    // do not always appear as top-level windows. Their pane sits at the
    // bottom-right of the host content card, inset from the frame.
    const inset = nativeWindowExtent('windows', host, SHELL_CONTENT_INSET_DIP);
    return {
      id: host.id,
      x: host.bounds.x + host.bounds.w - inset - Math.round(viewport.width * host.scale),
      y: host.bounds.y + host.bounds.h - inset - Math.round(viewport.height * host.scale),
    };
  }
  const views: DesktopAxNode[] = [];
  const walk = (node: DesktopAxNode) => {
    // On first attachment WebKit can report a same-size nested group
    // outside the host even while its parent and scroll area agree.
    if (node.role === 'group'
      && windowContainsRect(host, node.rect)
      && Math.abs(node.rect.w - viewport.width) <= 1
      && Math.abs(node.rect.h - viewport.height) <= 1) views.push(node);
    node.children?.forEach(walk);
  };
  walk(await desktop.ax.tree({ window: host.id }));
  if (views.length === 0) return undefined;
  // AppKit nests the web view in a container of its size: one origin, one view.
  const [view] = views;
  if (views.some((other) => Math.abs(other.rect.x - view.rect.x) > 1 || Math.abs(other.rect.y - view.rect.y) > 1)) {
    throw new Error(`more than one web view the page's size: ${JSON.stringify(views.map((v) => v.rect))}`);
  }
  return { id: view.id, x: view.rect.x, y: view.rect.y };
}

// macOS: a showcase-web page's innermost element with this text, placed on screen
// through its web view, while WebKit shows the page.
async function webPageText(
  desktop: DesktopDriver,
  host: DesktopWindowInfo,
  automation: Fixture['automation'],
  pageName: 'chat' | 'feedback',
  text: string,
): Promise<{ node: DesktopAxNode; origin: { x: number; y: number } } | undefined> {
  const page = await automation.lxapp('lingxia-showcase-web').page({ name: pageName }, { timeout: 1_000 })
    .catch(() => undefined);
  if (!page) return undefined;
  const probe = JSON.parse(await page.view.eval(({ document, window }, text) => {
    const doc = document as unknown as ProbeDocument & { visibilityState: string };
    const match = Array.from(document.querySelectorAll('body *'))
      .filter((element) => (element.textContent?.trim() ?? '') === text)
      .pop();
    const rect = match?.getBoundingClientRect();
    return JSON.stringify({
      visible: doc.visibilityState === 'visible',
      viewport: { width: window.innerWidth, height: window.innerHeight },
      rect: rect ? { x: rect.left, y: rect.top, width: rect.width, height: rect.height } : null,
    });
  }, text)) as {
    visible: boolean;
    viewport: { width: number; height: number };
    rect: { x: number; y: number; width: number; height: number } | null;
  };
  if (!probe.visible || !probe.rect || probe.rect.width <= 0 || probe.rect.height <= 0) return undefined;
  const origin = await webViewOrigin(desktop, host, probe.viewport);
  if (!origin) return undefined;
  const scale = current?.platform === 'windows' ? host.scale : 1;
  return {
    origin,
    node: {
      id: origin.id,
      role: 'statictext',
      name: text,
      enabled: true,
      focused: false,
      rect: {
        x: origin.x + Math.round(probe.rect.x * scale),
        y: origin.y + Math.round(probe.rect.y * scale),
        w: Math.round(probe.rect.width * scale),
        h: Math.round(probe.rect.height * scale),
      },
    },
  };
}

// WebView2 can expose its document under a separate UI Automation root.
async function windowsWebNodes(desktop: DesktopDriver, host: DesktopWindowInfo, match: string) {
  const nodes = await desktop.ax.query({ window: host.id, match, all: true });
  if (nodes.some(node => node.rect.w > 0 && node.rect.h > 0)) return nodes;
  const views = visibleHostWebViews(host, await desktop.windows());
  const results = await Promise.all(views.map(view =>
    desktop.ax.query({ window: view.id, match, all: true }).catch(() => [] as DesktopAxNode[]),
  ));
  return results.flat();
}

async function visibleChatInputAxNode(
  desktop: DesktopDriver,
  host: DesktopWindowInfo,
): Promise<DesktopAxNode | undefined> {
  let target = host;
  if (current?.platform !== 'macos') {
    const windows = await desktop.windows().catch(() => []);
    target = windows.find((window) => window.id === host.id)
      ?? windowsHost(windows)
      ?? host;
  }
  const nodes = current?.platform === 'macos'
    ? [await chatInputNode(desktop, target, current.automation)].filter((node) => node !== undefined)
    : await windowsWebNodes(desktop, target, 'Message');
  if (current?.platform === 'windows' && !nodes.some(node => node.enabled && node.rect.w && node.rect.h)) {
    return chatInputNode(desktop, target, current.automation);
  }
  const minX = target.bounds.x - CHAT_INPUT_AX_SLOP_PX;
  const minY = target.bounds.y - CHAT_INPUT_AX_SLOP_PX;
  const maxX = target.bounds.x + target.bounds.w + CHAT_INPUT_AX_SLOP_PX;
  const maxY = target.bounds.y + target.bounds.h + CHAT_INPUT_AX_SLOP_PX;
  return nodes
    .filter((node) => (
      node.enabled
      && node.rect.w > 0
      && node.rect.h > 0
      && node.rect.x >= minX
      && node.rect.y >= minY
      && node.rect.x + node.rect.w <= maxX
      && node.rect.y + node.rect.h <= maxY
    ))
    .sort((a, b) => b.rect.w * b.rect.h - a.rect.w * a.rect.h)[0];
}

// Cold-opened Chat surfaces render their input asynchronously, and the shared
// CI runner can stall a fresh WebView render for tens of seconds (runs
// 30946930173, 30959379536, 30960425260). Keep the budget at 60s — a render
// that never lands still fails — and carry the last AX observation into the
// failure so a missing node can be told apart from a query error.
async function waitForChatInput(
  desktop: DesktopDriver,
  host: DesktopWindowInfo,
  label: string,
): Promise<DesktopAxNode> {
  let observation = 'no completed observation';
  return waitForValue(async () => {
    const node = await visibleChatInputAxNode(desktop, host).catch((error: unknown) => {
      observation = `AX query failed: ${String(error)}`;
      return undefined;
    });
    observation = node
      ? `input at ${JSON.stringify(node.rect)}`
      : 'no enabled in-bounds Message node';
    return node;
  }, label, 60_000).catch((error) => {
    throw new Error(`${String(error)}; last AX observation: ${observation}`);
  });
}

async function visibleCompactApiTabAxNode(
  desktop: DesktopDriver,
  host: DesktopWindowInfo,
): Promise<DesktopAxNode | undefined> {
  const buttons = await desktop.ax.query({
    window: host.id,
    match: 'role:button',
    all: true,
  });
  const bottomBand = host.bounds.y + Math.round(host.bounds.h * 0.72);
  return buttons.find((node) => (
    node.name.trim() === 'API'
    && node.enabled
    && node.rect.w > 0
    && node.rect.h > 0
    && node.rect.y >= bottomBand
    && node.rect.x >= host.bounds.x
    && node.rect.x + node.rect.w <= host.bounds.x + host.bounds.w
    && node.rect.y + node.rect.h <= host.bounds.y + host.bounds.h
  ));
}

// A blank tab shows the start page over its WebView. A page that fails at once (nothing
// listens on the discard port) keeps the tab off its start with its own WebView in front.
const OFF_START_URL = 'http://127.0.0.1:9/';

async function visibleBrowserViewportWidth(
  browser: BrowserDriver,
): Promise<number | undefined> {
  try {
    // An error document's body may not fill the window, so read the window, not an element.
    const width = await browser.eval<number>({
      js: `document.visibilityState === 'visible' ? window.innerWidth : 0`,
    });
    return width > 0 ? width : undefined;
  } catch (error) {
    // WebView2 refuses an evaluate while the tab swaps in its error document.
    if (/browser tab is not ready|Runtime\.evaluate failed/.test(String(error))) return undefined;
    throw error;
  }
}

// A pointer resting on the rail or header opens the sidebar peek or a control
// tooltip, both separate windows that cover screen-pixel probes. Park it over
// the workspace content instead.
async function parkPointerOverContent(
  desktop: DesktopDriver,
  host: DesktopWindowInfo,
): Promise<void> {
  await desktop.pointer.move({ at: [
    host.bounds.x + Math.round(host.bounds.w * 0.7),
    host.bounds.y + Math.round(host.bounds.h * 0.6),
  ] });
}

async function revealRailSidebar<T>(
  desktop: DesktopDriver,
  platform: string,
  host: DesktopWindowInfo,
  readExpanded: () => Promise<T | undefined>,
): Promise<T> {
  let lastError: unknown;
  for (let attempt = 1; attempt <= 3; attempt += 1) {
    const alreadyExpanded = await readExpanded();
    if (alreadyExpanded !== undefined) return alreadyExpanded;

    const current = (await desktop.windows()).find((window) => window.id === host.id) ?? host;
    const foreground = await ensureHostForeground(desktop, current);
    try {
      if (platform === 'macos') {
        const button = await waitForValue(async () => {
          const nodes = await desktop.ax.query({
            window: foreground.id,
            match: 'role:button',
            all: true,
          });
          return nodes.find((node) => (
            node.enabled
            && isLocalizedExpandSidebarLabel(node.name)
            && node.rect.w > 0
            && node.rect.h > 0
          ));
        }, 'macOS rail sidebar expand control', 3_000);
        await desktop.pointer.click({ at: regionCenter([
          button.rect.x,
          button.rect.y,
          button.rect.w,
          button.rect.h,
        ]) });
      } else {
        // The Windows control is custom-drawn and absent from UI Automation.
        // Center the top caption target in the rail, converting DIP to
        // physical desktop coordinates for the current display.
        const point: [number, number] = [
          foreground.bounds.x + nativeWindowExtent(platform, foreground, 22),
          foreground.bounds.y + nativeWindowExtent(platform, foreground, 16),
        ];
        // A separate move would let the control's tooltip open under the
        // pointer before the click lands; click moves and presses in one gesture.
        await desktop.pointer.click({ at: point });
      }
      await parkPointerOverContent(desktop, foreground);

      return await waitForValue(
        readExpanded,
        `${platform} rail sidebar reveal attempt ${attempt}`,
        8_000,
      );
    } catch (error) {
      lastError = error;
    }
  }
  throw lastError ?? new Error(`${platform} rail sidebar reveal failed`);
}

async function ensureFullSidebar(
  desktop: DesktopDriver,
  host: DesktopWindowInfo,
  gpuMain: (host: DesktopWindowInfo) => Promise<DesktopWindowInfo | undefined>,
): Promise<DesktopWindowInfo> {
  // A wide regular window is not the same as an expanded sidebar. Windows
  // persists icon-rail; a 1200 DIP window can still paint the 44px rail.
  // Workspace-row geometry (ellipsis / close) only exists on the expanded
  // sidebar, not the icon rail.
  const current = await ensureHostForeground(desktop, host);
  await revealRailSidebar(desktop, 'windows', current, async () => {
    const latest = (await desktop.windows()).find((window) => window.id === current.id) ?? current;
    const main = visibleHostWebViews(latest, await desktop.windows())[0] ?? await gpuMain(latest);
    if (!main) return undefined;
    const inset = main.bounds.x - latest.bounds.x;
    return inset >= nativeWindowExtent('windows', latest, 80) ? inset : undefined;
  });
  await parkPointerOverContent(desktop, current);
  return (await desktop.windows()).find((window) => window.id === current.id) ?? current;
}

function resolveWindowsHostIn(
  host: DesktopWindowInfo,
  windows: readonly DesktopWindowInfo[],
): DesktopWindowInfo {
  return windows.find((window) => window.id === host.id)
    ?? (current?.platform === 'windows' ? windowsHost(windows) : undefined)
    ?? host;
}

function visibleHostWebViews(
  host: DesktopWindowInfo,
  windows: readonly DesktopWindowInfo[],
): readonly DesktopWindowInfo[] {
  const liveHost = resolveWindowsHostIn(host, windows);
  return windows.filter((window) => (
    window.visible
    && window.process.toLocaleLowerCase() === 'msedgewebview2'
    && windowContains(liveHost, window)
    && window.bounds.w > 0
    && window.bounds.h > 0
  ));
}

/** The pane id given to a GPU main, which has no desktop window of its own. */
const GPU_MAIN_PANE = 'gpu-main';
const SHELL_CONTENT_INSET_DIP = 12;

/**
 * Windows: the showcase main's pane when a GPU page shows it. A GPU page draws into a child
 * window the desktop does not list, so its pane is the page's viewport placed at the
 * bottom-right of the host's client area: the client sits between the frame's equal side
 * edges and on its bottom edge. `undefined` when the main is a web page (its WebView window is
 * the pane) or the page cannot be read.
 */
async function windowsGpuMainPane(
  app: TestApp,
  automation: Fixture['automation'],
  host: DesktopWindowInfo,
): Promise<DesktopWindowInfo | undefined> {
  const gpu = await rawAutomation().lxapp(SHOWCASE_APP_ID).page.uiFrame().then(() => true, () => false);
  if (!gpu) return undefined;
  const own = (await automation.lxapps.windows()).find((window) => window.id === host.id);
  if (!own?.width || !own.height) return undefined;
  const viewport = await app.view.viewport();
  const edge = Math.max(0, Math.round((host.bounds.w - own.width) / 2));
  // With no WebView pane beside it the main fills the content card, inset 12 DIPs from the client.
  const inset = Math.round(SHELL_CONTENT_INSET_DIP * host.scale);
  const w = Math.round(viewport.width * host.scale);
  const h = Math.round(viewport.height * host.scale);
  return {
    ...host,
    id: GPU_MAIN_PANE,
    process: 'gpu',
    bounds: {
      x: host.bounds.x + host.bounds.w - edge - inset - w,
      y: host.bounds.y + host.bounds.h - edge - inset - h,
      w,
      h,
    },
  };
}

type Rect = { x: number; y: number; w: number; h: number };

function rectsOverlap(a: Rect, b: Rect): boolean {
  return a.x < b.x + b.w && b.x < a.x + a.w && a.y < b.y + b.h && b.y < a.y + a.h;
}

/** `outer` covers `inner` side to side and to its bottom, its top within one chrome band. */
function rectCovers(outer: Rect, inner: Rect, scale: number): boolean {
  return outer.x <= inner.x + 2 && outer.y <= inner.y + 64 * scale
    && outer.x + outer.w >= inner.x + inner.w - 2 && outer.y + outer.h >= inner.y + inner.h - 2;
}

/** Physical rects match exactly, or within the rounding of a derived GPU pane. */
function sameEdge(a: number, b: number, derived: boolean): boolean {
  return derived ? Math.abs(a - b) <= 2 : a === b;
}

function visibleWorkspaceHosts(
  host: DesktopWindowInfo,
  windows: readonly DesktopWindowInfo[],
): readonly DesktopWindowInfo[] {
  return windows.filter((window) => (
    window.visible
    && window.pid === host.pid
    && window.title === 'LingXia'
    && window.process.toLocaleLowerCase() !== 'msedgewebview2'
  ));
}

function expectSingleWorkspaceHost(
  host: DesktopWindowInfo,
  windows: readonly DesktopWindowInfo[],
): void {
  expect(visibleWorkspaceHosts(host, windows).map((window) => window.id)).toEqual([host.id]);
}

async function expectExactMainPresentation(
  host: DesktopWindowInfo,
  baseline: DesktopWindowInfo,
  active: DesktopWindowInfo,
  readWindows: () => Promise<readonly DesktopWindowInfo[]>,
): Promise<void> {
  // Page navigation and browser address chrome may move the inner WebView's
  // top in either direction. It still has to share the root's left, right, and
  // bottom edges, stay within one chrome band, and leave no outgoing WebView
  // or duplicate workspace visible.
  // WebView2 commits controller visibility asynchronously even though the
  // host call is synchronous. Require physical convergence instead of
  // sampling that commit boundary once; a controller that remains exposed
  // still fails this production gate at the deadline. The budget is generous
  // because the shared CI runner can stall the WebView2 commit well past the
  // default 10s — run 30950279331 stalled ~31s on an otherwise idle app, on
  // both frameworks across attempts; a controller that never hides still
  // fails. The failure carries the last physical observation so a lingering
  // outgoing window can be told apart from a recreated incoming one (or
  // from polls that never returned).
  let lastObserved = 'no completed observation';
  const windows = await waitForValue(async () => {
    const candidate = await readWindows();
    const visible = visibleHostWebViews(host, candidate);
    lastObserved = JSON.stringify(visible.map((window) => ({
      id: window.id,
      bounds: window.bounds,
      z: window.z,
    })));
    // A GPU main is no window: back on it, no WebView is left in the workspace.
    if (active.id === GPU_MAIN_PANE) return visible.length === 0 ? candidate : undefined;
    const current = visible.find((window) => window.id === active.id);
    const derived = baseline.id === GPU_MAIN_PANE;
    return visible.length === 1
      && current
      && sameEdge(current.bounds.x, baseline.bounds.x, derived)
      && sameEdge(current.bounds.w, baseline.bounds.w, derived)
      && current.bounds.y >= host.bounds.y
      && Math.abs(current.bounds.y - baseline.bounds.y) <= 64 * host.scale
      && sameEdge(current.bounds.y + current.bounds.h, baseline.bounds.y + baseline.bounds.h, derived)
      ? candidate
      : undefined;
  }, 'main WebView restored to its exact presentation', 60_000).catch((error) => {
    throw new Error(`${String(error)}; baseline ${JSON.stringify(baseline.bounds)}, active ${active.id}, scale ${host.scale}, last observed host WebViews: ${lastObserved}`);
  });
  expectSingleWorkspaceHost(host, windows);
}

function expectOverlayCoversMain(
  host: DesktopWindowInfo,
  baseline: DesktopWindowInfo,
  overlay: DesktopWindowInfo,
  windows: readonly DesktopWindowInfo[],
): void {
  const hostWebViews = visibleHostWebViews(host, windows);
  const visibleOverlay = hostWebViews.find((window) => window.id === overlay.id);
  expect(Boolean(visibleOverlay)).toBeTruthy();
  const derived = baseline.id === GPU_MAIN_PANE;
  const edges = (bounds: { x: number; y: number; w: number; h: number }) => ({
    x: bounds.x, w: bounds.w, bottom: bounds.y + bounds.h,
  });
  const seen = edges(visibleOverlay!.bounds);
  const want = edges(baseline.bounds);
  const same = sameEdge(seen.x, want.x, derived)
    && sameEdge(seen.w, want.w, derived) && sameEdge(seen.bottom, want.bottom, derived);
  expect(same, `overlay ${JSON.stringify(seen)} covers main ${JSON.stringify(want)}`).toBe(true);
  expect(visibleOverlay!.bounds.y).toBeGreaterThanOrEqual(baseline.bounds.y - (derived ? 2 : 0));
  const visibleMain = hostWebViews.find((window) => (
    window.id === baseline.id
  ));
  // A maximized adaptive overlay owns the complete workspace card. The
  // outgoing main must be physically hidden so a windowed WebView2 fallback
  // cannot intercept input below the visually frontmost overlay.
  expect(Boolean(visibleMain)).toBeFalsy();
  expect(hostWebViews.map((window) => window.id)).toEqual([overlay.id]);
  expectSingleWorkspaceHost(host, windows);
}

const ROOT_EDGE_MARKER_ID = 'surface-switcher-root-edge-marker';

async function setRootEdgeMarker(todo: TestView, visible: boolean): Promise<void> {
  await todo.eval(({ document }, id, visible) => {
    (document.getElementById(id) as ProbeElement | null)?.remove();
    if (!visible) return;
    const marker = (document as unknown as ProbeDocument).createElement('div');
    marker.setAttribute('id', id);
    Object.assign(marker.style, {
      position: 'fixed',
      inset: '0',
      border: '8px solid rgb(255, 0, 255)',
      boxSizing: 'border-box',
      pointerEvents: 'none',
      zIndex: '2147483647',
    });
    (document.documentElement as ProbeElement).appendChild(marker);
  }, ROOT_EDGE_MARKER_ID, visible);
}

function rootEdgeProbePoints(webview: DesktopWindowInfo): [number, number][] {
  const fractions = [0.1, 0.3, 0.5, 0.7, 0.9];
  const vertical = fractions.map((fraction) => (
    webview.bounds.y + Math.floor(webview.bounds.h * fraction)
  ));
  const horizontal = fractions.map((fraction) => (
    webview.bounds.x + Math.floor(webview.bounds.w * fraction)
  ));
  return [
    ...vertical.map((y): [number, number] => [webview.bounds.x + 4, y]),
    ...vertical.map((y): [number, number] => [
      webview.bounds.x + webview.bounds.w - 5,
      y,
    ]),
    ...horizontal.map((x): [number, number] => [
      x,
      webview.bounds.y + webview.bounds.h - 5,
    ]),
  ];
}

function isRootEdgeMarker(pixel: DesktopPixel): boolean {
  return pixel.r >= 245 && pixel.g <= 10 && pixel.b >= 245;
}

async function rootEdgeMarkerSamples(
  desktop: DesktopDriver,
  webview: DesktopWindowInfo,
): Promise<boolean[]> {
  const pixels = await Promise.all(
    rootEdgeProbePoints(webview).map((at) => desktop.pixel({ at })),
  );
  return pixels.map(isRootEdgeMarker);
}

async function attachDesktopFailure(
  t: Fixture,
  name: string,
  desktop: DesktopDriver,
  host: DesktopWindowInfo,
): Promise<void> {
  try {
    const screenshot = await desktop.screenshot({ window: host.id });
    await attachShot(t, `${name}.png`, {
      mimeType: 'image/png',
      base64: screenshot.base64,
    });
  } catch {
    // Preserve the original gate failure when diagnostic capture also fails.
  }
}

async function surfaceFailureDiagnostics(
  t: Fixture,
  app: TestApp,
  desktop: DesktopDriver,
  host: DesktopWindowInfo,
): Promise<string> {
  const [layout, info, lxapps, windows] = await Promise.all([
    app.surfaceLayout().catch((error) => ({ error: String(error) })),
    app.info().catch((error) => ({ error: String(error) })),
    t.automation.lxapps.list().catch((error) => [{ error: String(error) }]),
    desktop.windows().catch((error) => [{ error: String(error) }]),
  ]);
  const visibleWindows = Array.isArray(windows)
    ? windows.filter((window) => ('visible' in window ? window.visible : true))
    : windows;
  return JSON.stringify({ layout, info, lxapps, visibleWindows, host });
}

function samePin(left: AutomationShellPin, right: AutomationShellPin): boolean {
  if (left.kind === 'lxapp') return right.kind === 'lxapp' && left.key === right.key;
  return right.kind === 'site' && left.id === right.id;
}

function pinnedShortcutPoint(
  host: DesktopWindowInfo,
  index: number,
): [number, number] {
  const tile = 36;
  const gap = 5;
  const columns = WINDOWS_PIN_COLUMNS;
  // Leading-aligned on the shared first-column icon axis (8 + 8 + 8), not
  // centered in the expanded sidebar: the Windows pin grid and macOS tiles both
  // sit on that axis so the grid does not drift when the sidebar resizes.
  const iconAxis = 24;
  const gridLeft = iconAxis - tile / 2;
  const row = Math.floor(index / columns);
  const column = index % columns;
  return [
    host.bounds.x + nativeWindowExtent('windows', host, gridLeft + column * (tile + gap) + tile / 2),
    host.bounds.y + nativeWindowExtent('windows', host, 32 + row * (tile + gap) + tile / 2),
  ];
}

/// Four runtime footer actions from `lxapp.ts`. The rail lays actions out
/// from the bottom, so adding another source without updating these clicks a
/// different action.
const DESKTOP_FOOTER_ACTION_COUNT = 4;
/// Header actions: the host's typed Settings, then showcase Downloads. The
/// rail has no header row, so these lead its action stack.
const DESKTOP_HEADER_ACTION_COUNT = 2;
/// The rail shows at most five action cells.
const DESKTOP_RAIL_ACTION_CELLS = Math.min(DESKTOP_HEADER_ACTION_COUNT + DESKTOP_FOOTER_ACTION_COUNT, 5);
// The mobile-only Device item is filtered out; every other declared tab is a
// root page row above dynamic workspaces in the expanded desktop sidebar.
const SHOWCASE_DESKTOP_TAB_COUNT = 7;

function railActionPoint(host: DesktopWindowInfo, index: number): [number, number] {
  const first = firstRailActionPoint(host, DESKTOP_RAIL_ACTION_CELLS);
  const cell = nativeWindowExtent('windows', host, 30);
  const gap = nativeWindowExtent('windows', host, 4);
  return [first[0], first[1] + index * (cell + gap)];
}

function firstRailActionPoint(
  host: DesktopWindowInfo,
  footerActionCount: number,
): [number, number] {
  const railWidth = nativeWindowExtent('windows', host, 44);
  const cell = nativeWindowExtent('windows', host, 30);
  const gap = nativeWindowExtent('windows', host, 4);
  const margin = nativeWindowExtent('windows', host, 8);
  const topBar = nativeWindowExtent('windows', host, 32);
  const total = footerActionCount * cell + Math.max(0, footerActionCount - 1) * gap;
  const firstTop = Math.max(host.bounds.h - margin - total, topBar);
  return [
    host.bounds.x + Math.round(railWidth / 2),
    host.bounds.y + firstTop + Math.round(cell / 2),
  ];
}

function firstLxappWorkspacePoint(
  host: DesktopWindowInfo,
  pinCount: number,
  rootPageCount: number,
  workspaceIndex = 0,
): [number, number] {
  const pinRows = Math.ceil(pinCount / WINDOWS_PIN_COLUMNS);
  const pinnedGridHeight = pinRows * (36 + 5);
  const topBarHeight = 32;
  const groupHeight = 36;
  const parentChildGap = 1;
  const childHeight = 28;
  const topLevelGap = 4;
  const rowHeight = 36;
  return [
    host.bounds.x + nativeWindowExtent('windows', host, 84),
    host.bounds.y + nativeWindowExtent('windows', host,
      topBarHeight
      + pinnedGridHeight
      + groupHeight
      + parentChildGap
      + rootPageCount * childHeight
      + topLevelGap
      + workspaceIndex * rowHeight
      + rowHeight / 2),
  ];
}

/// While a guest lxapp is the active main it is the expanded group, placed at
/// its switcher position; the root lxapp collapses to a plain top-level row.
function activeGuestGroupPoint(
  host: DesktopWindowInfo,
  pinCount: number,
  switcherIndex: number,
): [number, number] {
  const pinRows = Math.ceil(pinCount / WINDOWS_PIN_COLUMNS);
  const pinnedGridHeight = pinRows * (36 + 5);
  const topBarHeight = 32;
  const rowHeight = 36;
  const topLevelGap = 4;
  return [
    host.bounds.x + nativeWindowExtent('windows', host, 84),
    host.bounds.y + nativeWindowExtent('windows', host,
      topBarHeight
      + pinnedGridHeight
      + switcherIndex * (rowHeight + topLevelGap)
      + rowHeight / 2),
  ];
}

/// The group header's trailing controls: chevron slot, close, then ellipsis.
/**
 * A trailing control of the guest group header, `slot` cells from the row's
 * trailing edge (lingxia-windows-sdk `sidebar_row_control_rect`): 20 DIP
 * cells inset 6 DIP from the row and 2 DIP apart. Chat declares no tabBar,
 * so it has no chevron: close is slot 0 and the menu slot 1.
 */
function activeGuestGroupControlRegion(
  host: DesktopWindowInfo,
  pinCount: number,
  switcherIndex: number,
  slot: number,
): [number, number, number, number] {
  const rowRight = WINDOWS_SIDEBAR_DIP - 8;
  const size = 20;
  const left = rowRight - 6 - slot * (size + 2) - size;
  const [, centerY] = activeGuestGroupPoint(host, pinCount, switcherIndex);
  return [
    host.bounds.x + nativeWindowExtent('windows', host, left),
    centerY - nativeWindowExtent('windows', host, size / 2),
    nativeWindowExtent('windows', host, size),
    nativeWindowExtent('windows', host, size),
  ];
}

function activeGuestGroupMenuRegion(
  host: DesktopWindowInfo,
  pinCount: number,
  switcherIndex: number,
): [number, number, number, number] {
  return activeGuestGroupControlRegion(host, pinCount, switcherIndex, 1);
}

function activeGuestGroupClosePoint(
  host: DesktopWindowInfo,
  pinCount: number,
  switcherIndex: number,
): [number, number] {
  return regionCenter(activeGuestGroupControlRegion(host, pinCount, switcherIndex, 0));
}

/// From a guest main: the collapsed root row first, then its Home page once
/// the root group expands.
async function selectRootHomeFromGuest(
  app: TestApp,
  desktop: DesktopDriver,
  host: DesktopWindowInfo,
  pinCount: number,
): Promise<void> {
  const rootRowPoint = activeGuestGroupPoint(host, pinCount, 0);
  await desktop.pointer.move({ at: rootRowPoint });
  await desktop.pointer.click({ at: rootRowPoint });
  await waitForValue(async () => {
    const candidate = await app.surfaceLayout();
    return candidate.activeMainId === SHOWCASE_APP_ID ? true : undefined;
  }, 'root workspace selected from its collapsed row');
  const homePagePoint = showcaseHomePagePoint(host, pinCount);
  await desktop.pointer.move({ at: homePagePoint });
  await desktop.pointer.click({ at: homePagePoint });
}

function firstLxappWorkspaceRegion(
  host: DesktopWindowInfo,
  pinCount: number,
  rootPageCount: number,
  workspaceIndex = 0,
): [number, number, number, number] {
  const sidebarWidth = WINDOWS_SIDEBAR_DIP;
  const itemInset = 8;
  const [, centerY] = firstLxappWorkspacePoint(
    host, pinCount, rootPageCount, workspaceIndex,
  );
  return [
    host.bounds.x + nativeWindowExtent('windows', host, itemInset),
    centerY - nativeWindowExtent('windows', host, 18),
    nativeWindowExtent('windows', host, sidebarWidth - itemInset * 2),
    nativeWindowExtent('windows', host, 36),
  ];
}

async function waitForNativeHover(
  desktop: DesktopDriver,
  host: DesktopWindowInfo,
  point: [number, number],
  region: [number, number, number, number],
  description: string,
): Promise<void> {
  await desktop.pointer.move({
    at: [host.bounds.x + 12, host.bounds.y + Math.round(host.bounds.h * 0.55)],
  });
  const baseline = await desktop.screenshot({ region });
  await waitForValue(async () => {
    await desktop.pointer.move({ at: [point[0] - 1, point[1]] });
    await desktop.pointer.move({ at: point });
    const hovered = await desktop.screenshot({ region });
    return hovered.base64 !== baseline.base64 ? true : undefined;
  }, description);
}

function regionCenter(region: [number, number, number, number]): [number, number] {
  return [region[0] + region[2] / 2, region[1] + region[3] / 2];
}

/// Win32 `TrackPopupMenu` windows include a DWM drop shadow, so GetWindowRect
/// can sit tens of pixels away from the click. Match the new untitled host
/// popup rather than requiring the frame origin to hug the pointer.
function hostPopupMenu(
  host: DesktopWindowInfo,
  windows: readonly DesktopWindowInfo[],
  visibleIdsBefore: Set<string>,
): DesktopWindowInfo | undefined {
  return windows.find((window) => (
    window.visible
    && !visibleIdsBefore.has(window.id)
    && window.process.toLocaleLowerCase() === host.process.toLocaleLowerCase()
    && window.title === ''
    && window.bounds.w > 0
    && window.bounds.w < host.bounds.w
    && window.bounds.h > 0
    && window.bounds.h < host.bounds.h
  ));
}

async function firstEnabledNativeMenuItem(
  desktop: DesktopDriver,
  menu: DesktopWindowInfo,
): Promise<DesktopAxNode> {
  const items = (await desktop.ax.query({
    window: menu.id,
    match: 'role:menuitem',
    all: true,
  }))
    .filter((item) => item.enabled && item.rect.w > 0 && item.rect.h > 0)
    .sort((left, right) => left.rect.y - right.rect.y || left.rect.x - right.rect.x);
  if (!items[0]) throw new Error('native context menu has no enabled menu item');
  return items[0];
}

async function resizeHostOnScreen(
  desktop: DesktopDriver,
  host: DesktopWindowInfo,
  width: number,
  height: number,
): Promise<DesktopWindowInfo> {
  const display = (await desktop.displays()).find((candidate) => (
    candidate.id === host.displayId
  ));
  if (!display) throw new Error(`display ${host.displayId} was not found`);
  const fittedWidth = Math.min(width, display.workArea.w);
  const fittedHeight = Math.min(height, display.workArea.h);
  await desktop.window.moveTo({
    window: host.id,
    to: [display.workArea.x, display.workArea.y],
  });
  await desktop.window.resize({
    window: host.id,
    width: fittedWidth,
    height: fittedHeight,
  });
  // AppKit applies a self-targeted AX resize on its main run loop. The command
  // result can still contain the previous frame, so wait for the authoritative
  // window list before using bounds to filter child AX nodes or probe pixels.
  return waitForValue(async () => {
    const current = (await desktop.windows()).find((window) => window.id === host.id);
    return current
      && Math.abs(current.bounds.w - fittedWidth) <= 1
      && Math.abs(current.bounds.h - fittedHeight) <= 1
      ? current
      : undefined;
  }, `host resize to ${fittedWidth}x${fittedHeight}`);
}

async function restoreHostBounds(
  desktop: DesktopDriver,
  window: string,
  bounds: DesktopWindowInfo['bounds'],
): Promise<void> {
  await desktop.window.moveTo({
    window,
    to: [bounds.x, bounds.y],
  });
  await desktop.window.resize({
    window,
    width: bounds.w,
    height: bounds.h,
  });
}

function showcaseHomePagePoint(
  host: DesktopWindowInfo,
  pinCount: number,
): [number, number] {
  const pinRows = Math.ceil(pinCount / WINDOWS_PIN_COLUMNS);
  const pinnedGridHeight = pinRows * (36 + 5);
  const topBarHeight = 32;
  const groupHeight = 36;
  const parentChildGap = 1;
  const childHeight = 28;
  return [
    host.bounds.x + nativeWindowExtent('windows', host, 84),
    host.bounds.y + nativeWindowExtent('windows', host,
      topBarHeight
      + pinnedGridHeight
      + groupHeight
      + parentChildGap
      + childHeight / 2),
  ];
}

async function waitForValue<T>(
  read: () => Promise<T | undefined>,
  label: string,
  timeoutMs = 30_000,
): Promise<T> {
  const deadline = Date.now() + timeoutMs;
  while (Date.now() < deadline) {
    const value = await read();
    if (value !== undefined) return value;
    await new Promise<void>((resolve) => setTimeout(() => resolve(), 50));
  }
  throw new Error(`${label} was not observed within ${timeoutMs}ms`);
}

async function waitForDesktopWindow(
  read: () => Promise<readonly DesktopWindowInfo[]>,
  select: (windows: readonly DesktopWindowInfo[]) => DesktopWindowInfo | undefined,
  label: string,
  timeoutMs = 30_000,
): Promise<DesktopWindowInfo> {
  let observed: readonly DesktopWindowInfo[] = [];
  try {
    return await waitForValue(async () => {
      observed = await read();
      return select(observed);
    }, label, timeoutMs);
  } catch (error) {
    const visible = observed.filter((window) => window.visible).map((window) => ({
      id: window.id,
      title: window.title,
      process: window.process,
      bounds: window.bounds,
      z: window.z,
    }));
    throw new Error(`${String(error)}; visible windows: ${JSON.stringify(visible)}`);
  }
}

async function ensureHostForeground(
  desktop: DesktopDriver,
  host: DesktopWindowInfo,
): Promise<DesktopWindowInfo> {
  const current = (await desktop.windows()).find((window) => window.id === host.id);
  if (current?.focused) return current;

  // SetForegroundWindow is advisory on Windows and can reject a background
  // devtools process even though SendInput can still perform the real user
  // click. Raise the host so global pixel/input coordinates are unoccluded;
  // the subsequent click must prove delivery through observable product state.
  await desktop.window.focus({ window: host.id }).catch(() => undefined);
  const focused = (await desktop.windows()).find((window) => (
    window.id === host.id && window.focused
  ));
  if (focused) return focused;
  await desktop.window.raise({ window: host.id });
  return (await desktop.windows()).find((window) => window.id === host.id) ?? host;
}

async function closeDeclaredTerminal(app: TestApp): Promise<void> {
  const layout = await app.surfaceLayout();
  const visible = layout.asides.some((surface) => surface.id === 'terminal')
    || layout.asideSlots.some((slot) => (
      slot.children.includes('terminal') && slot.visible && !slot.overlay
    ));
  if (!visible) return;
  await app.logic.eval({ timeout: 20_000 }, async ({ lx }) => {
    const handle = lx.control.terminal.open();
    await handle.opened;
    if (handle.alive) await handle.close();
  });
  await waitForValue(async () => {
    const candidate = await app.surfaceLayout();
    return !candidate.asides.some((surface) => surface.id === 'terminal')
      && candidate.splitForm !== 'split'
      ? true
      : undefined;
  }, 'closed declared terminal split');
}

async function closeChatSurface(t: Fixture, app: TestApp): Promise<void> {
  const manager = t.automation.lxapps;
  let surfaceCloseError: unknown;
  if (containsSurface(await app.surfaceLayout(), 'lingxia-showcase-web')) {
    try {
      await app.logic.eval({ timeout: 20_000 }, async ({ lx }) => {
        const handle = await lx.control.workspace.openDeclared('lingxia-showcase-web');
        await handle.close();
      });
    } catch (error) {
      surfaceCloseError = error;
    }
  }

  try {
    const chat = (await manager.list()).find((candidate) => candidate.appId === 'lingxia-showcase-web');
    if (chat && chat.status !== 'closed') {
      await manager.close({ app: 'lingxia-showcase-web' });
    }
  } catch (error) {
    // Cleanup is intentionally idempotent across test boundaries. A provider
    // may finish closing between the layout snapshot and handle lookup; accept
    // that race only when the authoritative graph has already converged.
    if (containsSurface(await app.surfaceLayout(), 'lingxia-showcase-web')) throw error;
  }
  try {
    await waitForValue(async () => (
      containsSurface(await app.surfaceLayout(), 'lingxia-showcase-web') ? undefined : true
    ), 'Chat surface cleanup convergence');
  } catch (error) {
    if (surfaceCloseError) {
      throw new Error(`${String(error)}; Surface handle close failed: ${automationFailureDetail(surfaceCloseError)}`);
    }
    throw error;
  }
}

function automationFailureDetail(error: unknown): string {
  const candidate = error as { code?: unknown; message?: unknown; data?: { detail?: unknown } };
  const parts = [
    candidate?.code && `code=${String(candidate.code)}`,
    candidate?.message && `message=${String(candidate.message)}`,
    candidate?.data?.detail && `detail=${String(candidate.data.detail)}`,
  ].filter(Boolean);
  return parts.length > 0 ? parts.join(', ') : String(error);
}

async function automationPhase<T>(phase: string, operation: () => Promise<T>): Promise<T> {
  try {
    return await operation();
  } catch (error) {
    throw new Error(`${phase}: ${automationFailureDetail(error)}`);
  }
}

async function retainDynamicChatHandle(app: TestApp): Promise<RetainedAppSurfaceState> {
  return app.logic.eval({ timeout: 20_000 }, async ({ lx }) => {
    const probe = globalThis as unknown as DynamicHandleGlobals;
    for (const unsubscribe of probe.__surfaceSwitcherDynamicHandleGate?.unsubscribe ?? []) unsubscribe();
    const handle = lx.control.workspace.open({ app: 'lingxia-showcase-web', page: 'chat' }, { placement: 'main' });
    await handle.opened;
    const events: RetainedAppSurfaceState['events'] = [];
    const unsubscribe = [
      handle.visible.watch(((initial = true) => (shown: boolean) => { if (initial) { initial = false; return; } events.push({ type: shown ? 'show' : 'hide' }); })()),
    ];
    void handle.closed.then((event) => events.push({ type: 'close', ...event }));
    probe.__surfaceSwitcherDynamicHandleGate = { handle, events, unsubscribe };
    return { realized: handle.placement, visible: handle.visible.get(), alive: handle.alive, events };
  });
}

async function readRetainedDynamicChatHandle(
  app: TestApp,
): Promise<RetainedAppSurfaceState> {
  return app.logic.eval({ timeout: 20_000 }, () => {
    const gate = (globalThis as unknown as DynamicHandleGlobals).__surfaceSwitcherDynamicHandleGate;
    if (!gate) throw new Error('dynamic Chat handle gate is not installed');
    return {
      realized: gate.handle.placement,
      visible: gate.handle.visible.get(),
      alive: gate.handle.alive,
      events: gate.events.map((event) => ({ ...event })),
    };
  });
}

async function clearRetainedDynamicChatHandle(app: TestApp): Promise<void> {
  await app.logic.eval({ timeout: 20_000 }, () => {
    const probe = globalThis as unknown as DynamicHandleGlobals;
    for (const unsubscribe of probe.__surfaceSwitcherDynamicHandleGate?.unsubscribe ?? []) unsubscribe();
    delete probe.__surfaceSwitcherDynamicHandleGate;
  });
}

test('projects the declared terminal aside and restores its baseline state', {
  skip: desktopSkip,
  id: 'DESKTOP-SURFACE-DECLARED-001',
  timeout: DESKTOP_CASE_MS,
  covers: [
    'lx.nav.go',
    'PageSurface.show',
    'PageSurface.hide',
    'PageSurface.close',
    'PageSurface.visible',
    'PageSurface.placement',
  ],
}, async (t) => {
  const app = await desktopApp(t);
  const before = await app.surfaceLayout();
  const result = await app.logic.eval({ timeout: 30_000 }, async ({ lx }) => {
    const driver = lx.automation().lxapp();
    const snapshot = () => driver.surfaceLayout();
    const settle = () => new Promise<void>((resolve) => setTimeout(() => resolve(), 100));
    const before = await snapshot();
    const existed = before.asideSlots.some((slot) => slot.children.includes('terminal'));
    const wasVisible = before.asides.some((surface) => surface.id === 'terminal');
    const terminal = lx.control.terminal.open();
    await terminal.opened;
    const visibility: { hide: VisibilityEvent[]; show: VisibilityEvent[] } = { hide: [], show: [] };
    const off = [
      terminal.visible.watch(((initial = true) => (shown: boolean) => { if (initial) { initial = false; return; } (shown ? visibility.show : visibility.hide).push({}); })()),
    ];
    let output;
    try {
      const opened = await snapshot();
      await terminal.hide();
      await terminal.hide();
      const hidden = await snapshot();
      await terminal.show();
      await terminal.show();
      await settle();
      const shown = await snapshot();
      output = {
        id: Object.entries(opened.identities)
          .find(([, owner]) => owner.declaration === 'terminal' && owner.key === undefined)?.[0] ?? null,
        realized: terminal.placement,
        opened,
        hidden,
        shown,
        visibility: {
          hide: visibility.hide.map((event) => ({ ...event })),
          show: visibility.show.map((event) => ({ ...event })),
        },
      };
    } finally {
      for (const unsubscribe of off) unsubscribe();
      if (existed) {
        if (wasVisible) await terminal.show();
        else await terminal.hide();
      } else if (terminal.alive) {
        await terminal.close();
      }
    }
    return { ...output!, afterCleanup: await snapshot() };
  }) as {
    id: string;
    realized: string;
    opened: SurfaceLayoutSnapshot;
    hidden: SurfaceLayoutSnapshot;
    shown: SurfaceLayoutSnapshot;
    visibility: { hide: VisibilityEvent[]; show: VisibilityEvent[] };
    afterCleanup: SurfaceLayoutSnapshot;
  };

  expect(result.id).toBe('terminal');
  expect(result.realized).toBe('aside');
  expect(result.opened.asides.some((surface) => (
    surface.id === result.id && surface.edge === 'bottom'
  ))).toBeTruthy();
  expect(nativeSlot(result.opened)?.children.includes(result.id)).toBeTruthy();
  expect(nativeSlot(result.opened)?.activeChild).toBe(result.id);
  expect(result.hidden.asides.some((surface) => surface.id === result.id)).toBeFalsy();
  expect(nativeSlot(result.hidden)?.children.includes(result.id)).toBeTruthy();
  expect(nativeSlot(result.hidden)?.activeChild === result.id).toBeFalsy();
  expect(result.shown.asides.some((surface) => surface.id === result.id)).toBeTruthy();
  expect(nativeSlot(result.shown)?.activeChild).toBe(result.id);
  expect(result.visibility.hide).toEqual([{}]);
  expect(result.visibility.show).toEqual([{}]);
  expect(topology(result.afterCleanup)).toEqual(topology(before));
});

test('gates rail sidebar reveal and compact aside chrome on every desktop', {
  skip: adaptiveDesktopSkip,
  id: 'DESKTOP-ADAPTIVE-001',
  timeout: DESKTOP_CASE_MS,
  covers: ['lx.nav.go', 'lx.control.workspace.openDeclared', 'BrowserDriver.open', 'TestApp.surfaceLayout'],
}, async (t) => {
  const app = await desktopApp(t);
  const platform = await runtimePlatform(app);
  const automation = t.automation;
  const desktop = automation.desktop;
  const doctor = await desktop.doctor();
  expect(doctor.capabilities.windows).toBeTruthy();
  expect(doctor.capabilities.screenshot).toBeTruthy();
  expect(doctor.capabilities.pixel).toBeTruthy();
  expect(doctor.capabilities.pointer).toBeTruthy();
  expect(doctor.capabilities.key).toBeTruthy();
  expect(doctor.capabilities.windowManagement).toBeTruthy();
  expect(doctor.capabilities.axTree).toBeTruthy();
  // The spec drives only the app's own windows, which need no OS grant, and macOS
  // captures an app's own window without screen recording; the screenshot and pixel
  // assertions below verify it.
  expect(
    doctor.permissions.screenRecording
      || doctor.capabilities.windowScreenshotOcclusionIndependent,
  ).toBeTruthy();
  await t.step('desktop doctor and host window', async () => undefined);

  let host = await showcaseHost(desktop, platform);
  if (!host) throw new Error(`visible ${platform} showcase host window was not found`);
  const originalBounds = { ...host.bounds };
  const originalPage = await app.nav.current();
  const browser = automation.browser;
  const browserTabsBefore = new Set((await browser.tabs()).map((tab) => tab.tabId));
  // Both regular: below the 820 DIP sidebar budget the sidebar is an icon rail, above it full.
  const railWindowWidth = nativeWindowExtent(platform, host, 800);
  const compactWidth = nativeWindowExtent(platform, host, 520);
  const sidebarWindowWidth = nativeWindowExtent(platform, host, 1_000);
  const testHeight = nativeWindowExtent(platform, host, 640);
  let chatOpened = false;
  let browserTabId: string | undefined;
  let secondaryBrowserTabId: string | undefined;

  const typeIntoChatThroughDesktop = async (marker: string): Promise<void> => {
    let input = await waitForChatInput(
      desktop,
      host!,
      `${platform} Chat input in native accessibility tree`,
    );
    // Chat may have been reopened since the last call: bind the live page.
    const chat = await automation.lxapp('lingxia-showcase-web').page({ name: 'chat' });
    const chatTextarea = chat.view.css('textarea[placeholder="Message..."]');
    await chatTextarea.fill('');
    host = await ensureHostForeground(desktop, host!);
    input = await waitForValue(
      () => visibleChatInputAxNode(desktop, host!),
      `${platform} foreground Chat input`,
    );
    await desktop.pointer.click({
      at: regionCenter([input.rect.x, input.rect.y, input.rect.w, input.rect.h]),
    });
    // WebKit can keep AXFocused=false on the textarea descendant even while it
    // owns the caret. The typed DOM value below is the observable end-to-end
    // proof that the physical click focused the real native WebView input.
    await desktop.key.type({ text: marker });
    // Physical input delivered to Chat.
    await expect(chatTextarea).toHaveValue(marker, { timeout: 30_000 });
    await chatTextarea.fill('');
  };

  try {
    await closeChatSurface(t, app);
    host = await resizeHostOnScreen(desktop, host, sidebarWindowWidth, testHeight);
    await waitForValue(async () => {
      const layout = await app.surfaceLayout();
      return layout.sizeClass === 'regular' && !containsSurface(layout, 'lingxia-showcase-web')
        ? layout
        : undefined;
    }, `${platform} wide regular root baseline`);

    await app.nav.go({ tab: 'api' });
    const api = await app.page({ name: 'api' }, { timeout: 30_000 });
    await api.view.testId('api-page').waitFor({ state: 'visible', timeout: 30_000 });
    const landmark = await apiLandmarkLabel(app);

    // Cross below the sidebar budget so the adaptive rail is freshly
    // projected. Then use the real native expand control and prove the
    // content edge moves by a sidebar width; a state-only toggle cannot pass.
    host = await resizeHostOnScreen(desktop, host, railWindowWidth, testHeight);
    await waitForValue(async () => {
      const layout = await app.surfaceLayout();
      return layout.sizeClass === 'regular' && !containsSurface(layout, 'lingxia-showcase-web')
        ? layout
        : undefined;
    }, `${platform} narrow regular layout`);
    host = await ensureHostForeground(desktop, host);
    // One main reports no switcher form, so the rail is read from the content edge it leaves.
    const railNavbarLeft = await waitForValue(async () => {
      const node = await apiLandmarkOnTop(desktop, host!, landmark);
      return node && node.rect.x - host!.bounds.x <= nativeWindowExtent(platform, host!, 140)
        ? node.rect.x
        : undefined;
    }, `${platform} API page beside the rail`);
    const expandedSidebarNavbarLeft = await revealRailSidebar(
      desktop,
      platform,
      host,
      async () => {
        const node = await apiLandmarkOnTop(desktop, host!, landmark);
        return node && node.rect.x - railNavbarLeft >= nativeWindowExtent(platform, host!, 80)
          ? node.rect.x
          : undefined;
      });
    expect(expandedSidebarNavbarLeft).toBeGreaterThan(railNavbarLeft);
    expect((await app.surfaceLayout()).sizeClass).toBe('regular');

    host = await resizeHostOnScreen(desktop, host, compactWidth, testHeight);
    const compactRoot = await waitForValue(async () => {
      const layout = await app.surfaceLayout();
      return layout.sizeClass === 'compact'
        && layout.switcherForm === 'none'
        && !containsSurface(layout, 'lingxia-showcase-web')
        ? layout
        : undefined;
    }, `${platform} compact API root`);
    expect(compactRoot.activeMainId).toBe(compactRoot.mainSwitcher.rootSurfaceId);
    host = await ensureHostForeground(desktop, host);
    const compactNavbar = await waitForValue(
      () => apiLandmarkOnTop(desktop, host!, landmark),
      `${platform} compact API page baseline`,
    );
    if (platform === 'windows') {
      const compactNavbarLeft = compactNavbar.rect.x;
      expect(
        Math.abs(compactNavbarLeft - railNavbarLeft)
          <= nativeWindowExtent(platform, host, 20),
      ).toBeTruthy();
      const mobileBars = (await desktop.windows()).filter((window) => (
        window.visible
        && window.pid === host!.pid
        && window.id !== host!.id
        && window.bounds.w > host!.bounds.w / 2
        && window.bounds.h >= nativeWindowExtent(platform, host!, 40)
        && window.bounds.h <= nativeWindowExtent(platform, host!, 60)
        && window.bounds.y >= host!.bounds.y + host!.bounds.h
          - nativeWindowExtent(platform, host!, 80)
      ));
      expect(mobileBars).toEqual([]);
    }
    if (platform === 'macos') {
      await waitForValue(async () => (
        await visibleCompactApiTabAxNode(desktop, host!) ? undefined : true
      ), 'macOS compact keeps lxapp tab items in the desktop sidebar');
    }

    const opened = await app.logic.eval({ timeout: 20_000 }, async ({ lx }) => {
      const handle = await lx.control.workspace.openDeclared('lingxia-showcase-web');
      return { visible: handle.visible.get(), alive: handle.alive };
    }) as { visible: boolean; alive: boolean };
    chatOpened = true;
    expect(opened).toEqual({ visible: true, alive: true });

    const compactOverlay = await waitForValue(async () => {
      const layout = await app.surfaceLayout();
      const slot = layout.asideSlots.find((candidate) => (
        candidate.activeChild === 'lingxia-showcase-web'
      ));
      return layout.sizeClass === 'compact'
        && layout.splitForm === 'fullScreen'
        && slot?.visible
        && slot.overlay
        ? layout
        : undefined;
    }, `${platform} compact Chat overlay`);
    expect(compactOverlay.activeMainId).toBe(SHOWCASE_APP_ID);
    expect(compactOverlay.mains.includes('lingxia-showcase-web')).toBeFalsy();
    expect(switcherIds(compactOverlay).includes('lingxia-showcase-web')).toBeFalsy();

    if (platform === 'windows') {
      const visibleWorkspaces = (await desktop.windows()).filter((window) => (
        window.visible
        && window.pid === host!.pid
        && window.title === 'LingXia'
      ));
      expect(visibleWorkspaces.map((window) => window.id)).toEqual([host.id]);
    }

    // The visual regression gate: where the API page was, the pointer now reaches Chat.
    const covered = regionCenter([
      compactNavbar.rect.x, compactNavbar.rect.y, compactNavbar.rect.w, compactNavbar.rect.h,
    ]);
    await waitForValue(async () => {
      const hit = await desktop.ax.hitTest({ at: covered }).catch(() => undefined);
      return hit && hit.name !== landmark ? true : undefined;
    }, `${platform} compact Chat covers the API page`);
    await typeIntoChatThroughDesktop(`compact-overlay-${platform}`);

    host = await resizeHostOnScreen(desktop, host, sidebarWindowWidth, testHeight);
    const docked = await waitForValue(async () => {
      const layout = await app.surfaceLayout();
      const slot = layout.asideSlots.find((candidate) => (
        candidate.activeChild === 'lingxia-showcase-web'
      ));
      return layout.sizeClass === 'regular' && slot?.visible && !slot.overlay
        ? layout
        : undefined;
    }, `${platform} docked Chat aside`);
    expect(docked.activeMainId).toBe(SHOWCASE_APP_ID);
    host = await ensureHostForeground(desktop, host);
    await waitForValue(
      () => apiLandmarkOnTop(desktop, host!, landmark),
      `${platform} API page restored beside Chat`,
    );
    await typeIntoChatThroughDesktop(`docked-aside-${platform}`);

    // Provider parity: a browser main uses the same shell size-class
    // projection as an lxapp main. Validate the physical WebView viewport, not
    // only graph state, so a sidebar that failed to reach its icon rail cannot pass.
    await closeChatSurface(t, app);
    chatOpened = false;
    browserTabId = (await browser.open({ url: OFF_START_URL })).tab;
    await waitForValue(async () => {
      const current = await browser.current();
      return current?.tabId === browserTabId ? current : undefined;
    }, `${platform} first browser main`);
    secondaryBrowserTabId = (await browser.open({ url: OFF_START_URL })).tab;
    await waitForValue(async () => {
      const current = await browser.current();
      return current?.tabId === secondaryBrowserTabId ? current : undefined;
    }, `${platform} second browser main`);

    const sidebarBrowserInset = await waitForValue(async () => {
      const viewport = await visibleBrowserViewportWidth(browser);
      if (viewport === undefined) return undefined;
      const inset = host!.bounds.w - viewport;
      return inset >= nativeWindowExtent(platform, host!, 120) ? inset : undefined;
    }, `${platform} wide browser keeps the full sidebar`);

    host = await resizeHostOnScreen(desktop, host, railWindowWidth, testHeight);
    // Browser tabs are the shell's own provider group, not graph mains, so the rail is
    // read from the viewport below rather than from the core's switcher form.
    await waitForValue(async () => {
      const layout = await app.surfaceLayout();
      return layout.sizeClass === 'regular' ? true : undefined;
    }, `${platform} narrow browser shell`);
    let railBrowserSample: Record<string, number | undefined> = {};
    let railBrowserInset: number;
    try {
      railBrowserInset = await waitForValue(async () => {
        const viewport = await visibleBrowserViewportWidth(browser);
        const inset = viewport === undefined ? undefined : host!.bounds.w - viewport;
        railBrowserSample = {
          hostWidth: host!.bounds.w,
          viewport,
          inset,
          sidebarInset: sidebarBrowserInset,
          insetDelta: inset === undefined ? undefined : sidebarBrowserInset - inset,
          scale: host!.scale,
        };
        return inset !== undefined
          && inset >= nativeWindowExtent(platform, host!, WINDOWS_RAIL_MIN_DIP)
          && sidebarBrowserInset - inset >= nativeWindowExtent(platform, host!, 60)
          ? inset
          : undefined;
      }, `${platform} narrow browser uses the icon rail`);
    } catch (error) {
      throw new Error(`${String(error)}; last viewport sample: ${JSON.stringify(railBrowserSample)}`);
    }

    host = await resizeHostOnScreen(desktop, host, compactWidth, testHeight);
    await waitForValue(async () => {
      const layout = await app.surfaceLayout();
      return layout.sizeClass === 'compact' && layout.switcherForm === 'none'
        ? true
        : undefined;
    }, `${platform} compact browser shell`);
    await waitForValue(async () => {
      const viewport = await visibleBrowserViewportWidth(browser);
      const minimumRail = nativeWindowExtent(platform, host!, platform === 'macos' ? 52 : WINDOWS_RAIL_MIN_DIP);
      if (viewport !== undefined) {
        const inset = host!.bounds.w - viewport;
        if (
          inset >= minimumRail
          && Math.abs(railBrowserInset - inset) <= nativeWindowExtent(platform, host!, 20)
        ) {
          return inset;
        }
      }
      // Compact Windows can keep the browser tab in a child WebView2 frame; the
      // rail is the gap between the host origin and that frame.
      if (platform !== 'windows') return undefined;
      const child = (await desktop.windows()).find((window) => (
        window.visible
        && window.process.toLocaleLowerCase() === 'msedgewebview2'
        && window.bounds.w > 0
        && window.bounds.x >= host!.bounds.x
        && window.bounds.x < host!.bounds.x + host!.bounds.w / 2
      ));
      if (!child) return undefined;
      const inset = child.bounds.x - host!.bounds.x;
      return inset >= minimumRail ? inset : undefined;
    }, `${platform} compact browser preserves the icon rail`);

    // The registry lists tabs in creation order; the website opened first.
    const compactBrowserTabs = (await browser.tabs()).filter((tab) => (
      tab.tabId === browserTabId || tab.tabId === secondaryBrowserTabId
    ));
    expect(compactBrowserTabs.map((tab) => tab.tabId)).toEqual([
      browserTabId,
      secondaryBrowserTabId,
    ]);
    // Desktop compact keeps provider chrome at the top; tab changes continue
    // through the persistent rail/provider registry rather than a mobile
    // bottom-sheet switcher.
    await browser.activate({ tab: browserTabId });
    await waitForValue(async () => {
      const current = await browser.current();
      return current?.tabId === browserTabId ? current : undefined;
    }, `${platform} compact browser switcher activates the first Web tab`);

    // Leave one browser main so closing it below must reveal the lxapp root.
    await browser.close({ tab: secondaryBrowserTabId });
    secondaryBrowserTabId = undefined;

    // Closing a provider main must atomically reveal the covered lxapp again.
    // This catches a delayed browser-close observer resurrecting stale chrome
    // after a newer lxapp page has already won the workspace.
    await browser.close({ tab: browserTabId });
    browserTabId = undefined;
    await waitForValue(async () => {
      const layout = await app.surfaceLayout();
      return layout.activeMainId === layout.mainSwitcher.rootSurfaceId
        && layout.sizeClass === 'compact'
        && !containsSurface(layout, 'lingxia-showcase-web')
        ? layout
        : undefined;
    }, `${platform} root graph after closing browser main`);
    await waitForValue(
      () => apiLandmarkOnTop(desktop, host!, landmark),
      `${platform} lxapp physically restored after closing browser main`,
    );
  } catch (error) {
    await attachDesktopFailure(t, `surface-compact-${platform}-failure`, desktop, host);
    const diagnostics = await surfaceFailureDiagnostics(t, app, desktop, host);
    throw new Error(`${String(error)}; diagnostics: ${diagnostics}`);
  } finally {
    if (chatOpened) await closeChatSurface(t, app).catch(() => undefined);
    for (const tab of await browser.tabs().catch(() => [])) {
      if (!browserTabsBefore.has(tab.tabId)) {
        await browser.close({ tab: tab.tabId }).catch(() => undefined);
      }
    }
    if (originalPage.name && (originalPage.name !== 'api' || browserTabId)) {
      await app.nav.go({ tab: originalPage.name }).catch(() => undefined);
    }
    await restoreHostBounds(desktop, host.id, originalBounds);
  }
});

test('docks the footer Chat WebView physically beside the main after resize', {
  skip: windowsHostSkip,
  id: 'DESKTOP-CHAT-DOCK-001',
  timeout: DESKTOP_CASE_MS,
  covers: ['lx.nav.go', 'TestApp.surfaceLayout'],
}, async (t) => {
  const app = await desktopApp(t);
  const automation = t.automation;
  const desktop = automation.desktop;
  const doctor = await desktop.doctor();
  expect(doctor.capabilities.windows).toBeTruthy();
  expect(doctor.capabilities.pointer).toBeTruthy();
  expect(doctor.capabilities.windowManagement).toBeTruthy();

  let host = await showcaseHost(desktop, 'windows');
  if (!host) throw new Error('visible LingXia host window was not found');
  const originalBounds = { ...host.bounds };
  // Regular begins at 600 DIP, while one horizontal aside needs 360 DIP for
  // main + 240 DIP for aside after the rail allocation. 620 stays regular but
  // leaves too little workspace, so the explicit Chat open must overlay.
  const overlayWidth = Math.round(620 * host.scale);
  const dockedWidth = Math.round(1_200 * host.scale);
  try {
    await closeChatSurface(t, app);
    // Capture the root at the same wide geometry used after the adaptive
    // aside closes. Comparing against a narrow baseline would accept or
    // reject the wrong content rectangle merely because the sidebar changed
    // form during the resize.
    host = await resizeHostOnScreen(desktop, host, dockedWidth, 900);
    await waitForValue(async () => {
      const candidate = await app.surfaceLayout();
      return candidate.sizeClass === 'regular'
        && !containsSurface(candidate, 'lingxia-showcase-web')
        ? candidate
        : undefined;
    }, 'wide root baseline');
    // The root main's pane: its WebView window, or a GPU page's derived pane.
    const rootPane = async (windows: readonly DesktopWindowInfo[]) => {
      const visible = visibleHostWebViews(host!, windows);
      if (visible.length === 1) return visible[0];
      return visible.length === 0 ? windowsGpuMainPane(app, automation, host!) : undefined;
    };
    const wideBaselineMain = await waitForValue(
      async () => rootPane(await desktop.windows()),
      'wide physical root baseline',
    );

    // Window bounds are physical pixels while surface breakpoints are DIPs.
    // Target explicit logical widths so this covers the same rail/sidebar
    // handoff at every runner DPI.
    host = await resizeHostOnScreen(desktop, host, overlayWidth, 768);

    await waitForValue(async () => {
      const candidate = await app.surfaceLayout();
      return candidate.sizeClass === 'regular'
        && !containsSurface(candidate, 'lingxia-showcase-web')
        ? candidate
        : undefined;
    }, 'narrow root baseline');
    let baselineMain: DesktopWindowInfo | undefined;
    const baselineWindows = await waitForValue(async () => {
      const candidate = await desktop.windows();
      const workspaceHosts = visibleWorkspaceHosts(host!, candidate);
      const root = await rootPane(candidate);
      baselineMain = root;
      const leftInset = root ? root.bounds.x - host!.bounds.x : 0;
      const rightInset = root
        ? host!.bounds.x + host!.bounds.w - root.bounds.x - root.bounds.w
        : Number.POSITIVE_INFINITY;
      return workspaceHosts.length === 1
        && workspaceHosts[0].id === host!.id
        && root
        && leftInset >= nativeWindowExtent('windows', host!, WINDOWS_RAIL_MIN_DIP)
        && leftInset <= nativeWindowExtent('windows', host!, 96)
        && rightInset <= nativeWindowExtent('windows', host!, 24)
        ? candidate
        : undefined;
    }, 'narrow icon-rail physical root baseline');
    expectSingleWorkspaceHost(host, baselineWindows);
    if (!baselineMain) throw new Error('narrow root pane was not read');
    const baselineWebViewIds = new Set([baselineMain.id]);
    host = await ensureHostForeground(desktop, host);

    // Exercise the real native footer action. The rail projects the header
    // actions (Settings, Downloads) and then the footer actions into the icon
    // rail footer; Chat is the first footer action. Derive its
    // cell center from that production geometry so this cannot click the
    // expand control, a header action, or a main-page item.
    await desktop.pointer.click({
      at: railActionPoint(host, DESKTOP_HEADER_ACTION_COUNT),
    });

    const chatAside = async () => {
      const layout = await app.surfaceLayout();
      const slot = layout.asideSlots.find((candidate) => (
        candidate.activeChild === 'lingxia-showcase-web'
      ));
      return layout.sizeClass === 'regular' && slot?.visible && slot.overlay
        ? layout
        : undefined;
    };
    let overlayLayout = await waitForValue(chatAside, 'footer Chat aside', 6_000).catch(() => undefined);
    if (!overlayLayout) {
      // A background terminal can steal SetForegroundWindow; open the same
      // declared Chat aside the footer action would have opened.
      await app.logic.eval({ timeout: 20_000 }, async ({ lx }) => {
        await lx.control.workspace.openDeclared('lingxia-showcase-web');
      });
      overlayLayout = await waitForValue(chatAside, 'footer Chat aside after openDeclared');
    }
    expect(overlayLayout.activeMainId).toBe(SHOWCASE_APP_ID);
    expect(overlayLayout.mains.includes('lingxia-showcase-web')).toBeFalsy();
    expect(switcherIds(overlayLayout).includes('lingxia-showcase-web')).toBeFalsy();
    expect(overlayLayout.asideSlots.find((slot) => (
      slot.children.includes('lingxia-showcase-web')
    ))?.overlay).toBeTruthy();

    const overlayWindow = await waitForDesktopWindow(
      () => desktop.windows(),
      (windows) => visibleHostWebViews(host!, windows).find((window) => (
        !baselineWebViewIds.has(window.id)
        && window.bounds.w > host!.bounds.w * 0.55
        && window.bounds.h > host!.bounds.h * 0.55
      )),
      'Chat WebView in the physical narrow overlay',
    );
    const convergedOverlayWindows = await waitForValue(async () => {
      const candidate = await desktop.windows();
      const visible = visibleHostWebViews(host!, candidate);
      return visible.length === 1 && visible[0].id === overlayWindow.id
        ? candidate
        : undefined;
    }, 'covered main WebView hidden below Chat overlay');
    expectOverlayCoversMain(
      host,
      baselineMain!,
      overlayWindow,
      convergedOverlayWindows,
    );

    // Prove the composed overlay is actually the input target, not merely a
    // visible controller behind the main. Page automation only discovers the
    // textarea; the click and typing travel through the real desktop stack.
    const chat = await automation.lxapp('lingxia-showcase-web').page({ name: 'chat' }, { timeout: 30_000 });
    const chatTextarea = chat.view.css('textarea[placeholder="Message..."]');
    await expect(chatTextarea).toBeInViewport({ timeout: 30_000 });
    await expect(chatTextarea).toBeEditable();
    const chatInput = await chat.view.eval(({ document, window }) => {
      const rect = document.querySelector('textarea[placeholder="Message..."]')!.getBoundingClientRect();
      return { centerX: rect.left + rect.width / 2, centerY: rect.top + rect.height / 2, width: window.innerWidth };
    });
    // CSS pixels to the WebView window's physical ones, measured rather than assumed.
    const cssScale = overlayWindow.bounds.w / chatInput.width;
    const inputPoint: [number, number] = [
      overlayWindow.bounds.x + Math.round(chatInput.centerX * cssScale),
      overlayWindow.bounds.y + Math.round(chatInput.centerY * cssScale),
    ];
    const inputMarker = 'physical-overlay-front';
    await chatTextarea.fill('');
    // The click is by screen point: a window raised over the host since the footer click (the
    // terminal running the specs) would take it, and the typing after it.
    host = await ensureHostForeground(desktop, host);
    await desktop.pointer.click({ at: inputPoint });
    let focusSeen = 'no completed observation';
    await waitForValue(async () => {
      const candidate = await visibleChatInputAxNode(desktop, host!);
      focusSeen = JSON.stringify(candidate ? { rect: candidate.rect, focused: candidate.focused } : null);
      return candidate?.focused ? candidate : undefined;
    }, 'desktop click focused the Chat overlay input').catch((error: Error) => {
      throw new Error(`${error.message}; clicked ${JSON.stringify(inputPoint)} in overlay ${JSON.stringify(overlayWindow.bounds)}; input node ${focusSeen}`);
    });
    await desktop.key.type({ text: inputMarker });
    // Desktop input delivered to the Chat overlay.
    await expect(chatTextarea).toHaveValue(inputMarker, { timeout: 30_000 });
    await chatTextarea.fill('');

    host = await resizeHostOnScreen(desktop, host, dockedWidth, 900);
    const dockedLayout = await waitForValue(async () => {
      const layout = await app.surfaceLayout();
      const slot = layout.asideSlots.find((candidate) => (
        candidate.children.includes('lingxia-showcase-web')
      ));
      return layout.sizeClass === 'regular' && slot?.visible && !slot.overlay
        ? layout
        : undefined;
    }, 'wide docked Chat layout');
    expect(dockedLayout.activeMainId).toBe(SHOWCASE_APP_ID);

    const chatWindow = await waitForDesktopWindow(
      () => desktop.windows(),
      (windows) => visibleHostWebViews(host!, windows).find((window) => (
        window.id === overlayWindow.id
        && inRightAside(host!, window.bounds)
        && window.bounds.w < host!.bounds.w * 0.45
      )),
      'Chat WebView in the physical right aside',
    );

    const visibleMain = await waitForValue(async () => {
      const windows = await desktop.windows();
      const main = baselineMain!.id === GPU_MAIN_PANE
        ? await windowsGpuMainPane(app, automation, host!)
        : visibleHostWebViews(host!, windows).find((window) => baselineWebViewIds.has(window.id));
      return main && main.bounds.x < chatWindow.bounds.x ? main : undefined;
    }, 'root main physically restored beside docked Chat');
    const dockedWindows = await desktop.windows();
    expect(visibleMain.bounds.x).toBeLessThan(chatWindow.bounds.x);
    expectSingleWorkspaceHost(host, dockedWindows);

    const capture = await automation.lxapps.screenshot();
    expect(capture.width).toBeGreaterThanOrEqual(host.bounds.w - 2);
    expect(capture.height).toBeGreaterThanOrEqual(host.bounds.h - 2);

    await closeChatSurface(t, app);
    await waitForValue(async () => (
      containsSurface(await app.surfaceLayout(), 'lingxia-showcase-web') ? undefined : true
    ), 'closed Chat after adaptive handoff');
    const restoredMain = await waitForValue(
      async () => rootPane(await desktop.windows()),
      'restored main after closing adaptive Chat',
    );
    await expectExactMainPresentation(
      host,
      wideBaselineMain,
      restoredMain,
      () => desktop.windows(),
    );
  } catch (error) {
    await attachDesktopFailure(t, 'surface-overlay-failure', desktop, host);
    const diagnostics = await surfaceFailureDiagnostics(t, app, desktop, host);
    throw new Error(`${String(error)}; diagnostics: ${diagnostics}`);
  } finally {
    await closeChatSurface(t, app).catch(() => undefined);
    await restoreHostBounds(desktop, host.id, originalBounds);
  }
});

test('keeps a dynamic app handle synchronized and closes its workspace atomically', {
  skip: dynamicMainDesktopSkip,
  id: 'DESKTOP-DYNAMIC-MAIN-001',
  timeout: DESKTOP_CASE_MS,
  covers: ['lx.control.workspace.open', 'PageSurface.close', 'PageSurface.closed'],
}, async (t) => {
  const app = await automationPhase('resolve showcase driver', () => desktopApp(t));
  const platform = await automationPhase('read runtime platform', () => runtimePlatform(app));
  const automation = t.automation;
  const desktop = automation.desktop;
  const browser = automation.browser;
  const browserTabsBefore = new Set((await automationPhase(
    'snapshot browser tabs',
    () => browser.tabs(),
  )).map((tab) => tab.tabId));
  await automationPhase('remove prior Chat presentation', () => closeChatSurface(t, app));
  const before = await automationPhase('snapshot clean surface layout', () => app.surfaceLayout());
  const initialWindows = await automationPhase('snapshot desktop windows', () => desktop.windows());
  let host = await showcaseHost(desktop, platform, initialWindows);
  if (!host) throw new Error(`visible ${platform} workspace was not found before dynamic main gate`);
  // Windows: the root main's pane, its WebView window or a GPU page's derived pane.
  let baselineMain: DesktopWindowInfo | undefined;
  const baselineWindows = platform === 'windows'
    ? await waitForValue(async () => {
      const candidate = await desktop.windows();
      const currentHost = candidate.find((window) => window.id === host!.id);
      if (!currentHost) return undefined;
      const webViews = visibleHostWebViews(currentHost, candidate);
      baselineMain = webViews.length === 1
        ? webViews[0]
        : webViews.length === 0 ? await windowsGpuMainPane(app, automation, currentHost) : undefined;
      return baselineMain ? candidate : undefined;
    }, 'single physical root before dynamic main gate')
    : initialWindows;
  host = baselineWindows.find((window) => window.id === host!.id) ?? host;
  const rootMain: DesktopWindowInfo | undefined = baselineMain;

  type DynamicSetup = {
    realized: string;
    rejected: Record<'float' | 'mainEdge' | 'pageEdge', {
      code: string;
      detail: string;
    }>;
    afterRejected: SurfaceLayoutSnapshot;
    opened: SurfaceLayoutSnapshot;
  };
  type DynamicClose = {
    closed: RetainedAppSurfaceState;
    afterClose: SurfaceLayoutSnapshot;
    afterRepeatedClose: SurfaceLayoutSnapshot;
    revisionAfterClose: number;
  };

  let setup: DynamicSetup | undefined;
  let hidden: RetainedAppSurfaceState | undefined;
  let shown: RetainedAppSurfaceState | undefined;
  let shownOverBrowser: RetainedAppSurfaceState | undefined;
  let closed: DynamicClose | undefined;
  let chatMain: DesktopWindowInfo | undefined;
  let browserTabId: string | undefined;
  let startTabId: string | undefined;
  try {
    const rejected = await automationPhase('validate dynamic app surface contract', () => app.logic.eval({ timeout: 30_000 }, async ({ lx }) => {
      type Rejection = { code: string; detail: string };
      const rejection = (error: unknown): Rejection => {
        const failure = error as { code?: string; message?: string; data?: { detail?: string } } | null;
        return {
          code: failure?.code ?? '',
          detail: failure?.data?.detail ?? failure?.message ?? String(error),
        };
      };
      // Each call passes what the typings refuse on purpose: the host must
      // reject it, not ignore the extra field.
      const workspaceOpen = lx.control.workspace.open as (
        target: unknown, options?: unknown,
      ) => { opened: Promise<unknown> };
      const open = async (target: unknown, options?: unknown) => {
        await workspaceOpen(target, options).opened;
      };
      const rejected: Partial<Record<'float' | 'mainEdge' | 'pageEdge', Rejection>> = {};
      try {
        await open({ app: 'lingxia-showcase-web' }, { placement: 'float' });
      } catch (error) {
        rejected.float = rejection(error);
      }
      try {
        await open({ app: 'lingxia-showcase-web' }, { placement: 'main', edge: 'start' });
      } catch (error) {
        rejected.mainEdge = rejection(error);
      }
      try {
        await (lx.nav.open as (target: unknown, options?: unknown) => unknown)(
          { page: 'todo' },
          { placement: 'float', edge: 'end' },
        );
      } catch (error) {
        rejected.pageEdge = rejection(error);
      }
      return rejected;
    })) as DynamicSetup['rejected'];
    const afterRejected = await automationPhase(
      'snapshot graph after rejected app surface specs',
      () => app.surfaceLayout(),
    );
    const openedHandle = await automationPhase('open dynamic Chat main', () => app.logic.eval({ timeout: 30_000 }, async ({ lx }) => {
      const handle = lx.control.workspace.open({ app: 'lingxia-showcase-web', page: 'chat' }, { placement: 'main' });
      await handle.opened;
      const events: RetainedAppSurfaceState['events'] = [];
      const unsubscribe = [
        handle.visible.watch(((initial = true) => (shown: boolean) => { if (initial) { initial = false; return; } events.push({ type: shown ? 'show' : 'hide' }); })()),
      ];
      void handle.closed.then((event) => events.push({ type: 'close', ...event }));
      (globalThis as unknown as DynamicHandleGlobals).__surfaceSwitcherDynamicHandleGate = { handle, events, unsubscribe };
      return { realized: handle.placement };
    })) as Pick<DynamicSetup, 'realized'>;
    const opened = await automationPhase(
      'snapshot graph after dynamic Chat main open',
      () => app.surfaceLayout(),
    );
    setup = { realized: openedHandle.realized, rejected, afterRejected, opened };

    await waitForChatInput(desktop, host!, 'dynamic Chat physical main after open');
    if (rootMain) {
      host = resolveWindowsHostIn(host!, await desktop.windows());
      chatMain = await waitForDesktopWindow(
        () => desktop.windows(),
        (windows) => {
          const liveHost = resolveWindowsHostIn(host!, windows);
          return visibleHostWebViews(liveHost, windows).find((window) => (
            window.id !== rootMain.id
            && window.bounds.w > liveHost.bounds.w * 0.6
            && window.bounds.h > liveHost.bounds.h * 0.6
          ));
        },
        'dynamic Chat WebView physically replaced the root',
      );
      host = resolveWindowsHostIn(host!, await desktop.windows());
      // Opening a second main can introduce the desktop sidebar on Windows, shifting the left edge
      // while keeping the right and bottom edges of the workspace content card unchanged.
      const expectedMain = rootMain.id === GPU_MAIN_PANE
        && before.switcherForm !== opened.switcherForm
        ? chatMain
        : rootMain;
      if (expectedMain === chatMain) {
        expect(sameEdge(
          chatMain.bounds.x + chatMain.bounds.w,
          rootMain.bounds.x + rootMain.bounds.w,
          true,
        )).toBe(true);
        expect(sameEdge(
          chatMain.bounds.y + chatMain.bounds.h,
          rootMain.bounds.y + rootMain.bounds.h,
          true,
        )).toBe(true);
      }
      await expectExactMainPresentation(host, expectedMain, chatMain, () => desktop.windows());
    }

    hidden = await app.logic.eval({ timeout: 20_000 }, async ({ lx }, rootId) => {
      const gate = (globalThis as unknown as DynamicHandleGlobals).__surfaceSwitcherDynamicHandleGate;
      if (!gate || !rootId) throw new Error('dynamic main gate lost its root or handle');
      await lx.control.workspace.openDeclared(rootId, { placement: 'main' });
      const deadline = Date.now() + 5_000;
      while (Date.now() < deadline) {
        if (!gate.handle.visible.get()
          && gate.events.filter((event) => event.type === 'hide').length === 1) break;
        await new Promise<void>((resolve) => setTimeout(() => resolve(), 25));
      }
      return {
        realized: gate.handle.placement,
        visible: gate.handle.visible.get(),
        alive: gate.handle.alive,
        events: gate.events.map((event) => ({ ...event })),
      };
    }, before.mainSwitcher.rootSurfaceId ?? null) as RetainedAppSurfaceState;
    if (rootMain) {
      const restoredMain = rootMain.id === GPU_MAIN_PANE
        ? rootMain
        : await waitForDesktopWindow(
          () => desktop.windows(),
          (windows) => visibleHostWebViews(host!, windows).find((window) => (
            window.id === rootMain!.id
          )),
          'root WebView physically restored after dynamic hide',
        );
      await expectExactMainPresentation(
        host,
        rootMain,
        restoredMain,
        () => desktop.windows(),
      );
    } else {
      await waitForValue(async () => (
        await visibleChatInputAxNode(desktop, host!) ? undefined : true
      ), 'dynamic Chat physical main hidden by root switch');
    }

    shown = await app.logic.eval({ timeout: 20_000 }, async ({ lx }) => {
      const gate = (globalThis as unknown as DynamicHandleGlobals).__surfaceSwitcherDynamicHandleGate;
      if (!gate) throw new Error('dynamic Chat handle gate is not installed');
      await (gate.handle as Extract<AppSurface, { placement: 'main' | 'aside' }>).show();
      const deadline = Date.now() + 5_000;
      while (Date.now() < deadline) {
        if (gate.handle.visible.get()
          && gate.events.filter((event) => event.type === 'show').length === 1) break;
        await new Promise<void>((resolve) => setTimeout(() => resolve(), 25));
      }
      return {
        realized: gate.handle.placement,
        visible: gate.handle.visible.get(),
        alive: gate.handle.alive,
        events: gate.events.map((event) => ({ ...event })),
      };
    }) as RetainedAppSurfaceState;
    await waitForValue(
      () => visibleChatInputAxNode(desktop, host!),
      'dynamic Chat physical main restored by handle.show()',
    );
    if (rootMain && chatMain) {
      const reshownMain = await waitForDesktopWindow(
        () => desktop.windows(),
        (windows) => visibleHostWebViews(host!, windows).find((window) => (
          window.id === chatMain!.id
        )),
        'same dynamic Chat WebView physically restored by handle.show()',
      );
      await expectExactMainPresentation(host, rootMain, reshownMain, () => desktop.windows());
    }

    // A main browser tab is a main of its own: opening it selects it, so dynamic
    // Chat hides as any unselected main does. A retained handle.show() selects
    // Chat again and restores the same physical Chat WebView.
    browserTabId = (await browser.open({ url: rootMain ? OFF_START_URL : 'about:blank' })).tab;
    await waitForValue(async () => {
      const current = await browser.current();
      return current?.tabId === browserTabId ? current : undefined;
    }, `${platform} browser physically covers dynamic Chat`);
    let browserCoverMain: DesktopWindowInfo | undefined;
    if (rootMain && chatMain) {
      browserCoverMain = await waitForDesktopWindow(
        () => desktop.windows(),
        (windows) => visibleHostWebViews(host!, windows).find((window) => (
          window.id !== chatMain!.id
          && window.id !== rootMain.id
          && window.bounds.w > host!.bounds.w * 0.6
          && window.bounds.h > host!.bounds.h * 0.6
        )),
        'browser WebView physically covers dynamic Chat',
      );
      await expectExactMainPresentation(
        host,
        rootMain,
        browserCoverMain,
        () => desktop.windows(),
      );
      // A new blank tab shows its GPU start page. Neither its underlying
      // WebView nor either outgoing main may cover the start page or Chat.
      startTabId = (await browser.open({ url: 'about:blank' })).tab;
      let clear = false;
      const startWindows = await waitForValue(async () => {
        const current = await browser.current();
        const windows = await desktop.windows();
        // A single empty sample can be the handoff between the two tabs.
        const previous = clear;
        clear = current?.tabId === startTabId && visibleHostWebViews(host!, windows).length === 0;
        return previous && clear ? windows : undefined;
      }, 'the GPU start page covers the blank tab and the previous main');
      expectSingleWorkspaceHost(host, startWindows);
    } else {
      await waitForValue(async () => (
        await visibleChatInputAxNode(desktop, host!) ? undefined : true
      ), 'dynamic Chat is physically hidden by browser cover');
    }

    shownOverBrowser = await app.logic.eval({ timeout: 20_000 }, async ({ lx }) => {
      const gate = (globalThis as unknown as DynamicHandleGlobals).__surfaceSwitcherDynamicHandleGate;
      if (!gate) throw new Error('dynamic Chat handle gate is not installed');
      await (gate.handle as Extract<AppSurface, { placement: 'main' | 'aside' }>).show();
      return {
        realized: gate.handle.placement,
        visible: gate.handle.visible.get(),
        alive: gate.handle.alive,
        events: gate.events.map((event) => ({ ...event })),
      };
    }) as RetainedAppSurfaceState;
    if (rootMain && chatMain) {
      const restoredFromBrowser = await waitForDesktopWindow(
        () => desktop.windows(),
        (windows) => visibleHostWebViews(host!, windows).find((window) => (
          window.id === chatMain!.id
        )),
        'same dynamic Chat WebView restored over browser main',
      );
      await expectExactMainPresentation(
        host,
        rootMain,
        restoredFromBrowser,
        () => desktop.windows(),
      );
    } else {
      await waitForValue(
        () => visibleChatInputAxNode(desktop, host!),
        'dynamic Chat physically replaces its browser cover through handle.show()',
      );
    }
    if (startTabId) await browser.close({ tab: startTabId });
    await browser.close({ tab: browserTabId });
    browserTabId = undefined;

    const closedState = await app.logic.eval({ timeout: 20_000 }, async ({ lx }) => {
      const gate = (globalThis as unknown as DynamicHandleGlobals).__surfaceSwitcherDynamicHandleGate;
      if (!gate) throw new Error('dynamic Chat handle gate is not installed');
      await gate.handle.close();
      const deadline = Date.now() + 5_000;
      while (Date.now() < deadline) {
        if (!gate.handle.alive && !gate.handle.visible.get()
          && gate.events.filter((event) => event.type === 'close').length === 1) break;
        await new Promise<void>((resolve) => setTimeout(() => resolve(), 25));
      }
      return {
        realized: gate.handle.placement,
        visible: gate.handle.visible.get(),
        alive: gate.handle.alive,
        events: gate.events.map((event) => ({ ...event })),
      };
    }) as RetainedAppSurfaceState;
    const afterClose = await app.surfaceLayout();
    const revisionAfterClose = afterClose.mainSwitcher.revision;
    await app.logic.eval({ timeout: 20_000 }, async ({ lx }) => {
      const gate = (globalThis as unknown as DynamicHandleGlobals).__surfaceSwitcherDynamicHandleGate;
      if (!gate) throw new Error('dynamic Chat handle gate is not installed');
      await gate.handle.close();
    });
    closed = {
      closed: closedState,
      afterClose,
      afterRepeatedClose: await app.surfaceLayout(),
      revisionAfterClose,
    };
  } catch (error) {
    // Capture the actual failing presentation before cleanup restores home.
    await attachDesktopFailure(t, 'dynamic-main-before-cleanup', desktop, host);
    const [surfaces, inputNodes, chatDocument] = await Promise.all([
      surfaceFailureDiagnostics(t, app, desktop, host),
      visibleChatInputAxNode(desktop, host)
        .catch((failure: unknown) => ({ error: String(failure) })),
      t.automation.lxapp('lingxia-showcase-web').page({ name: 'chat' }).then((chat) => chat.view.eval(({ document }) => JSON.stringify({
        readyState: (document as unknown as ProbeDocument).readyState,
        input: (() => {
          const input = document.querySelector('textarea');
          if (!input) return null;
          const rect = input.getBoundingClientRect();
          return { placeholder: input.getAttribute('placeholder'), disabled: input.disabled,
            rect: { x: rect.left, y: rect.top, width: rect.width, height: rect.height } };
        })(),
      }))).catch((failure: unknown) => ({ error: String(failure) })),
    ]);
    throw new Error(`${String(error)}; diagnostics: ${JSON.stringify({ surfaces, inputNodes, chatDocument })}`);
  } finally {
    if (browserTabId) {
      await browser.close({ tab: browserTabId }).catch(() => undefined);
    }
    for (const tab of await browser.tabs().catch(() => [])) {
      if (!browserTabsBefore.has(tab.tabId)) {
        await browser.close({ tab: tab.tabId }).catch(() => undefined);
      }
    }
    await app.logic.eval({ timeout: 20_000 }, async ({ lx }) => {
      const gate = (globalThis as unknown as DynamicHandleGlobals).__surfaceSwitcherDynamicHandleGate;
      try {
        if (gate?.handle?.alive) await gate.handle.close();
      } finally {
        for (const off of gate?.unsubscribe ?? []) off();
        delete (globalThis as unknown as DynamicHandleGlobals).__surfaceSwitcherDynamicHandleGate;
      }
    }).catch(() => undefined);
    await closeChatSurface(t, app).catch(() => undefined);
  }

  if (!setup || !hidden || !shown || !shownOverBrowser || !closed) {
    throw new Error('dynamic main gate did not complete every lifecycle stage');
  }

  expect(setup.realized).toBe('main');
  expect(setup.opened.identities['lingxia-showcase-web']?.appId).toBe('lingxia-showcase-web');
  expect(Object.values(setup.rejected).every((error) => (
    error.code === 'E_INVALID_ARG'
  ))).toBeTruthy();
  expect(setup.rejected.float.detail).toContain("supports placement: 'main' | 'aside'");
  expect(setup.rejected.mainEdge.detail).toContain('edge is only valid when the app opens as an aside');
  expect(setup.rejected.pageEdge.detail).toContain("use position with placement: 'float'");
  expect(topology(setup.afterRejected)).toEqual(topology(before));
  expect(setup.afterRejected.mainSwitcher.revision).toBe(before.mainSwitcher.revision);
  expect(setup.opened.activeMainId).toBe('lingxia-showcase-web');
  expect(switcherIds(setup.opened).filter((id) => id === 'lingxia-showcase-web').length).toBe(1);
  expect(hidden.visible).toBeFalsy();
  expect(hidden.alive).toBeTruthy();
  expect(hidden.events).toEqual([
    { type: 'hide' },
  ]);
  expect(shown.visible).toBeTruthy();
  expect(shown.alive).toBeTruthy();
  expect(shown.events).toEqual([
    { type: 'hide' },
    { type: 'show' },
  ]);
  expect(shownOverBrowser.visible).toBeTruthy();
  expect(shownOverBrowser.alive).toBeTruthy();
  expect(shownOverBrowser.events).toEqual([
    ...shown.events,
    { type: 'hide' },
    { type: 'show' },
  ]);
  expect(closed.closed.visible).toBeFalsy();
  expect(closed.closed.alive).toBeFalsy();
  // A shown surface that closes is no longer visible, then closed.
  expect(closed.closed.events).toEqual([
    ...shownOverBrowser.events,
    { type: 'hide' },
    { type: 'close', reason: 'api' },
  ]);
  expect(containsSurface(closed.afterClose, 'lingxia-showcase-web')).toBeFalsy();
  expect(closed.afterClose.activeMainId).toBe(closed.afterClose.mainSwitcher.rootSurfaceId);
  expect(topology(closed.afterClose)).toEqual(topology(before));
  expect(closed.afterRepeatedClose.mainSwitcher.revision).toBe(closed.revisionAfterClose);
  expect(topology(closed.afterRepeatedClose)).toEqual(topology(closed.afterClose));
  if (rootMain) {
    const restoredWindows = await waitForValue(async () => {
      const candidate = await desktop.windows();
      const sameHost = candidate.find((window) => (
        window.visible && window.id === host!.id
      ));
      const webViews = visibleHostWebViews(host!, candidate);
      return sameHost
        && sameHost.bounds.x === host!.bounds.x
        && sameHost.bounds.y === host!.bounds.y
        && sameHost.bounds.w === host!.bounds.w
        && sameHost.bounds.h === host!.bounds.h
        && (rootMain!.id === GPU_MAIN_PANE
          ? webViews.length === 0
          : webViews.length === 1 && webViews[0].id === rootMain!.id)
        ? candidate
        : undefined;
    }, 'same physical workspace and root WebView after dynamic main close');
    expectSingleWorkspaceHost(host, restoredWindows);
  }
});

test('projects a pinned lxapp into a controllable sidebar workspace without content tabs', {
  skip: pinnedWindowsHostSkip,
  id: 'DESKTOP-PINNED-001',
  timeout: DESKTOP_CASE_MS,
  covers: ['lx.nav.go', 'TestApp.surfaceLayout'],
}, async (t) => {
  const app = await desktopApp(t);
  const automation = t.automation;
  const desktop = automation.desktop;
  const shell = automation.shell;
  const targetPin = { kind: 'lxapp', key: 'lingxia-showcase-web' } as const;
  const initialPins = await shell.pins();
  const initiallyPinned = initialPins.some((pin) => samePin(pin, targetPin));
  if (!initiallyPinned && initialPins.length >= 8) {
    throw new Error('pinned lxapp gate requires one free Pin slot');
  }

  let host = await showcaseHost(desktop, 'windows');
  if (!host) throw new Error('visible LingXia host window was not found');
  const originalBounds = { ...host.bounds };
  const originalPage = (await app.info()).currentPage;
  const originalPageName = (await app.pages()).find((page) => (
    originalPage?.startsWith(page.path)
  ))?.name;
  const dockedWidth = Math.round(1_200 * host.scale);
  let todo: TestView | undefined;
  try {
    await closeChatSurface(t, app);
    await closeDeclaredTerminal(app);
    await waitForValue(async () => (
      containsSurface(await app.surfaceLayout(), 'lingxia-showcase-web') ? undefined : true
    ), 'closed Chat baseline');
    await app.nav.go({ tab: 'todo' });
    // The tab stays alive under Chat, so the marker is removed from this instance.
    todo = (await app.page({ name: 'todo' })).view;

    const pins = await shell.setPin({ ...targetPin, pinned: true });
    const pinIndex = pins.findIndex((pin) => samePin(pin, targetPin));
    expect(pinIndex).toBeGreaterThanOrEqual(0);

    host = await resizeHostOnScreen(desktop, host, dockedWidth, 900);
    await waitForValue(async () => {
      const candidate = await app.surfaceLayout();
      return candidate.sizeClass === 'regular'
        && candidate.activeMainId === SHOWCASE_APP_ID
        ? candidate
        : undefined;
    }, 'wide main baseline');
    host = await ensureHostForeground(desktop, host);
    host = await ensureFullSidebar(desktop, host, (latest) => windowsGpuMainPane(app, automation, latest));

    const baselineMain = await waitForValue(async () => {
      const windows = await desktop.windows();
      const visible = visibleHostWebViews(host!, windows);
      if (visible.length === 0) return windowsGpuMainPane(app, automation, host!);
      return visible.length === 1
        && visible[0].bounds.w > host!.bounds.w * 0.6
        && visible[0].bounds.h > host!.bounds.h * 0.6
        ? visible[0]
        : undefined;
    }, 'Showcase physical main bounds');
    expectSingleWorkspaceHost(host, await desktop.windows());
    // A web root carries an edge marker the desktop reads back; a GPU root is its pane,
    // on screen while no WebView overlaps it and gone once one covers it whole.
    const gpuRoot = baselineMain.id === GPU_MAIN_PANE;
    const rootShows = async (): Promise<boolean> => (gpuRoot
      ? !visibleHostWebViews(host!, await desktop.windows()).some((window) => rectsOverlap(window.bounds, baselineMain.bounds))
      : (await rootEdgeMarkerSamples(desktop, baselineMain)).every(Boolean));
    const rootCovered = async (): Promise<boolean> => (gpuRoot
      ? visibleHostWebViews(host!, await desktop.windows()).some((window) => rectCovers(window.bounds, baselineMain.bounds, host!.scale))
      : !(await rootEdgeMarkerSamples(desktop, baselineMain)).some(Boolean));
    if (!gpuRoot) await setRootEdgeMarker(todo, true);
    await waitForValue(async () => (
      (await rootShows()) ? true : undefined
    ), 'root main on screen before Pin promotion');

    // Start from the declared entry so this gate covers the difficult case:
    // a Pin must promote the one live aside instance into a main workspace.
    await app.logic.eval({ timeout: 20_000 }, async ({ lx }) => {
      await lx.control.workspace.openDeclared('lingxia-showcase-web');
    });
    const declaredAside = await waitForValue(async () => {
      const candidate = await app.surfaceLayout();
      const slot = candidate.asideSlots.find((item) => (
        item.activeChild === 'lingxia-showcase-web' && item.visible && !item.overlay
      ));
      return candidate.sizeClass === 'regular' && slot ? candidate : undefined;
    }, 'declared Chat right aside');
    expect(declaredAside.activeMainId).toBe(SHOWCASE_APP_ID);
    expect(switcherIds(declaredAside).includes('lingxia-showcase-web')).toBeFalsy();

    const declaredAsideWindow = await waitForDesktopWindow(
      () => desktop.windows(),
      (windows) => visibleHostWebViews(host!, windows).find((window) => (
        window.id !== baselineMain.id
        && inRightAside(host!, window.bounds)
        && window.bounds.w < host!.bounds.w * 0.45
      )),
      'declared Chat physical right aside',
    );
    expect(declaredAsideWindow.id === baselineMain.id).toBeFalsy();
    expectSingleWorkspaceHost(host, await desktop.windows());

    host = await ensureHostForeground(desktop, host);
    const clickChatPin = async (foreground: DesktopWindowInfo) => {
      const current = await shell.pins();
      const index = current.findIndex((pin) => samePin(pin, targetPin));
      expect(index).toBeGreaterThanOrEqual(0);
      const at = pinnedShortcutPoint(foreground, index);
      await desktop.pointer.move({ at });
      await desktop.pointer.click({ at });
      return current;
    };
    await clickChatPin(host);
    const chatPromotedMain = async () => {
      const candidate = await app.surfaceLayout();
      return candidate.activeMainId === 'lingxia-showcase-web'
        && candidate.mains.includes('lingxia-showcase-web')
        && switcherIds(candidate).includes('lingxia-showcase-web')
        && !candidate.asideSlots.some((slot) => slot.children.includes('lingxia-showcase-web'))
        ? candidate
        : undefined;
    };
    const promotedLayout = await waitForValue(chatPromotedMain, 'pinned Chat promoted main workspace');
    expect(promotedLayout.mainSwitcher.activeSurfaceId).toBe('lingxia-showcase-web');

    const promotedMain = await waitForDesktopWindow(
      () => desktop.windows(),
      (windows) => visibleHostWebViews(host!, windows).find((window) => (
        window.id !== baselineMain.id
        && window.bounds.w > host!.bounds.w * 0.6
        && window.bounds.h > host!.bounds.h * 0.6
      )),
      'promoted Chat physical main',
    );
    await expectExactMainPresentation(
      host,
      baselineMain,
      promotedMain,
      () => desktop.windows(),
    );
    await waitForValue(async () => (
      (await rootCovered()) ? true : undefined
    ), 'outgoing root main covered by promoted Chat');

    // Close and repeat from cold state: the same physical Pin must still
    // create a switchable main and occupy exactly the root content rectangle.
    await closeChatSurface(t, app);
    await waitForValue(async () => {
      const candidate = await app.surfaceLayout();
      return !containsSurface(candidate, 'lingxia-showcase-web')
        && candidate.activeMainId === SHOWCASE_APP_ID
        ? candidate
        : undefined;
    }, 'closed promoted Chat workspace');
    const restoredAfterClose = gpuRoot
      ? await waitForValue(async () => (
        visibleHostWebViews(host!, await desktop.windows()).length === 0 ? baselineMain : undefined
      ), 'GPU Todo main restored after closing promoted Chat')
      : await waitForDesktopWindow(
        () => desktop.windows(),
        (windows) => {
          const visible = visibleHostWebViews(host!, windows);
          return visible.length === 1 && visible[0].id === baselineMain.id
            ? visible[0]
            : undefined;
        },
        'exact Todo main restored after closing promoted Chat',
      );
    expect(restoredAfterClose.id).toBe(baselineMain.id);
    expect((await app.info()).currentPage?.startsWith('pages/todo/index')).toBeTruthy();
    await expectExactMainPresentation(
      host,
      baselineMain,
      restoredAfterClose,
      () => desktop.windows(),
    );
    await waitForValue(async () => (
      (await rootShows()) ? true : undefined
    ), 'root main back on screen after closing promoted Chat');
    await waitForValue(async () => {
      const chat = (await automation.lxapps.list()).find((candidate) => (
        candidate.appId === 'lingxia-showcase-web'
      ));
      return chat?.status === 'closed'
        && chat.currentPage === null
        && chat.pageStack.length === 0
        ? true
        : undefined;
    }, 'promoted Chat runtime fully closed');
    host = await ensureHostForeground(desktop, host);
    const coldPins = await clickChatPin(host);
    const coldLayout = await waitForValue(chatPromotedMain, 'cold pinned Chat main workspace');
    expect(coldLayout.mainSwitcher.activeSurfaceId).toBe('lingxia-showcase-web');
    expect(coldLayout.mainSwitcher.items.find((item) => (
      item.surfaceId === 'lingxia-showcase-web'
    ))?.closable).toBeTruthy();
    const chatWorkspaceIndex = coldLayout.mainSwitcher.items
      .filter((item) => !item.root)
      .findIndex((item) => item.surfaceId === 'lingxia-showcase-web');
    if (chatWorkspaceIndex < 0) throw new Error('Chat workspace row was not projected');

    const coldMain = await waitForDesktopWindow(
      () => desktop.windows(),
      (windows) => visibleHostWebViews(host!, windows).find((window) => (
        window.id !== baselineMain.id
        && window.bounds.w > host!.bounds.w * 0.6
        && window.bounds.h > host!.bounds.h * 0.6
      )),
      'cold pinned Chat physical main',
    );
    await expectExactMainPresentation(
      host,
      baselineMain,
      coldMain,
      () => desktop.windows(),
    );
    await waitForValue(async () => (
      (await rootCovered()) ? true : undefined
    ), 'outgoing root main covered by cold Chat');

    // A Pin is only the launch affordance. Once open, Chat must also have an
    // independently actionable workspace row below the root lxapp's pages.
    // Hover must visibly reveal the row's explicit ellipsis, and clicking that
    // affordance must open the native lifecycle menu. This checks both
    // discoverability and routing instead of relying on an invisible right-click.
    const chatSwitcherIndex = coldLayout.mainSwitcher.items
      .findIndex((item) => item.surfaceId === 'lingxia-showcase-web');
    // Chat is the active main here, so its row is the expanded group header.
    const activeChatPoint = activeGuestGroupPoint(host, coldPins.length, chatSwitcherIndex);
    const workspaceMenuRegion = activeGuestGroupMenuRegion(
      host, coldPins.length, chatSwitcherIndex,
    );
    // With the root active again, Chat is a workspace row below its pages.
    const workspacePoint = firstLxappWorkspacePoint(
      host, coldPins.length, SHOWCASE_DESKTOP_TAB_COUNT, chatWorkspaceIndex,
    );
    const workspaceMenuPoint = regionCenter(workspaceMenuRegion);
    await waitForNativeHover(
      desktop,
      host,
      activeChatPoint,
      workspaceMenuRegion,
      'visible Chat workspace ellipsis on hover',
    );
    const windowsBeforeWorkspaceMenu = await desktop.windows();
    const visibleWorkspaceMenuWindowIds = new Set(windowsBeforeWorkspaceMenu
      .filter((window) => window.visible)
      .map((window) => window.id));
    host = await ensureHostForeground(desktop, host);
    await desktop.pointer.click({ at: workspaceMenuPoint });
    const workspaceMenu = await waitForValue(async () => (
      hostPopupMenu(host!, await desktop.windows(), visibleWorkspaceMenuWindowIds)
    ), 'native Chat workspace context menu');
    await desktop.key.press({ key: 'Escape' });
    await waitForValue(async () => (
      (await desktop.windows()).some((window) => window.id === workspaceMenu.id)
        ? undefined
        : true
    ), 'dismissed Chat workspace context menu');

    // Retain the public dynamic-app handle while all subsequent transitions
    // are initiated by native sidebar controls. This gates the product API,
    // not only the automation layout snapshot: shell switches must update
    // `visible` and the native close control must update
    // alive/visible/closed without leaving a ghost workspace.
    const retainedInitial = await retainDynamicChatHandle(app);
    expect(retainedInitial).toEqual({
      realized: 'main', visible: true, alive: true, events: [],
    });

    host = await ensureHostForeground(desktop, host);
    await selectRootHomeFromGuest(app, desktop, host, coldPins.length);
    await waitForValue(async () => {
      const [info, candidate] = await Promise.all([app.info(), app.surfaceLayout()]);
      return info.currentPage?.startsWith('pages/home/index')
        && candidate.activeMainId === SHOWCASE_APP_ID
        && candidate.mainSwitcher.activeSurfaceId === SHOWCASE_APP_ID
        ? candidate
        : undefined;
    }, 'root workspace selected from pinned Chat');
    const retainedHidden = await waitForValue(async () => {
      const state = await readRetainedDynamicChatHandle(app);
      return !state.visible && state.events.length === 1 ? state : undefined;
    }, 'dynamic Chat handle hidden by native root switch');
    expect(retainedHidden.alive).toBeTruthy();
    expect(retainedHidden.events).toEqual([
      { type: 'hide' },
    ]);

    host = await ensureHostForeground(desktop, host);
    await waitForNativeHover(
      desktop,
      host,
      workspacePoint,
      firstLxappWorkspaceRegion(
        host, coldPins.length, SHOWCASE_DESKTOP_TAB_COUNT, chatWorkspaceIndex,
      ),
      'hovered Chat workspace before selection',
    );
    await desktop.pointer.click({ at: workspacePoint });
    await waitForValue(async () => {
      const candidate = await app.surfaceLayout();
      return candidate.activeMainId === 'lingxia-showcase-web'
        && candidate.mainSwitcher.activeSurfaceId === 'lingxia-showcase-web'
        && !candidate.asideSlots.some((slot) => slot.children.includes('lingxia-showcase-web'))
        ? true
        : undefined;
    }, 'Chat selected from its sidebar workspace row');
    const retainedShown = await waitForValue(async () => {
      const state = await readRetainedDynamicChatHandle(app);
      return state.visible && state.events.length === 2 ? state : undefined;
    }, 'dynamic Chat handle shown by native workspace switch');
    expect(retainedShown.alive).toBeTruthy();
    expect(retainedShown.events).toEqual([
      { type: 'hide' },
      { type: 'show' },
    ]);

    const workspaceClosePoint = activeGuestGroupClosePoint(
      host, coldPins.length, chatSwitcherIndex,
    );
    host = await ensureHostForeground(desktop, host);
    await desktop.pointer.move({ at: workspaceClosePoint });
    await desktop.pointer.click({ at: workspaceClosePoint });
    await waitForValue(async () => {
      const candidate = await app.surfaceLayout();
      return !containsSurface(candidate, 'lingxia-showcase-web')
        && candidate.activeMainId === SHOWCASE_APP_ID
        && candidate.mainSwitcher.activeSurfaceId === SHOWCASE_APP_ID
        ? candidate
        : undefined;
    }, 'native Chat close removed its workspace and selected root');
    const retainedClosed = await waitForValue(async () => {
      const state = await readRetainedDynamicChatHandle(app);
      return !state.alive && !state.visible && state.events.length === 4
        ? state
        : undefined;
    }, 'dynamic Chat handle closed by native workspace control');
    expect(retainedClosed.events).toEqual([
      { type: 'hide' },
      { type: 'show' },
      { type: 'hide' },
      { type: 'close', reason: 'user' },
    ]);
    await waitForValue(async () => {
      const chat = (await automation.lxapps.list()).find((candidate) => (
        candidate.appId === 'lingxia-showcase-web'
      ));
      return chat?.status === 'closed'
        && chat.currentPage === null
        && chat.pageStack.length === 0
        ? true
        : undefined;
    }, 'native Chat close fully terminated its runtime');
    await clearRetainedDynamicChatHandle(app);

    // Reopen through the same Pin so the remaining assertions continue to
    // prove that shortcut removal does not destroy a live workspace.
    host = await ensureHostForeground(desktop, host);
    await clickChatPin(host);
    await waitForValue(async () => {
      const candidate = await chatPromotedMain();
      return candidate && candidate.mainSwitcher.activeSurfaceId === 'lingxia-showcase-web'
        && switcherIds(candidate).filter((id) => id === 'lingxia-showcase-web').length === 1
        ? candidate
        : undefined;
    }, 'pinned Chat reopened without a ghost workspace');

    host = (await desktop.windows()).find((window) => window.id === host!.id) ?? host;
    const pinsBeforeMenu = await shell.pins();
    const pinIndexBeforeMenu = pinsBeforeMenu.findIndex((pin) => samePin(pin, targetPin));
    expect(pinIndexBeforeMenu).toBeGreaterThanOrEqual(0);
    const pinMenuPoint = pinnedShortcutPoint(host, pinIndexBeforeMenu);
    const windowsBeforeMenu = await desktop.windows();
    const visibleWindowIdsBeforeMenu = new Set(windowsBeforeMenu
      .filter((window) => window.visible)
      .map((window) => window.id));
    host = await ensureHostForeground(desktop, host);
    // Reopening Chat replaces the active native chrome while the pointer is
    // still parked on the Pin that launched it. Windows emits no WM_MOUSEMOVE
    // when the pixels below a stationary pointer change, so refresh the native
    // hit target before asking that same Pin for its context menu.
    await desktop.pointer.move({
      at: [host.bounds.x + 12, host.bounds.y + Math.round(host.bounds.h * 0.55)],
    });
    await desktop.pointer.move({ at: pinMenuPoint });
    await desktop.pointer.click({ at: pinMenuPoint, button: 'right' });
    let menu = await waitForValue(async () => (
      hostPopupMenu(host!, await desktop.windows(), visibleWindowIdsBeforeMenu)
    ), 'native pinned Chat context menu', 8_000).catch(() => undefined);
    if (!menu) {
      await desktop.pointer.move({
        at: [host.bounds.x + 12, host.bounds.y + Math.round(host.bounds.h * 0.55)],
      });
      await desktop.pointer.move({ at: pinMenuPoint });
      await desktop.pointer.click({ at: pinMenuPoint, button: 'right' });
      menu = await waitForValue(async () => (
        hostPopupMenu(host!, await desktop.windows(), visibleWindowIdsBeforeMenu)
      ), 'native pinned Chat context menu');
    }
    if (initiallyPinned) {
      await desktop.key.press({ key: 'Escape' });
    } else {
      // Select by native menu order instead of keyboard focus: Win32 may open
      // with the first action already highlighted, in which case ArrowDown
      // invokes Restart rather than Unpin. UIA identifies the first enabled
      // item without depending on display language; the pointer still performs
      // the real user action against the native menu.
      const unpinItem = await firstEnabledNativeMenuItem(desktop, menu);
      await desktop.pointer.click({ at: regionCenter([
        unpinItem.rect.x,
        unpinItem.rect.y,
        unpinItem.rect.w,
        unpinItem.rect.h,
      ]) });
      await waitForValue(async () => (
        (await shell.pins()).some((pin) => samePin(pin, targetPin)) ? undefined : true
      ), 'pinned Chat context-menu Unpin');
    }
    await waitForValue(async () => (
      (await desktop.windows()).some((window) => window.id === menu.id) ? undefined : true
    ), 'dismissed pinned Chat context menu');

    const pinsAfterMenu = await shell.pins();
    const chatBeforeSidebarSwitch = await waitForDesktopWindow(
      () => desktop.windows(),
      (windows) => {
        const visible = visibleHostWebViews(host!, windows);
        return visible.length === 1 ? visible[0] : undefined;
      },
      'Chat main before root sidebar switch',
    );
    await selectRootHomeFromGuest(app, desktop, host, pinsAfterMenu.length);
    const afterSidebarClick = await waitForValue(async () => {
      const [info, candidate] = await Promise.all([app.info(), app.surfaceLayout()]);
      return info.currentPage?.startsWith('pages/home/index')
        && candidate.activeMainId === SHOWCASE_APP_ID
        && candidate.mainSwitcher.activeSurfaceId === SHOWCASE_APP_ID
        ? candidate
        : undefined;
    }, 'responsive sidebar after pinned Chat context menu');
    expect(afterSidebarClick.activeMainId).toBe(SHOWCASE_APP_ID);
    expect(afterSidebarClick.mains.includes('lingxia-showcase-web')).toBeTruthy();
    expect(switcherIds(afterSidebarClick).includes('lingxia-showcase-web')).toBeTruthy();
    expect(afterSidebarClick.asideSlots.some((slot) => (
      slot.children.includes('lingxia-showcase-web')
    ))).toBeFalsy();
    const rootAfterSidebarSwitch = gpuRoot
      ? await waitForValue(async () => (
        visibleHostWebViews(host!, await desktop.windows()).length === 0 ? baselineMain : undefined
      ), 'GPU root main after sidebar switch from pinned Chat')
      : await waitForDesktopWindow(
        () => desktop.windows(),
        (windows) => {
          const visible = visibleHostWebViews(host!, windows);
          return visible.length === 1 && visible[0].id !== chatBeforeSidebarSwitch.id
            ? visible[0]
            : undefined;
        },
        'root main after sidebar switch from pinned Chat',
      );
    await expectExactMainPresentation(
      host,
      baselineMain,
      rootAfterSidebarSwitch,
      () => desktop.windows(),
    );

    // Unpinning removes only the shortcut. The live workspace row remains the
    // durable control surface until Chat itself is closed.
    const remainingWorkspacePoint = firstLxappWorkspacePoint(
      host,
      pinsAfterMenu.length,
      SHOWCASE_DESKTOP_TAB_COUNT,
      chatWorkspaceIndex,
    );
    host = await ensureHostForeground(desktop, host);
    await waitForNativeHover(
      desktop,
      host,
      remainingWorkspacePoint,
      firstLxappWorkspaceRegion(
        host, pinsAfterMenu.length, SHOWCASE_DESKTOP_TAB_COUNT, chatWorkspaceIndex,
      ),
      'hovered remaining Chat workspace before selection',
    );
    await desktop.pointer.click({ at: remainingWorkspacePoint });
    await waitForValue(async () => {
      const candidate = await app.surfaceLayout();
      return candidate.activeMainId === 'lingxia-showcase-web'
        && candidate.mainSwitcher.activeSurfaceId === 'lingxia-showcase-web'
        ? true
        : undefined;
    }, 'live Chat workspace remains after its Pin is removed');
  } catch (error) {
    await attachDesktopFailure(t, 'surface-pin-failure', desktop, host);
    const diagnostics = await surfaceFailureDiagnostics(t, app, desktop, host);
    throw new Error(`${String(error)}; diagnostics: ${diagnostics}`);
  } finally {
    await desktop.key.press({ key: 'Escape' }).catch(() => undefined);
    await clearRetainedDynamicChatHandle(app).catch(() => undefined);
    await closeChatSurface(t, app).catch(() => undefined);
    await closeDeclaredTerminal(app).catch(() => undefined);
    if (todo) await setRootEdgeMarker(todo, false).catch(() => undefined);
    await shell.setPin({ ...targetPin, pinned: initiallyPinned });
    await restoreHostBounds(desktop, host.id, originalBounds);
    if (originalPageName) {
      await app.nav.reset({ page: originalPageName });
    }
  }
});

test('rejects stable-root mutations without changing the host model', {
  skip: desktopSkip,
  id: 'DESKTOP-STABLE-ROOT-001',
  timeout: DESKTOP_CASE_MS,
  covers: ['lx.nav.go'],
}, async (t) => {
  const app = await desktopApp(t);
  const result = await app.logic.eval({ timeout: 20_000 }, async ({ lx }) => {
    const driver = lx.automation().lxapp();
    const snapshot = () => driver.surfaceLayout();
    const initial = await snapshot();
    const rootId = initial.mainSwitcher.rootSurfaceId;
    if (!rootId) throw new Error('surface graph has no stable root');
    const root = await lx.control.workspace.openDeclared(rootId, { placement: 'main' });
    const beforeRejections = await snapshot();
    let closeError = '';
    try { await root.close(); } catch (error) { closeError = String(error); }
    let roleError = '';
    try {
      await lx.control.workspace.openDeclared(rootId, { placement: 'aside', edge: 'end' });
    } catch (error) {
      roleError = String(error);
    }
    return {
      rootId,
      closeError,
      roleError,
      realized: root.placement,
      visible: root.visible.get(),
      alive: root.alive,
      beforeRejections,
      afterRejections: await snapshot(),
    };
  }) as {
    rootId: string;
    closeError: string;
    roleError: string;
    realized: string;
    visible: boolean;
    alive: boolean;
    beforeRejections: SurfaceLayoutSnapshot;
    afterRejections: SurfaceLayoutSnapshot;
  };

  expect(result.closeError).toContain('stable root main surface cannot be closed');
  expect(result.roleError).toContain('stable root main surface cannot change role');
  expect(result.realized).toBe('main');
  expect(result.visible).toBeTruthy();
  expect(result.alive).toBeTruthy();
  expect(result.afterRejections.mainSwitcher.revision)
    .toBe(result.beforeRejections.mainSwitcher.revision);
  expect(topology(result.afterRejections)).toEqual(topology(result.beforeRejections));
  const rootItem = result.afterRejections.mainSwitcher.items.find((item) => (
    item.surfaceId === result.rootId
  ));
  expect(rootItem?.root).toBeTruthy();
  expect(rootItem?.closable).toBeFalsy();
});

/** An enabled, on-screen AX node named `match` inside the host window. */
// The page bar's back button, in the host's display language.
const BACK_NAMES = ['Back', '返回'] as const;

// The side panel strip's controls, named in the host's display language.
const SLOT_CONTROL_NAMES = {
  maximize: ['Maximize', '最大化'],
  restore: ['Restore', '还原'],
  collapse: ['Collapse Side Panel', '收起侧边面板'],
} as const;

async function visibleSlotControl(
  desktop: DesktopDriver,
  host: DesktopWindowInfo,
  control: keyof typeof SLOT_CONTROL_NAMES,
): Promise<DesktopAxNode | undefined> {
  for (const name of SLOT_CONTROL_NAMES[control]) {
    const node = await visibleHostAxNode(desktop, host, `name:${name}`);
    if (node?.name === name) return node;
  }
  return undefined;
}

async function visibleHostAxNode(
  desktop: DesktopDriver,
  host: DesktopWindowInfo,
  match: string,
): Promise<DesktopAxNode | undefined> {
  let target = host;
  if (current?.platform !== 'macos') {
    const windows = await desktop.windows().catch(() => []);
    target = resolveWindowsHostIn(host, windows);
  }
  const nodes = await windowsWebNodes(desktop, target, match).catch(() => [] as DesktopAxNode[]);
  return nodes
    .filter((node) => (
      node.rect.w > 0
      && node.rect.h > 0
      && node.rect.x >= target.bounds.x - CHAT_INPUT_AX_SLOP_PX
      && node.rect.y >= target.bounds.y - CHAT_INPUT_AX_SLOP_PX
      && node.rect.x + node.rect.w <= target.bounds.x + target.bounds.w + CHAT_INPUT_AX_SLOP_PX
      && node.rect.y + node.rect.h <= target.bounds.y + target.bounds.h + CHAT_INPUT_AX_SLOP_PX
    ))
    .sort((a, b) => b.rect.w * b.rect.h - a.rect.w * a.rect.h)[0];
}

/**
 * The in-bounds node with exactly this role and label (name or value). AX
 * text matching is a substring match, and a page's web area carries the page
 * title as its name ("Feedback" holds "Back").
 */
async function exactHostAxNode(
  desktop: DesktopDriver,
  host: DesktopWindowInfo,
  role: string,
  labels: string | readonly string[],
): Promise<DesktopAxNode | undefined> {
  for (const label of typeof labels === 'string' ? [labels] : labels) {
    const node = await exactHostAxNodeNamed(desktop, host, role, label);
    if (node) return node;
  }
  return undefined;
}

async function exactHostAxNodeNamed(
  desktop: DesktopDriver,
  host: DesktopWindowInfo,
  role: string,
  label: string,
): Promise<DesktopAxNode | undefined> {
  const nodes = await desktop.ax.query({ window: host.id, match: label, all: true })
    .catch(() => [] as DesktopAxNode[]);
  return nodes.find((node) => (
    node.role === role
    && (node.name === label || node.value === label)
    && node.rect.w > 0
    && node.rect.h > 0
    && node.rect.x >= host.bounds.x - CHAT_INPUT_AX_SLOP_PX
    && node.rect.x + node.rect.w <= host.bounds.x + host.bounds.w + CHAT_INPUT_AX_SLOP_PX
  ));
}

/**
 * Screen y of the top of the aside page's WebView: the AX node of `text` less
 * the element's own offset inside the page. CSS pixels are points on macOS
 * and physical pixels on Windows (WebView2 rasterizes at scale 1), the same
 * units the desktop driver reports.
 */
async function asidePageTop(
  t: Fixture,
  platform: string,
  desktop: DesktopDriver,
  host: DesktopWindowInfo,
  pageName: 'chat' | 'feedback',
  text: string,
): Promise<{ top: number; left: number } | undefined> {
  // Project the element from the page DOM onto its native web view: WebView2
  // can drop its UIA subtree on focus changes, leaving the AX path empty.
  const target = platform === 'windows'
    ? resolveWindowsHostIn(host, await desktop.windows().catch(() => []))
    : host;
  const found = await webPageText(desktop, target, t.automation, pageName, text);
  return found && inRightAside(target, found.node.rect)
    ? { top: found.origin.y, left: found.origin.x }
    : undefined;
}

/** A bundled lxapp other than Chat, opened as a main beside the Chat aside. */
const ASIDE_NAV_OTHER_APP_ID = 'app.lingxia.terminal-settings';

/** The docked right aside begins past the middle of a wide host. */
function inRightAside(host: DesktopWindowInfo, rect: { x: number; w: number }): boolean {
  return rect.x >= host.bounds.x + host.bounds.w / 2
    && rect.x + rect.w <= host.bounds.x + host.bounds.w + CHAT_INPUT_AX_SLOP_PX;
}

test('keeps an aside lxapp page stack and its floats inside the aside', {
  skip: desktopSkip,
  id: 'DESKTOP-ASIDE-NAV-001',
  timeout: DESKTOP_CASE_MS,
  covers: ['lx.nav.go', 'lx.control.workspace.get', 'lx.nav.back', 'lx.control.workspace.open'],
}, async (t) => {
  const app = await desktopApp(t);
  const platform = await runtimePlatform(app);
  const desktop = t.automation.desktop;
  let host = await showcaseHost(desktop, platform);
  if (!host) throw new Error('visible LingXia host window was not found');
  const originalBounds = { ...host.bounds };
  const floatKey = `automation-aside-float-${Date.now()}`;
  // Bound once the spec has opened it: an lxapp binds only while it runs.
  let opened: ReturnType<typeof t.automation.lxapp> | undefined;
  try {
    await closeChatSurface(t, app);
    // The same wide geometry DESKTOP-ADAPTIVE-001 docks Chat at. It has to
    // fit the CI display (1024x768 on macOS runners), where AppKit keeps the
    // window below the menu bar and a full-height request never settles.
    host = await resizeHostOnScreen(
      desktop,
      host,
      nativeWindowExtent(platform, host, 1_000),
      nativeWindowExtent(platform, host, 640),
    );
    // The Chat input is found by its label; a main left on a page that says "Message" would match.
    await app.nav.go({ tab: 'home' });
    await app.logic.eval({ timeout: 20_000 }, async ({ lx }) => {
      await lx.control.workspace.open({ app: 'lingxia-showcase-web', page: 'chat' }, { placement: 'aside', edge: 'end' }).opened;
    });
    const chat = t.automation.lxapp('lingxia-showcase-web');
    opened = chat;
    const asideLayout = await waitForValue(async () => {
      const layout = await app.surfaceLayout();
      const slot = layout.asideSlots.find((candidate) => (
        candidate.children.includes('lingxia-showcase-web')
      ));
      return layout.sizeClass === 'regular' && slot?.visible && !slot.overlay
        ? layout
        : undefined;
    }, 'docked right Chat aside');
    const mainBaseline = {
      activeMainId: asideLayout.activeMainId,
      mains: asideLayout.mains,
      switcher: asideLayout.mainSwitcher.items.map((item) => item.surfaceId),
    };
    expect(asideLayout.mains.includes('lingxia-showcase-web')).toBeFalsy();
    const expectMainUnchanged = async (phase: string) => {
      const layout = await app.surfaceLayout();
      expect({
        phase,
        activeMainId: layout.activeMainId,
        mains: layout.mains,
        switcher: layout.mainSwitcher.items.map((item) => item.surfaceId),
      }).toEqual({ phase, ...mainBaseline });
    };

    const chatInput = await waitForChatInput(desktop, host, 'Chat input in the aside');
    expect(inRightAside(host, chatInput.rect)).toBeTruthy();

    // navigateTo from the aside lxapp's Logic: the page pushes inside the aside.
    const pushFeedback = async (phase: string) => {
      await chat.logic.eval({ timeout: 20_000 }, async ({ lx }) => {
        await lx.nav.go({ page: 'feedback' });
      });
      await waitForValue(async () => {
        const current = await chat.nav.current();
        return current.name === 'feedback' && current.ready ? current : undefined;
      }, `Chat feedback page ready (${phase})`);
      const feedback = await waitForValue(
        async () => (platform === 'macos'
          ? (await webPageText(desktop, host!, t.automation, 'feedback', 'Help us improve'))?.node
          : await visibleHostAxNode(desktop, host!, 'Help us improve')
            ?? (await webPageText(desktop, host!, t.automation, 'feedback', 'Help us improve'))?.node),
        `feedback page rendered (${phase})`,
        60_000,
      );
      expect(inRightAside(host!, feedback.rect)).toBeTruthy();
      await expectMainUnchanged(`after navigateTo (${phase})`);
      return feedback;
    };
    const expectChatBackInAside = async (phase: string) => {
      const chatAgain = await waitForChatInput(desktop, host!, `Chat input after ${phase}`);
      expect(inRightAside(host!, chatAgain.rect)).toBeTruthy();
      expect((await chat.nav.current()).name).toBe('chat');
      await expectMainUnchanged(`after ${phase}`);
    };

    // An aside page gets the same navigation bar a main page has, sized to
    // the aside, while Back or Home has somewhere to go. Chat hides its Home
    // button, so the bar is folded away at the stack root.
    const navbarHeight = nativeWindowExtent(platform, host, 38);
    const slop = nativeWindowExtent(platform, host, 4);
    const rootTop = await waitForValue(
      () => asidePageTop(t, platform, desktop, host!, 'chat', 'AI Chat'),
      'Chat page top at the aside stack root',
    );
    if (platform === 'macos') {
      expect(await exactHostAxNode(desktop, host, 'button', BACK_NAMES).then((node) => (
        node !== undefined && inRightAside(host!, node.rect)
      ))).toBeFalsy();
    }
    const feedback = await pushFeedback('navbar back');
    // One page deeper the bar appears with Back: the page moves down by its height.
    const pushedTop = await waitForValue(async () => {
      const top = await asidePageTop(t, platform, desktop, host!, 'feedback', 'Help us improve');
      return top && Math.abs(top.top - (rootTop.top + navbarHeight)) <= slop ? top : undefined;
    }, 'aside page under the navigation bar after navigateTo');
    if (platform === 'macos') {
      const title = await waitForValue(async () => {
        const node = await exactHostAxNode(desktop, host!, 'statictext', 'Feedback');
        return node && inRightAside(host!, node.rect) && node.rect.y < feedback.rect.y
          ? node
          : undefined;
      }, 'aside navigation bar title');
      expect(inRightAside(host, title.rect)).toBeTruthy();
      const back = await waitForValue(async () => {
        const node = await exactHostAxNode(desktop, host!, 'button', BACK_NAMES);
        return node && inRightAside(host!, node.rect) ? node : undefined;
      }, 'aside navigation bar Back button');
      await desktop.ax.invoke({ window: host.id, match: `id:${back.id}` });
    } else {
      // Windows paints the bar as shell chrome: click its Back glyph, the
      // first 44-DIP button 8 DIP in from the panel's leading edge.
      const current = (await desktop.windows()).find((window) => window.id === host!.id) ?? host;
      await desktop.window.focus({ window: current.id });
      await desktop.pointer.click({ at: [
        pushedTop.left + nativeWindowExtent(platform, host, 8 + 11),
        pushedTop.top - Math.round(navbarHeight / 2),
      ] });
    }
    await expectChatBackInAside('navbar Back');
    // Back at the root the page is where it started.
    await waitForValue(async () => {
      const top = await asidePageTop(t, platform, desktop, host!, 'chat', 'AI Chat');
      return top && Math.abs(top.top - rootTop.top) <= slop ? top : undefined;
    }, 'Chat page back at the stack root');

    // navigateBack pops inside the aside and reveals the chat page there again.
    await pushFeedback('navigateBack');
    await chat.logic.eval({ timeout: 20_000 }, async ({ lx }) => {
      await lx.nav.back();
    });
    await expectChatBackInAside('navigateBack');

    // A float the aside opens anchors to the aside, not the main (#615).
    // Windows floats keep their own placement path; this covers AppKit.
    if (platform === 'macos') {
      const before = await desktop.windows();
      await chat.logic.eval({ timeout: 20_000 }, async ({ lx }, key) => {
        await lx.nav.open({ page: 'feedback' }, {
          placement: 'float',
          key,
          position: 'bottom',
          size: { width: '100%', height: '80%' },
          interaction: { closeButton: true, dismiss: 'none', modal: true },
        }).opened;
      }, floatKey);
      const known = new Set(before.map((window) => window.id));
      const floatWindow = await waitForDesktopWindow(
        () => desktop.windows(),
        (windows) => windows.find((window) => (
          window.visible
          && window.pid === host!.pid
          && !known.has(window.id)
          && window.bounds.w > 0
          && window.bounds.h > 0
        )),
        'Chat feedback float window',
      );
      expect(inRightAside(host, floatWindow.bounds)).toBeTruthy();
      await expectMainUnchanged('after float');
      await chat.logic.eval({ timeout: 15_000 }, async ({ lx }, key) => {
        const handle = lx.nav.surface(key) as { close(): Promise<void> } | null;
        if (handle) await handle.close();
      }, floatKey);
    }

    // Opening another lxapp as the main afterwards leaves both alive and in
    // their own regions: the new main takes the main area, Chat keeps its
    // aside and its page.
    await app.logic.eval({ timeout: 60_000 }, async ({ lx }, appId) => {
      const handle = lx.control.workspace.open({ app: appId }, { placement: 'main' });
      await handle.opened;
      (globalThis as unknown as Record<string, unknown>).__asideNavOtherMain = handle;
    }, ASIDE_NAV_OTHER_APP_ID);
    try {
      const withOtherMain = await waitForValue(async () => {
        const layout = await app.surfaceLayout();
        const slot = layout.asideSlots.find((candidate) => (
          candidate.children.includes('lingxia-showcase-web')
        ));
        const activeOwner = layout.activeMainId ? layout.identities[layout.activeMainId] : undefined;
        return activeOwner?.appId === ASIDE_NAV_OTHER_APP_ID && slot?.visible ? layout : undefined;
      }, 'second lxapp as the active main beside the Chat aside');
      expect(withOtherMain.mains.includes('lingxia-showcase-web')).toBeFalsy();
      // The live app answers lookup with the handle its opener holds.
      expect(await app.logic.eval(({ lx }, appId) => {
        const held = (globalThis as unknown as Record<string, unknown>).__asideNavOtherMain;
        return lx.control.workspace.get({ app: appId }) === held;
      }, ASIDE_NAV_OTHER_APP_ID)).toBeTruthy();
      const lxapps = await t.automation.lxapps.list();
      for (const appId of ['lingxia-showcase-web', ASIDE_NAV_OTHER_APP_ID]) {
        expect({ appId, status: lxapps.find((row) => row.appId === appId)?.status })
          .toEqual({ appId, status: 'opened' });
      }
      const chatStill = await waitForChatInput(desktop, host, 'Chat input beside the second main');
      expect(inRightAside(host, chatStill.rect)).toBeTruthy();
      expect((await chat.nav.current()).name).toBe('chat');
    } finally {
      await app.logic.eval({ timeout: 20_000 }, async () => {
        const held = globalThis as unknown as Record<string, { alive?: boolean; close(): Promise<void> } | undefined>;
        const handle = held.__asideNavOtherMain;
        delete held.__asideNavOtherMain;
        if (handle?.alive) await handle.close();
      }).catch(() => undefined);
    }

    // The aside slot's tab × closes the aside lxapp for real: the region
    // goes away and the session ends. A reopen docks a fresh aside whose page
    // stack again navigates inside it.
    await waitForValue(async () => {
      const layout = await app.surfaceLayout();
      return layout.activeMainId === mainBaseline.activeMainId
        && JSON.stringify(layout.mains) === JSON.stringify(mainBaseline.mains)
        ? true
        : undefined;
    }, 'main back to the baseline after closing the second main');
    if (platform === 'macos') {
      const close = await waitForValue(async () => {
        const node = await visibleHostAxNode(desktop, host!, 'Close LingXia Showcase (WebView)')
          ?? await visibleHostAxNode(desktop, host!, '关闭 LingXia Showcase (WebView)');
        return node?.role === 'button' && node.enabled && inRightAside(host!, node.rect)
          ? node
          : undefined;
      }, 'Chat aside tab close button');
      await desktop.ax.invoke({ window: host.id, match: `id:${close.id}` });
      await waitForValue(async () => (
        containsSurface(await app.surfaceLayout(), 'lingxia-showcase-web') ? undefined : true
      ), 'Chat aside removed by its tab close');
      await waitForValue(async () => {
        const row = (await t.automation.lxapps.list()).find((candidate) => (
          candidate.appId === 'lingxia-showcase-web'
        ));
        return !row || row.status !== 'opened' ? true : undefined;
      }, 'Chat session closed by its tab close');
      await waitForValue(async () => (
        await visibleChatInputAxNode(desktop, host!) ? undefined : true
      ), 'Chat page gone with its aside');
      await expectMainUnchanged('after the aside tab close');

      await app.logic.eval({ timeout: 20_000 }, async ({ lx }) => {
        await lx.control.workspace.open({ app: 'lingxia-showcase-web', page: 'chat' }, { placement: 'aside', edge: 'end' }).opened;
      });
      const reopened = await waitForChatInput(desktop, host, 'Chat input after reopening the aside');
      expect(inRightAside(host, reopened.rect)).toBeTruthy();
      await pushFeedback('after reopen');
      await chat.logic.eval({ timeout: 20_000 }, async ({ lx }) => {
        await lx.nav.back();
      });
      await expectChatBackInAside('navigateBack after reopen');
    }
  } catch (error) {
    await attachDesktopFailure(t, 'aside-nav', desktop, host);
    throw error;
  } finally {
    await opened?.logic.eval({ timeout: 15_000 }, async ({ lx }, key) => {
      const handle = lx.nav.surface(key) as { close(): Promise<void> } | null;
      if (handle) await handle.close();
    }, floatKey).catch(() => undefined);
    await closeChatSurface(t, app).catch(() => undefined);
    if (host) await restoreHostBounds(desktop, host.id, originalBounds).catch(() => undefined);
  }
});

const macosHostSkip = targetPlatform === 'macos' && !selectedGate ? undefined : 'macOS only; not in a gate run';

/** The Chat aside slot of `layout`, if Chat is open as an aside. */
function chatAsideSlot(layout: SurfaceLayoutSnapshot): SurfaceLayoutAsideSlot | undefined {
  return layout.asideSlots.find((candidate) => candidate.children.includes('lingxia-showcase-web'));
}

/** The frames pages lie in, from the left: a WebView page's web area, or a GPU page's scrolling root. */
// A web view's own scroll area shares its web area's frame; the sidebar's are narrower. Chat's
// scroll area may carry no name, so it can be among them.
async function pageAreas(
  desktop: DesktopDriver,
  host: DesktopWindowInfo,
): Promise<DesktopAxNode[]> {
  const nodes = await desktop.ax.query({ window: host.id, match: '', all: true })
    .catch(() => [] as DesktopAxNode[]);
  const webAreas = nodes.filter((node) => node.role === 'webarea');
  const sameFrame = (a: DesktopAxNode, b: DesktopAxNode) => (
    a.rect.x === b.rect.x && a.rect.y === b.rect.y && a.rect.w === b.rect.w && a.rect.h === b.rect.h
  );
  return nodes
    .filter((node) => (
      (node.role === 'webarea' || (
        node.role === 'scrollarea'
        && node.rect.w > nativeWindowExtent('macos', host, 300)
        && !webAreas.some((area) => sameFrame(area, node))
      ))
      && node.rect.w > 0
      && node.rect.h > 0
      && !/chat/i.test(node.name ?? '')
    ))
    .sort((a, b) => a.rect.x - b.rect.x);
}

/** A tab item of the showcase's sidebar group, by its label (expanded text or rail button). */
async function sidebarTabItem(
  desktop: DesktopDriver,
  host: DesktopWindowInfo,
  labels: string[],
): Promise<DesktopAxNode | undefined> {
  const maxX = host.bounds.x + nativeWindowExtent('macos', host, 240);
  for (const label of labels) {
    const textNodes = await desktop.ax.query({ window: host.id, match: `value:${label}`, all: true })
      .catch(() => [] as DesktopAxNode[]);
    const textItem = textNodes.find((node) => (
      node.role === 'statictext'
      && node.rect.w > 0
      && node.rect.x < maxX
    ));
    if (textItem) return textItem;

    // On narrow VM screens the sidebar folds into a rail whose tab icons carry the
    // label on their accessibility name rather than a visible statictext child.
    const railNodes = await desktop.ax.query({ window: host.id, match: `name:${label}`, all: true })
      .catch(() => [] as DesktopAxNode[]);
    const railItem = railNodes.find((node) => (
      node.role === 'button'
      && node.rect.w > 0
      && node.rect.x < maxX
    ));
    if (railItem) return railItem;
  }
  return undefined;
}

test('maximizes an aside over a main that keeps its frame and restores it on every intent', {
  skip: macosHostSkip,
  id: 'DESKTOP-ASIDE-MAXIMIZE-001',
  timeout: DESKTOP_CASE_MS,
  covers: ['lx.control.workspace.open'],
}, async (t) => {
  const app = await desktopApp(t);
  const desktop = t.automation.desktop;
  let host = await showcaseHost(desktop, 'macos');
  if (!host) throw new Error('visible LingXia host window was not found');
  const originalBounds = { ...host.bounds };
  try {
    await closeChatSurface(t, app);
    // Wide enough that the sidebar stays expanded beside the docked aside: it folds to
    // the rail below 820 pt of free width, and the sidebar tabs are what this drives.
    // The aside keeps the width a person last dragged it to, so take the whole work area.
    host = await resizeHostOnScreen(
      desktop,
      host,
      nativeWindowExtent('macos', host, 1_600),
      nativeWindowExtent('macos', host, 640),
    );
    await app.nav.go({ tab: 'home' });
    await app.logic.eval({ timeout: 20_000 }, async ({ lx }) => {
      await lx.control.workspace.open({ app: 'lingxia-showcase-web', page: 'chat' }, { placement: 'aside', edge: 'end' }).opened;
    });
    const docked = await waitForValue(async () => {
      const layout = await app.surfaceLayout();
      const slot = chatAsideSlot(layout);
      return layout.sizeClass === 'regular' && slot?.visible && !slot.overlay ? layout : undefined;
    }, 'docked right Chat aside');
    const chatInput = await waitForChatInput(desktop, host, 'Chat input in the aside');
    expect(inRightAside(host, chatInput.rect)).toBeTruthy();
    // On narrow VM screens the sidebar may have folded to its icon rail beside the
    // docked aside. Expand it before recording mainBefore so clicking a sidebar tab
    // later does not shift main's x/w by the sidebar width.
    await revealRailSidebar(
      desktop,
      'macos',
      host,
      () => sidebarTabItem(desktop, host!, ['接口', 'API']),
    );
    // Beside the docked aside the main is the left-most.
    const mainBefore = await waitForValue(
      async () => (await pageAreas(desktop, host!))[0],
      'main page web area beside the aside',
    );
    expect(mainBefore.rect.x + mainBefore.rect.w <= chatInput.rect.x).toBeTruthy();
    const slop = nativeWindowExtent('macos', host, 2);
    const sameFrame = (rect: { x: number; w: number }) => (
      Math.abs(rect.x - mainBefore.rect.x) <= slop && Math.abs(rect.w - mainBefore.rect.w) <= slop
    );
    // The main keeps the frame it has beside the docked aside: a maximize
    // covers it, nothing relays it out. Resizing a hidden tab's WKWebView in
    // the maximize animation left it painting black when it came back.
    // Looked for among all pages: a maximized aside fills its pane without the
    // hairline of a card, so it starts left of the main.
    const expectMainFrame = async (phase: string) => {
      let seen: DesktopAxNode['rect'][] = [];
      await waitForValue(async () => {
        seen = (await pageAreas(desktop, host!)).map((area) => area.rect);
        return seen.find(sameFrame);
      }, `main page in its frame (${phase})`).catch((error: unknown) => {
        throw new Error(`${String(error)}; it was ${JSON.stringify(mainBefore.rect)}, the pages are ${JSON.stringify(seen)}`);
      });
    };

    const maximize = async (phase: string) => {
      const button = await waitForValue(
        () => visibleSlotControl(desktop, host!, 'maximize'),
        `Maximize control (${phase})`,
      );
      await desktop.ax.invoke({ window: host!.id, match: `id:${button.id}` });
      await waitForValue(async () => {
        const slot = chatAsideSlot(await app.surfaceLayout());
        return slot?.maximized && slot.overlay ? true : undefined;
      }, `Chat aside maximized (${phase})`);
      // Chat covers the main area: its input now starts left of the middle.
      await waitForValue(async () => {
        const input = await visibleChatInputAxNode(desktop, host!);
        return input && input.rect.x < host!.bounds.x + host!.bounds.w / 2 ? input : undefined;
      }, `Chat over the main (${phase})`);
      await expectMainFrame(`maximized (${phase})`);
    };
    const expectRestored = async (phase: string) => {
      await waitForValue(async () => {
        const layout = await app.surfaceLayout();
        const slot = chatAsideSlot(layout);
        return slot?.visible && !slot.maximized && !slot.overlay
          && layout.activeMainId === docked.activeMainId
          ? true
          : undefined;
      }, `Chat aside back in its dock (${phase})`);
      const input = await waitForChatInput(desktop, host!, `Chat input after ${phase}`);
      expect(inRightAside(host!, input.rect)).toBeTruthy();
      await expectMainFrame(`after ${phase}`);
    };

    // A sidebar tab of the main is an intent to see main: the aside goes back
    // to its dock and the main switches to that tab. On narrow VM screens the
    // sidebar may have folded to its icon rail beside the docked aside, so
    // expand the rail if the tab label is not already visible.
    await maximize('sidebar tab');
    const apiTab = await revealRailSidebar(
      desktop,
      'macos',
      host!,
      () => sidebarTabItem(desktop, host!, ['接口', 'API']),
    );
    await desktop.window.focus({ window: host.id });
    await desktop.pointer.click({ at: [
      apiTab.rect.x + Math.round(apiTab.rect.w / 2),
      apiTab.rect.y + Math.round(apiTab.rect.h / 2),
    ] });
    await expectRestored('a sidebar tab click');
    await waitForValue(async () => (
      (await app.nav.current()).name === 'api' ? true : undefined
    ), 'main on the API tab');
    // The page the aside covered comes back with its full frame.
    const homeTab = await revealRailSidebar(
      desktop,
      'macos',
      host!,
      () => sidebarTabItem(desktop, host!, ['首页', 'Home']),
    );
    await desktop.window.focus({ window: host.id });
    await desktop.pointer.click({ at: [
      homeTab.rect.x + Math.round(homeTab.rect.w / 2),
      homeTab.rect.y + Math.round(homeTab.rect.h / 2),
    ] });
    await waitForValue(async () => {
      const current = await app.nav.current();
      return current.name === 'home' && current.ready ? true : undefined;
    }, 'main back on the Home tab');
    await expectMainFrame('Home tab again');

    // The same control restores.
    await maximize('control');
    const restore = await waitForValue(
      () => visibleSlotControl(desktop, host!, 'restore'),
      'Restore control',
    );
    await desktop.ax.invoke({ window: host.id, match: `id:${restore.id}` });
    await expectRestored('the Restore control');

    // Escape inside the aside leaves Maximize; it does not collapse.
    await maximize('Escape');
    // Focus the Chat page on its heading, not in a text field: a field may
    // consume Escape itself, and only an unconsumed Escape leaves Maximize.
    const heading = await waitForValue(
      async () => (await webPageText(desktop, host!, t.automation, 'chat', 'AI Chat'))?.node,
      'Chat heading to focus the aside',
    );
    await desktop.window.focus({ window: host.id });
    await desktop.pointer.click({ at: [
      heading.rect.x + Math.round(heading.rect.w / 2),
      heading.rect.y + Math.round(heading.rect.h / 2),
    ] });
    await desktop.key.press({ key: 'Escape' });
    await expectRestored('Escape');

    // Collapse leaves a restore handle at the edge; it brings the aside back
    // with its page.
    const collapse = await waitForValue(
      () => visibleSlotControl(desktop, host!, 'collapse'),
      'Collapse control',
    );
    await desktop.ax.invoke({ window: host.id, match: `id:${collapse.id}` });
    await waitForValue(async () => {
      const slot = chatAsideSlot(await app.surfaceLayout());
      return slot?.collapsed ? true : undefined;
    }, 'Chat aside collapsed');
    await waitForValue(async () => (
      await visibleChatInputAxNode(desktop, host!) ? undefined : true
    ), 'Chat page put away with its aside');
    const handle = await waitForValue(
      // Its label is localized ("Show …"); the slot's title and its place at the edge are not.
      async () => (await desktop.ax.query({
        window: host!.id, match: 'name:LingXia Showcase (WebView)', all: true,
      }).catch(() => [] as DesktopAxNode[])).find((node) => (
        node.role === 'button'
        && node.rect.w > 0
        && node.rect.x >= host!.bounds.x + host!.bounds.w - nativeWindowExtent('macos', host!, 40)
      )),
      'restore handle of the collapsed aside',
    );
    await desktop.ax.invoke({ window: host.id, match: `id:${handle.id}` });
    await expectRestored('the restore handle');
  } catch (error) {
    await attachDesktopFailure(t, 'aside-maximize', desktop, host);
    throw error;
  } finally {
    await closeChatSurface(t, app).catch(() => undefined);
    await app.nav.go({ tab: 'home' }).catch(() => undefined);
    if (host) await restoreHostBounds(desktop, host.id, originalBounds).catch(() => undefined);
  }
});

test('migrates one keyed workspace across aside edges and main exactly once', {
  skip: desktopSkip,
  id: 'DESKTOP-MIGRATE-001',
  timeout: DESKTOP_CASE_MS,
  covers: ['lx.nav.go', 'lx.control.workspace.get'],
}, async (t) => {
  const app = await desktopApp(t);
  const before = await app.surfaceLayout();
  const key = `automation-migrate-${Date.now()}-${Math.random().toString(36).slice(2)}`;
  const result = await app.logic.eval({ timeout: 45_000 }, async ({ lx }, key) => {
    const driver = lx.automation().lxapp();
    const snapshot = () => driver.surfaceLayout();
    const settle = () => new Promise<void>((resolve) => setTimeout(() => resolve(), 100));
    const visibility: { hide: VisibilityEvent[]; show: VisibilityEvent[] } = { hide: [], show: [] };
    const closed: CloseEvent[] = [];
    let surface;
    const off = [];
    let output;
    try {
      surface = lx.control.terminal.open( {
        key, placement: 'aside', edge: 'end',
      });
      await surface.opened;
      off.push(surface.visible.watch(((initial = true) => (shown: boolean) => { if (initial) { initial = false; return; } (shown ? visibility.show : visibility.hide).push({}); })()));
      void surface.closed.then((event) => closed.push(event));
      const aside = await snapshot();
      const main = lx.control.terminal.open( { key, placement: 'main' });
      await main.opened;
      const mainLayout = await snapshot();
      const roleAfterMain = main.placement;
      let hideError = '';
      try { await main.hide(); } catch (error) { hideError = String(error); }
      const afterRejectedHide = await snapshot();
      const docked = lx.control.terminal.open( {
        key, placement: 'aside', edge: 'bottom',
      });
      await docked.opened;
      const dockedLayout = await snapshot();
      const lookedUp = lx.control.workspace.get({ declared: 'terminal', key });
      await docked.hide();
      await docked.hide();
      const hiddenLayout = await snapshot();
      await docked.show();
      await docked.show();
      const shownLayout = await snapshot();
      await docked.close();
      await settle();
      const afterClose = await snapshot();
      const revisionAfterClose = afterClose.mainSwitcher.revision;
      await docked.close();
      await settle();
      const afterRepeatedClose = await snapshot();
      output = {
        id: Object.entries(aside.identities)
          .find(([, owner]) => owner.declaration === 'terminal' && owner.key === key)?.[0] ?? null,
        sameMainHandle: main === surface,
        sameAsideHandle: docked === surface,
        sameLookupHandle: lookedUp === surface,
        roleAfterMain,
        roleAfterDock: docked.placement,
        hideError,
        aliveAfterClose: docked.alive,
        visibleAfterClose: docked.visible.get(),
        aside,
        mainLayout,
        afterRejectedHide,
        dockedLayout,
        hiddenLayout,
        shownLayout,
        afterClose,
        afterRepeatedClose,
        revisionAfterClose,
        visibility: {
          hide: visibility.hide.map((event) => ({ ...event })),
          show: visibility.show.map((event) => ({ ...event })),
        },
        closed: closed.map((event) => ({ ...event })),
      };
    } finally {
      for (const unsubscribe of off.splice(0)) unsubscribe();
      if (surface?.alive) await surface.close();
    }
    return { ...output!, afterCleanup: await snapshot() };
  }, key) as {
    id: string;
    sameMainHandle: boolean;
    sameAsideHandle: boolean;
    sameLookupHandle: boolean;
    roleAfterMain: string;
    roleAfterDock: string;
    hideError: string;
    aliveAfterClose: boolean;
    visibleAfterClose: boolean;
    aside: SurfaceLayoutSnapshot;
    mainLayout: SurfaceLayoutSnapshot;
    afterRejectedHide: SurfaceLayoutSnapshot;
    dockedLayout: SurfaceLayoutSnapshot;
    hiddenLayout: SurfaceLayoutSnapshot;
    shownLayout: SurfaceLayoutSnapshot;
    afterClose: SurfaceLayoutSnapshot;
    afterRepeatedClose: SurfaceLayoutSnapshot;
    afterCleanup: SurfaceLayoutSnapshot;
    revisionAfterClose: number;
    visibility: { hide: VisibilityEvent[]; show: VisibilityEvent[] };
    closed: CloseEvent[];
  };

  expect(result.sameMainHandle).toBeTruthy();
  expect(result.sameAsideHandle).toBeTruthy();
  expect(result.sameLookupHandle).toBeTruthy();
  expect(result.aside.mains.includes(result.id)).toBeFalsy();
  expect(result.aside.asides.some((surface) => (
    surface.id === result.id && surface.edge === 'end'
  ))).toBeTruthy();
  expect(nativeSlot(result.aside)?.edge).toBe('end');
  expect(nativeSlot(result.aside)?.activeChild).toBe(result.id);
  expect(result.mainLayout.mains.includes(result.id)).toBeTruthy();
  expect(result.mainLayout.asides.some((surface) => surface.id === result.id)).toBeFalsy();
  expect(result.mainLayout.asideSlots.some((slot) => slot.children.includes(result.id))).toBeFalsy();
  expect(result.mainLayout.activeMainId).toBe(result.id);
  expect(result.mainLayout.mainSwitcher.activeSurfaceId).toBe(result.id);
  const mainItem = result.mainLayout.mainSwitcher.items.find((item) => (
    item.surfaceId === result.id
  ));
  expect(mainItem?.active).toBeTruthy();
  expect(mainItem?.root).toBeFalsy();
  expect(mainItem?.closable).toBeTruthy();
  expect(mainItem?.target).toEqual({ kind: 'native', capability: 'terminal' });
  expect(result.roleAfterMain).toBe('main');
  expect(result.hideError).toContain('main surface cannot be hidden');
  expect(result.afterRejectedHide.mainSwitcher.revision)
    .toBe(result.mainLayout.mainSwitcher.revision);
  expect(topology(result.afterRejectedHide)).toEqual(topology(result.mainLayout));
  expect(result.dockedLayout.mains.includes(result.id)).toBeFalsy();
  expect(result.dockedLayout.asides.some((surface) => (
    surface.id === result.id && surface.edge === 'bottom'
  ))).toBeTruthy();
  expect(nativeSlot(result.dockedLayout)?.edge).toBe('bottom');
  expect(nativeSlot(result.dockedLayout)?.activeChild).toBe(result.id);
  expect(result.roleAfterDock).toBe('aside');
  expect(result.hiddenLayout.asides.some((surface) => surface.id === result.id)).toBeFalsy();
  expect(nativeSlot(result.hiddenLayout)?.children.includes(result.id)).toBeTruthy();
  expect(result.shownLayout.asides.some((surface) => surface.id === result.id)).toBeTruthy();
  // hide() twice hides once; the close of the shown terminal hides it again.
  expect(result.visibility.hide).toEqual([{}, {}]);
  expect(result.visibility.show).toEqual([{}]);
  expect(result.closed).toEqual([{ reason: 'api' }]);
  expect(result.aliveAfterClose).toBeFalsy();
  expect(result.visibleAfterClose).toBeFalsy();
  expect(containsSurface(result.afterClose, result.id)).toBeFalsy();
  expect(result.afterRepeatedClose.mainSwitcher.revision).toBe(result.revisionAfterClose);
  expect(topology(result.afterRepeatedClose)).toEqual(topology(result.afterClose));
  expect(result.aside.mainSwitcher.revision).toBeLessThan(result.mainLayout.mainSwitcher.revision);
  expect(result.mainLayout.mainSwitcher.revision)
    .toBeLessThan(result.dockedLayout.mainSwitcher.revision);
  expect(topology(result.afterCleanup)).toEqual(topology(before));
});

test('switches, deduplicates concurrent opens, and leaves no ghost rows', {
  skip: desktopSkip,
  id: 'DESKTOP-SWITCH-001',
  timeout: DESKTOP_CASE_MS,
  covers: ['lx.nav.go'],
}, async (t) => {
  const app = await desktopApp(t);
  const before = await app.surfaceLayout();
  const token = `automation-${Date.now()}-${Math.random().toString(36).slice(2)}`;
  const keys = {
    first: `${token}-first`,
    second: `${token}-second`,
    concurrent: `${token}-concurrent`,
  };
  const result = await app.logic.eval({ timeout: 60_000 }, async ({ lx }, keys) => {
    const driver = lx.automation().lxapp();
    const snapshot = () => driver.surfaceLayout();
    const settle = () => new Promise<void>((resolve) => setTimeout(() => resolve(), 100));
    const waitFor = async (predicate: () => boolean, label: string) => {
      const deadline = Date.now() + 5_000;
      while (Date.now() < deadline) {
        if (predicate()) return;
        await new Promise<void>((resolve) => setTimeout(() => resolve(), 20));
      }
      throw new Error(label + ' was not observed');
    };
    const events: {
      firstHide: VisibilityEvent[];
      firstShow: VisibilityEvent[];
      secondHide: VisibilityEvent[];
      concurrentClose: CloseEvent[];
    } = { firstHide: [], firstShow: [], secondHide: [], concurrentClose: [] };
    const opened = [];
    const off = [];
    let output;
    try {
      const baseline = await snapshot();
      const first = lx.control.terminal.open( {
        key: '  ' + keys.first + '  ', placement: 'main',
      });
      await first.opened;
      opened.push(first);
      off.push(first.visible.watch(((initial = true) => (shown: boolean) => { if (initial) { initial = false; return; } (shown ? events.firstShow : events.firstHide).push({}); })()));
      const afterFirst = await snapshot();

      const second = lx.control.terminal.open( {
        key: keys.second, placement: 'main',
      });
      await second.opened;
      opened.push(second);
      off.push(second.visible.watch(((initial = true) => (shown: boolean) => { if (initial) { initial = false; return; } if (!shown) events.secondHide.push({}); })()));
      await waitFor(() => events.firstHide.length === 1, 'first hide after second open');
      const afterSecond = await snapshot();

      const reopened = lx.control.terminal.open( {
        key: keys.first, placement: 'main',
      });
      await reopened.opened;
      opened.push(reopened);
      await waitFor(
        () => events.firstShow.length === 1 && events.secondHide.length === 1,
        'paired show/hide after reopening first',
      );
      const afterReopen = await snapshot();

      const concurrentFirst = lx.control.terminal.open( { key: keys.concurrent, placement: 'main' });
      const concurrentSecond = lx.control.terminal.open( { key: keys.concurrent, placement: 'main' });
      await Promise.all([concurrentFirst.opened, concurrentSecond.opened]);
      opened.push(concurrentFirst, concurrentSecond);
      void concurrentFirst.closed.then((event) => events.concurrentClose.push(event));
      await waitFor(() => events.firstHide.length === 2, 'first hide after concurrent open');
      const afterConcurrent = await snapshot();

      await concurrentFirst.close();
      await waitFor(() => events.concurrentClose.length === 1, 'concurrent close');
      await settle();
      const afterClose = await snapshot();
      await concurrentSecond.close();
      await settle();
      const afterRepeatedClose = await snapshot();

      const idOf = (layout: typeof baseline, key: string) => Object.entries(layout.identities)
        .find(([, owner]) => owner.declaration === 'terminal' && owner.key === key)?.[0] ?? '';
      const ids = {
        first: idOf(afterFirst, keys.first),
        second: idOf(afterSecond, keys.second),
        concurrent: idOf(afterConcurrent, keys.concurrent),
      };
      output = {
        baseline,
        ids,
        firstState: { realized: first.placement, alive: first.alive },
        distinctIds: ids.first !== ids.second && ids.second !== ids.concurrent,
        reopenedSameId: idOf(afterReopen, keys.first) === ids.first,
        reopenedSameHandle: reopened === first,
        concurrentSameHandle: concurrentFirst === concurrentSecond,
        concurrentAliveAfterClose: concurrentFirst.alive,
        concurrentVisibleAfterClose: concurrentFirst.visible.get(),
        afterFirst,
        afterSecond,
        afterReopen,
        afterConcurrent,
        afterClose,
        afterRepeatedClose,
        events: {
          firstHide: events.firstHide.map((event) => ({ ...event })),
          firstShow: events.firstShow.map((event) => ({ ...event })),
          secondHide: events.secondHide.map((event) => ({ ...event })),
          concurrentClose: events.concurrentClose.map((event) => ({ ...event })),
        },
      };
    } finally {
      for (const unsubscribe of off.splice(0)) unsubscribe();
      for (const surface of [...new Set(opened)].reverse()) {
        if (surface.alive) await surface.close();
      }
    }
    return { ...output!, afterCleanup: await snapshot() };
  }, keys) as {
    baseline: SurfaceLayoutSnapshot;
    ids: { first: string; second: string; concurrent: string };
    firstState: { realized: string; alive: boolean };
    distinctIds: boolean;
    reopenedSameId: boolean;
    reopenedSameHandle: boolean;
    concurrentSameHandle: boolean;
    concurrentAliveAfterClose: boolean;
    concurrentVisibleAfterClose: boolean;
    afterFirst: SurfaceLayoutSnapshot;
    afterSecond: SurfaceLayoutSnapshot;
    afterReopen: SurfaceLayoutSnapshot;
    afterConcurrent: SurfaceLayoutSnapshot;
    afterClose: SurfaceLayoutSnapshot;
    afterRepeatedClose: SurfaceLayoutSnapshot;
    afterCleanup: SurfaceLayoutSnapshot;
    events: {
      firstHide: VisibilityEvent[];
      firstShow: VisibilityEvent[];
      secondHide: VisibilityEvent[];
      concurrentClose: CloseEvent[];
    };
  };

  const baselineIds = switcherIds(result.baseline);
  expect(topology(result.baseline)).toEqual(topology(before));
  expect(result.firstState).toEqual({ realized: 'main', alive: true });
  expect(result.distinctIds).toBeTruthy();
  expect(result.reopenedSameId).toBeTruthy();
  expect(result.reopenedSameHandle).toBeTruthy();
  expect(result.concurrentSameHandle).toBeTruthy();
  expect(switcherIds(result.afterFirst)).toEqual([...baselineIds, result.ids.first]);
  expect(result.afterFirst.activeMainId).toBe(result.ids.first);
  expect(switcherIds(result.afterSecond)).toEqual([
    ...baselineIds, result.ids.first, result.ids.second,
  ]);
  expect(result.afterSecond.activeMainId).toBe(result.ids.second);
  expect(result.afterSecond.mainSwitcher.items.find((item) => (
    item.surfaceId === result.ids.first
  ))?.active).toBeFalsy();
  expect(switcherIds(result.afterReopen)).toEqual([
    ...baselineIds, result.ids.first, result.ids.second,
  ]);
  expect(result.afterReopen.activeMainId).toBe(result.ids.first);
  expect(switcherIds(result.afterConcurrent)).toEqual([
    ...baselineIds, result.ids.first, result.ids.second, result.ids.concurrent,
  ]);
  expect(result.afterConcurrent.mainSwitcher.items.filter((item) => (
    item.surfaceId === result.ids.concurrent
  )).length).toBe(1);
  expect(result.afterConcurrent.activeMainId).toBe(result.ids.concurrent);
  expect(switcherIds(result.afterClose)).toEqual([
    ...baselineIds, result.ids.first, result.ids.second,
  ]);
  expect(result.afterClose.activeMainId).toBe(result.ids.second);
  expect(result.concurrentAliveAfterClose).toBeFalsy();
  expect(result.concurrentVisibleAfterClose).toBeFalsy();
  expect(result.afterRepeatedClose.mainSwitcher.revision)
    .toBe(result.afterClose.mainSwitcher.revision);
  expect(topology(result.afterRepeatedClose)).toEqual(topology(result.afterClose));
  expect(result.events.firstHide).toEqual([{}, {}]);
  expect(result.events.firstShow).toEqual([{}]);
  expect(result.events.secondHide).toEqual([{}]);
  expect(result.events.concurrentClose).toEqual([{ reason: 'api' }]);
  expect(topology(result.afterCleanup)).toEqual(topology(before));
});

// ---------------------------------------------------------------------------
// Browser asides on every edge, beside a maximized or collapsed lxapp aside.
//
// A Windows build of this branch opened a bottom-edge URL aside that never
// appeared: its WebView was awaited for ever, the surface record stayed, and
// the main's App onHide/onShow fired. These cases open a URL aside on each
// edge, prove it is on screen, close it through the browser driver, and
// watch the main's lifecycle counters while a browser aside opens next to a
// docked, maximized and collapsed Chat aside.
// ---------------------------------------------------------------------------

type BrowserAsideEdge = 'bottom' | 'top' | 'start' | 'end';
const BROWSER_ASIDE_EDGES: BrowserAsideEdge[] = ['bottom', 'top', 'start', 'end'];

interface ShowcaseLifecycleCounts {
  shows: number;
  hides: number;
  pageShows: number;
  pageHides: number;
}

function surfaceFileUrl(nativeDir: string, relative: string): string {
  const forward = nativeDir.replace(/\\/g, '/');
  const absolute = forward.startsWith('/') ? forward : `/${forward}`;
  return `file://${encodeURI(`${absolute}/${relative}`)}`;
}

function browserAsideSlot(layout: SurfaceLayoutSnapshot): SurfaceLayoutAsideSlot | undefined {
  return layout.asideSlots.find((slot) => slot.kind === 'panel');
}

function layoutHoldsSurface(layout: SurfaceLayoutSnapshot, id: string): boolean {
  return layout.asides.some((aside) => aside.id === id)
    || layout.asideSlots.some((slot) => slot.children.includes(id));
}

/** Whether `rect` sits where an aside docked at `edge` belongs in `host`. */
function rectOnEdge(
  host: DesktopWindowInfo,
  rect: { x: number; y: number; w: number; h: number },
  edge: BrowserAsideEdge,
): boolean {
  const centerX = rect.x + rect.w / 2;
  const centerY = rect.y + rect.h / 2;
  const midX = host.bounds.x + host.bounds.w / 2;
  const midY = host.bounds.y + host.bounds.h / 2;
  switch (edge) {
    case 'bottom': return centerY > midY;
    case 'top': return centerY < midY;
    // The run's languages write left to right.
    case 'start': return centerX < midX;
    case 'end': return centerX > midX;
  }
}

function rectInside(host: DesktopWindowInfo, rect: { x: number; y: number; w: number; h: number }): boolean {
  const slop = CHAT_INPUT_AX_SLOP_PX;
  return rect.w > 0 && rect.h > 0
    && rect.x >= host.bounds.x - slop
    && rect.y >= host.bounds.y - slop
    && rect.x + rect.w <= host.bounds.x + host.bounds.w + slop
    && rect.y + rect.h <= host.bounds.y + host.bounds.h + slop;
}

/**
 * The on-screen frame of the browser aside showing the fixture page `key`.
 * macOS exposes the page's heading through accessibility; Windows exposes
 * each shown WebView2 controller as a visible `msedgewebview2` window, and
 * the aside is the one on `edge` that is not the main's (largest) WebView.
 */
/** What the last look for a browser aside's page found, for its failure. */
let asideObservation = '';

async function visibleBrowserAsideFrame(
  platform: string,
  desktop: DesktopDriver,
  host: DesktopWindowInfo,
  key: string,
  edge: BrowserAsideEdge,
): Promise<{ x: number; y: number; w: number; h: number } | undefined> {
  // The tab's page says whether its web view shows it, and at what size.
  const browser = current?.automation.browser;
  if (!browser) throw new Error('no running case to read the browser through');
  const tab = (await browser.tabs().catch(() => [] as Awaited<ReturnType<typeof browser.tabs>>))
    .find((candidate) => (candidate.currentUrl ?? '').includes(key));
  if (!tab) {
    asideObservation = `no tab for ${key}`;
    return undefined;
  }
  const page = await browser.eval<string>({
    tab: tab.tabId,
    js: 'JSON.stringify({ visible: document.visibilityState === "visible", width: innerWidth, height: innerHeight })',
  }).then((json) => JSON.parse(json) as { visible: boolean; width: number; height: number })
    .catch(() => undefined);
  asideObservation = `page ${JSON.stringify(page)}`;
  if (!page?.visible) return undefined;
  if (platform === 'windows') {
    // Windows: the WebView2 window of the page's size, in CSS or physical pixels; the main
    // beside it may be a GPU page with no window.
    const fits = (physical: number, css: number) => (
      Math.abs(physical - css) <= 2 || Math.abs(physical - css * host.scale) <= 2
    );
    const views = (await desktop.windows().catch(() => [] as readonly DesktopWindowInfo[]))
      .filter((window) => (
        window.visible
        && window.process.toLocaleLowerCase() === 'msedgewebview2'
        && windowContainsRect(host, window.bounds)
      ));
    asideObservation += `; webviews ${JSON.stringify(views.map((window) => window.bounds))}`;
    const view = views.find((window) => fits(window.bounds.w, page.width) && fits(window.bounds.h, page.height));
    return view && rectOnEdge(host, view.bounds, edge) ? view.bounds : undefined;
  }
  // macOS: its web view's native frame says where; the page's own text is web content AX
  // reaches only with the grant.
  const origin = await webViewOrigin(desktop, host, page);
  if (!origin) return undefined;
  const rect = { x: origin.x, y: origin.y, w: page.width, h: page.height };
  return rectInside(host, rect) && rectOnEdge(host, rect, edge) ? rect : undefined;
}

function windowContainsRect(
  host: DesktopWindowInfo,
  rect: { x: number; y: number; w: number; h: number },
): boolean {
  const tolerance = 8;
  return rect.w > 0 && rect.h > 0
    && rect.x >= host.bounds.x - tolerance
    && rect.y >= host.bounds.y - tolerance
    && rect.x + rect.w <= host.bounds.x + host.bounds.w + tolerance
    && rect.y + rect.h <= host.bounds.y + host.bounds.h + tolerance;
}

async function lifecycleCounts(app: TestApp): Promise<ShowcaseLifecycleCounts> {
  return app.logic.eval(() => {
    const lifecycle = (globalThis as unknown as {
      showcaseAppState?: { lifecycle: ShowcaseLifecycleCounts };
    }).showcaseAppState?.lifecycle;
    return {
      shows: lifecycle?.shows ?? 0,
      hides: lifecycle?.hides ?? 0,
      pageShows: lifecycle?.pageShows ?? 0,
      pageHides: lifecycle?.pageHides ?? 0,
    };
  });
}

/** Write the fixture page a URL aside loads; returns its file URL. */
async function writeBrowserAsideFixture(app: TestApp, namespace: string, key: string): Promise<string> {
  const relative = `${namespace}/${key}.html`;
  await app.logic.eval(async ({ lx }, namespace, relative, key) => {
    await lx.fs.mkdir('lx://userdata/' + namespace, { recursive: true });
    await lx.fs.write('lx://userdata/' + relative, '<!doctype html><html><head><meta charset="utf-8"><title>' + key + '</title></head>'
      + '<body style="margin:0"><h1 data-fixture-page="' + key + '" style="font-size:16px">' + key + '</h1></body></html>', { overwrite: true });
  }, namespace, relative, key);
  return surfaceFileUrl((await app.info()).dataDir, relative);
}

interface OpenedBrowserAside {
  id: string;
  realized: string;
  alive: boolean;
}

async function openBrowserAside(
  app: TestApp,
  url: string,
  key: string,
  edge: BrowserAsideEdge,
): Promise<OpenedBrowserAside> {
  const childrenOf = (layout: SurfaceLayoutSnapshot) => layout.asideSlots.flatMap((slot) => slot.children);
  const before = new Set(childrenOf(await app.surfaceLayout()));
  const opened = await app.logic.eval({ timeout: 20_000 }, async ({ lx }, url, key, edge) => {
    const tab = lx.nav.open({ url }, { placement: 'aside', edge, key });
    await tab.opened;
    return { realized: String(tab.placement), alive: tab.alive };
  }, url, key, edge);
  // Handles carry no runtime id; the new aside child is this tab.
  const id = await waitForValue(async () => (
    childrenOf(await app.surfaceLayout()).find((child) => !before.has(child))
  ), `browser aside ${key} in the layout`);
  return { id, ...opened };
}

async function closeNewBrowserTabs(browser: BrowserDriver, before: Set<string>): Promise<void> {
  for (const tab of (await browser.tabs().catch(() => [])).filter((tab) => !before.has(tab.tabId))) {
    await browser.close({ tab: tab.tabId }).catch(() => undefined);
  }
}

test('docks a URL aside on every edge, shows it, and closes it from the browser driver', {
  skip: desktopSkip,
  id: 'DESKTOP-BROWSER-ASIDE-EDGES-001',
  timeout: DESKTOP_CASE_MS,
  pageHealth: { frameGap: false },
  covers: ['lx.nav.go', 'BrowserDriver.tabs', 'BrowserDriver.close'],
}, async (t) => {
  const app = await desktopApp(t);
  const platform = await runtimePlatform(app);
  const desktop = t.automation.desktop;
  const browser = t.automation.browser;
  let host = await showcaseHost(desktop, platform);
  if (!host) throw new Error('visible LingXia host window was not found');
  const originalBounds = { ...host.bounds };
  const namespace = `aside-edges-${Date.now().toString(36)}`;
  const tabsBefore = new Set((await browser.tabs().catch(() => [])).map((tab) => tab.tabId));
  try {
    await closeChatSurface(t, app);
    host = await resizeHostOnScreen(
      desktop,
      host,
      nativeWindowExtent(platform, host, 1_000),
      nativeWindowExtent(platform, host, 640),
    );
    await app.nav.go({ tab: 'home' });

    for (const edge of BROWSER_ASIDE_EDGES) {
      const key = `${namespace}-${edge}`;
      const url = await writeBrowserAsideFixture(app, namespace, key);
      const opened = await openBrowserAside(app, url, key, edge);
      expect({ edge, realized: opened.realized, alive: opened.alive })
        .toEqual({ edge, realized: 'aside', alive: true });

      // The core docks it on the requested edge ...
      await waitForValue(async () => {
        const layout = await app.surfaceLayout();
        const slot = browserAsideSlot(layout);
        return slot?.visible && !slot.overlay && slot.edge === edge && slot.children.includes(opened.id)
          ? layout
          : undefined;
      }, `browser aside docked on the ${edge} edge`);
      // ... and the skin shows it there: a page on screen with a frame on
      // that edge of the host, not a surface the layout only claims.
      const frame = await waitForValue(
        () => visibleBrowserAsideFrame(platform, desktop, host!, key, edge),
        `browser aside page on screen (${edge})`,
      ).catch((error: Error) => {
        throw new Error(`${error.message}; last seen: ${asideObservation}`);
      });
      expect({ edge, onEdge: rectOnEdge(host, frame, edge) }).toEqual({ edge, onEdge: true });
      // The browser knows the tab, so `browser close` can reach it.
      const tab = await waitForValue(async () => (
        (await browser.tabs()).find((candidate) => (
          !tabsBefore.has(candidate.tabId)
          && (candidate.currentUrl ?? '').includes(key)
        ))
      ), `browser tab for the ${edge} aside`);

      await browser.close({ tab: tab.tabId });
      await waitForValue(async () => (
        layoutHoldsSurface(await app.surfaceLayout(), opened.id) ? undefined : true
      ), `browser aside gone from the layout (${edge})`);
      await waitForValue(async () => (
        (await visibleBrowserAsideFrame(platform, desktop, host!, key, edge)) ? undefined : true
      ), `browser aside gone from the screen (${edge})`);
      const handle = await app.logic.eval(({ lx }, key) => {
        const held = lx.nav.surface(key);
        return { registered: held != null, alive: held?.alive ?? false };
      }, key);
      expect({ edge, ...handle }).toEqual({ edge, registered: false, alive: false });
    }
  } finally {
    await closeNewBrowserTabs(browser, tabsBefore);
    await app.logic.eval(async ({ lx }, namespace) => {
      await lx.fs.remove('lx://userdata/' + namespace, { recursive: true }).catch(() => undefined);
    }, namespace).catch(() => undefined);
    await resizeHostOnScreen(desktop, host, originalBounds.w, originalBounds.h).catch(() => undefined);
  }
});

test('opens a browser aside beside a docked, maximized and collapsed Chat aside without touching the main lifecycle', {
  skip: desktopSkip,
  id: 'DESKTOP-BROWSER-ASIDE-LIFECYCLE-001',
  timeout: DESKTOP_CASE_MS,
  pageHealth: { frameGap: false },
  covers: ['lx.control.workspace.open', 'BrowserDriver.close'],
}, async (t) => {
  const app = await desktopApp(t);
  const platform = await runtimePlatform(app);
  const desktop = t.automation.desktop;
  const browser = t.automation.browser;
  let host = await showcaseHost(desktop, platform);
  if (!host) throw new Error('visible LingXia host window was not found');
  const originalBounds = { ...host.bounds };
  const namespace = `aside-lifecycle-${Date.now().toString(36)}`;
  const tabsBefore = new Set((await browser.tabs().catch(() => [])).map((tab) => tab.tabId));
  try {
    await closeChatSurface(t, app);
    // Wide enough to dock Chat beside an expanded sidebar too: which one the window
    // starts with is the person's choice, and an aside that does not fit opens over the main.
    host = await resizeHostOnScreen(
      desktop,
      host,
      nativeWindowExtent(platform, host, 1_280),
      nativeWindowExtent(platform, host, 640),
    );
    await app.nav.go({ tab: 'home' });
    await waitForValue(async () => {
      const current = await app.nav.current();
      return current.name === 'home' && current.ready ? true : undefined;
    }, 'main on the Home page');
    await app.logic.eval({ timeout: 20_000 }, async ({ lx }) => {
      await lx.control.workspace.open({ app: 'lingxia-showcase-web', page: 'chat' }, { placement: 'aside', edge: 'end' }).opened;
    });
    await waitForValue(async () => {
      const slot = chatAsideSlot(await app.surfaceLayout());
      return slot?.visible && !slot.overlay ? true : undefined;
    }, 'docked Chat aside');

    // The driver binds to a running lxapp: Chat is only active once opened.
    const chat = t.automation.lxapp('lingxia-showcase-web');
    const chatPageHasFocus = async () => (await chat.page({ name: 'chat' }, { timeout: 30_000 }))
      .view.eval(({ document }) => (document as unknown as { hasFocus(): boolean }).hasFocus())
      .catch(() => false);
    // Home is a GPU page with no DOM focus to read: focus is back in the main once the
    // Chat page has let it go, the window's first responder having moved on.
    const mainPageHasFocus = async () => !(await chatPageHasFocus());

    // The slot controls are accessibility nodes of the host window on macOS.
    // The Windows shell draws its chrome itself and exposes no node for them,
    // so there the maximized and collapsed variants are not driven; the
    // docked variant still runs.
    // The slot controls by exact name. AX ids are child positions, and the panel strip
    // gains a tab as the browser aside joins, so an id read a moment earlier can name
    // another button: press by name, again until the layout shows it took.
    const control = async (names: string | readonly string[]) => {
      for (const name of typeof names === 'string' ? [names] : names) {
        const nodes = await desktop.ax.query({ window: host!.id, match: `name:${name}`, all: true })
          .catch(() => [] as DesktopAxNode[]);
        const node = nodes.find((candidate) => candidate.name === name && candidate.rect.w > 0);
        if (node) return node;
      }
      return undefined;
    };
    const press = async (name: string | readonly string[], took: () => Promise<true | undefined>, label: string) => {
      await waitForValue(async () => {
        if (await took()) return true;
        const node = await control(name);
        if (node) {
          await desktop.ax.invoke({ window: host!.id, match: `id:${node.id}` }).catch(() => undefined);
        }
        await new Promise<void>((resolve) => setTimeout(resolve, 500));
        return took();
      }, label);
    };
    const canDriveSlot = (await control(SLOT_CONTROL_NAMES.maximize)) != null;

    const openBeside = async (phase: string, edge: BrowserAsideEdge) => {
      const key = `${namespace}-${phase}`;
      const url = await writeBrowserAsideFixture(app, namespace, key);
      const before = await lifecycleCounts(app);
      const opened = await openBrowserAside(app, url, key, edge);
      expect({ phase, realized: opened.realized }).toEqual({ phase, realized: 'aside' });
      await waitForValue(async () => {
        const slot = browserAsideSlot(await app.surfaceLayout());
        return slot?.visible && slot.children.includes(opened.id) ? true : undefined;
      }, `browser aside docked (${phase})`);
      await waitForValue(
        () => visibleBrowserAsideFrame(platform, desktop, host!, key, edge),
        `browser aside page on screen (${phase})`,
      ).catch((error: Error) => {
        throw new Error(`${error.message}; last seen: ${asideObservation}`);
      });
      // Nothing happened to the main: no App onHide/onShow and no Home page
      // onHide/onShow, with the aside docked, maximized or collapsed.
      await new Promise<void>((resolve) => setTimeout(resolve, 500));
      const after = await lifecycleCounts(app);
      expect({ phase, ...after }).toEqual({ phase, ...before });
      const tab = await waitForValue(async () => (
        (await browser.tabs()).find((candidate) => (
          !tabsBefore.has(candidate.tabId) && (candidate.currentUrl ?? '').includes(key)
        ))
      ), `browser tab (${phase})`);
      await browser.close({ tab: tab.tabId });
      await waitForValue(async () => (
        layoutHoldsSurface(await app.surfaceLayout(), opened.id) ? undefined : true
      ), `browser aside closed (${phase})`);
      const settled = await lifecycleCounts(app);
      expect({ phase, ...settled }).toEqual({ phase, ...before });
    };

    await openBeside('docked', 'bottom');

    if (canDriveSlot) {
      // Maximize Chat; focus moves into its page.
      // Page focus needs the host to be the key window.
      host = await ensureHostForeground(desktop, host);
      // The browser tab joined Chat's panel and is its active tab: bring Chat to the front.
      await press('LingXia Showcase (WebView)', async () => {
        const slot = chatAsideSlot(await app.surfaceLayout());
        return slot?.activeChild === 'lingxia-showcase-web' ? true : undefined;
      }, 'Chat the active tab of the panel');
      await press(SLOT_CONTROL_NAMES.maximize, async () => {
        const slot = chatAsideSlot(await app.surfaceLayout());
        return slot?.maximized && slot.overlay ? true : undefined;
      }, 'Chat aside maximized');
      await waitForValue(async () => ((await chatPageHasFocus()) ? true : undefined), 'focus in the maximized Chat page');
      await openBeside('maximized', 'bottom');
      await waitForValue(async () => {
        const slot = chatAsideSlot(await app.surfaceLayout());
        return slot?.maximized ? true : undefined;
      }, 'Chat still maximized after the browser aside');
      await press(SLOT_CONTROL_NAMES.restore, async () => {
        const slot = chatAsideSlot(await app.surfaceLayout());
        return slot?.visible && !slot.maximized && !slot.overlay ? true : undefined;
      }, 'Chat aside restored');
      await waitForValue(async () => ((await mainPageHasFocus()) ? true : undefined), 'focus back in the main page');

      // Collapse the side panel. A browser tab opened now joins the same
      // panel, and content arriving in a collapsed slot brings it back
      // rather than landing out of sight; Chat stays alive as its other tab.
      await press(SLOT_CONTROL_NAMES.collapse, async () => {
        const slot = chatAsideSlot(await app.surfaceLayout());
        return slot?.collapsed ? true : undefined;
      }, 'Chat aside collapsed');
      await openBeside('collapsed', 'bottom');
      await waitForValue(async () => {
        const slot = chatAsideSlot(await app.surfaceLayout());
        return slot && !slot.collapsed && slot.children.includes('lingxia-showcase-web') ? true : undefined;
      }, 'side panel back, Chat still in it, after the browser tab arrived');
    }
  } finally {
    await closeNewBrowserTabs(browser, tabsBefore);
    await closeChatSurface(t, app).catch(() => undefined);
    await app.logic.eval(async ({ lx }, namespace) => {
      await lx.fs.remove('lx://userdata/' + namespace, { recursive: true }).catch(() => undefined);
    }, namespace).catch(() => undefined);
    await resizeHostOnScreen(desktop, host, originalBounds.w, originalBounds.h).catch(() => undefined);
  }
});

/** A point inside the sidebar, rail or expanded: an aside tab dropped here becomes a main. */
function sidebarDropPoint(platform: string, host: DesktopWindowInfo): [number, number] {
  return [
    host.bounds.x + nativeWindowExtent(platform, host, 28),
    host.bounds.y + Math.round(host.bounds.h / 2),
  ];
}

/** The visible WebView window docked in the right aside (Windows). */
async function windowsRightAsideWebView(
  desktop: DesktopDriver,
  host: DesktopWindowInfo,
): Promise<DesktopWindowInfo> {
  return waitForDesktopWindow(
    () => desktop.windows(),
    (windows) => visibleHostWebViews(host, windows).find((window) => (
      window.bounds.x > host.bounds.x + host.bounds.w * 0.5
    )),
    'right aside WebView',
  );
}

/**
 * The WebView window showing `anchor` (Windows). A main retired by the last
 * presentation keeps its window listed as visible for up to ~2s — the home
 * WebView, full-card with no navigation bar, sits over the anchor ahead of
 * the page that shows it. Wait until exactly one WebView covers the anchor
 * rather than take whichever the window list returns first.
 */
async function windowsWebViewShowing(
  desktop: DesktopDriver,
  host: DesktopWindowInfo,
  anchor: string,
): Promise<DesktopWindowInfo> {
  const node = await waitForValue(
    () => visibleHostAxNode(desktop, host, anchor),
    `"${anchor}" on screen`,
  );
  const [x, y] = regionCenter([node.rect.x, node.rect.y, node.rect.w, node.rect.h]);
  return waitForDesktopWindow(
    () => desktop.windows(),
    (windows) => {
      const covering = visibleHostWebViews(host, windows).filter((window) => (
        x >= window.bounds.x && x < window.bounds.x + window.bounds.w
        && y >= window.bounds.y && y < window.bounds.y + window.bounds.h
      ));
      return covering.length === 1 ? covering[0] : undefined;
    },
    `the only WebView showing "${anchor}"`,
  );
}

/**
 * Drag the first aside tab chip onto the sidebar. macOS finds the chip, titled
 * `title`, by AX. Windows paints the strip without UIA: its first chip sits in
 * the 38 DIP header above the aside WebView, past the 8 DIP padding, and past
 * a browser slot's back/forward/reload cluster.
 */
// Dragging an aside tab is OS drag-and-drop, which follows the hardware pointer: macOS
// takes it only as input posted to the system, and that needs the input grant.
async function skipWithoutSystemDrag(t: Fixture, desktop: DesktopDriver, platform: string): Promise<void> {
  if (platform === 'macos' && !(await desktop.doctor()).permissions.input) {
    t.skip('drag-and-drop needs input posted to the system, which macOS has not granted');
  }
}

async function dragAsideTabToSidebar(
  desktop: DesktopDriver,
  platform: string,
  host: DesktopWindowInfo,
  tab: { title: string; browser: boolean },
): Promise<void> {
  let from: [number, number];
  if (platform === 'windows') {
    const aside = await windowsRightAsideWebView(desktop, host);
    from = [
      aside.bounds.x + nativeWindowExtent(platform, host, tab.browser ? 130 : 30),
      aside.bounds.y - nativeWindowExtent(platform, host, 19),
    ];
  } else {
    const chip = await waitForValue(async () => {
      const node = await exactHostAxNode(desktop, host, 'button', tab.title);
      return node && inRightAside(host, node.rect) ? node : undefined;
    }, `aside tab "${tab.title}"`);
    from = regionCenter([chip.rect.x, chip.rect.y, chip.rect.w, chip.rect.h]);
  }
  await desktop.window.focus({ window: host.id });
  try {
    await desktop.pointer.drag({ from, to: sidebarDropPoint(platform, host) });
  } finally {
    // Windows page presses leave the hardware pointer in place. A drop on the rail
    // can otherwise hold a sidebar popup over later pages after the host is resized.
    if (platform === 'windows') await parkPointerOverContent(desktop, host).catch(() => undefined);
  }
}

/** Press the main navigation bar's Back button above the page showing `anchor`. */
async function pressMainBack(
  desktop: DesktopDriver,
  platform: string,
  host: DesktopWindowInfo,
  anchor: string,
): Promise<void> {
  if (platform === 'windows') {
    // The bar is painted above the main WebView; Back leads it, 8 DIP in.
    const main = await windowsWebViewShowing(desktop, host, anchor);
    await desktop.pointer.click({
      at: [
        main.bounds.x + nativeWindowExtent(platform, host, 8) + 20,
        main.bounds.y - nativeWindowExtent(platform, host, 12),
      ],
    });
    return;
  }
  const back = await waitForValue(async () => {
    const node = await exactHostAxNode(desktop, host, 'button', BACK_NAMES);
    return node && !inRightAside(host, node.rect) ? node : undefined;
  }, 'main navigation Back button');
  await desktop.ax.invoke({ window: host.id, match: `id:${back.id}` });
}

test('promotes a dragged lxapp aside to a main without reloading it', {
  skip: desktopSkip,
  id: 'DESKTOP-ASIDE-PROMOTE-001',
  timeout: DESKTOP_CASE_MS,
  covers: ['lx.nav.go', 'lx.control.workspace.open'],
}, async (t) => {
  const app = await desktopApp(t);
  const desktop = t.automation.desktop;
  const platform = await runtimePlatform(app);
  await skipWithoutSystemDrag(t, desktop, platform);
  let host = await showcaseHost(desktop, platform);
  if (!host) throw new Error('visible LingXia host window was not found');
  const originalBounds = { ...host.bounds };
  const draft = `promote-draft-${Date.now().toString(36)}`;
  try {
    await closeChatSurface(t, app);
    host = await resizeHostOnScreen(
      desktop,
      host,
      nativeWindowExtent(platform, host, 1_000),
      nativeWindowExtent(platform, host, 640),
    );
    await app.nav.go({ tab: 'home' });
    await app.logic.eval({ timeout: 20_000 }, async ({ lx }) => {
      await lx.control.workspace.open({ app: 'lingxia-showcase-web', page: 'chat' }, { placement: 'aside', edge: 'end' }).opened;
    });
    const before = await waitForValue(async () => {
      const layout = await app.surfaceLayout();
      return chatAsideSlot(layout)?.visible ? layout : undefined;
    }, 'docked right Chat aside');
    expect(switcherIds(before).includes('lingxia-showcase-web')).toBeFalsy();
    // A closed Chat stays alive, so an earlier run's draft may still hide the
    // "Message" placeholder the input is found by.
    const asideChat = await t.automation.lxapp('lingxia-showcase-web').page({ name: 'chat' });
    await asideChat.view.css('textarea[placeholder="Message..."]').fill('');
    const input = await waitForChatInput(desktop, host, 'Chat input in the aside');
    expect(inRightAside(host, input.rect)).toBeTruthy();

    // Unsent input is page state a reload would lose.
    await asideChat.view.css('textarea[placeholder="Message..."]').fill(draft);

    host = await ensureHostForeground(desktop, host);
    await dragAsideTabToSidebar(desktop, platform, host, { title: 'LingXia Showcase (WebView)', browser: false });

    const after = await waitForValue(async () => {
      const layout = await app.surfaceLayout();
      return layout.activeMainId === 'lingxia-showcase-web' ? layout : undefined;
    }, 'Chat promoted to the active main');
    expect({
      inSwitcher: switcherIds(after).includes('lingxia-showcase-web'),
      inAside: chatAsideSlot(after) !== undefined,
    }).toEqual({ inSwitcher: true, inAside: false });

    // The same page, moved: the draft survives and it now fills the main.
    const mainChat = await t.automation.lxapp('lingxia-showcase-web').page({ name: 'chat' });
    await expect(mainChat.view.css('textarea[placeholder="Message..."]'))
      .toHaveValue(draft, { timeout: 30_000 });
    // The draft replaces the "Message" placeholder AX matches the input by.
    await waitForValue(async () => {
      const node = current?.platform === 'macos'
        ? await visibleChatInputAxNode(desktop, host!)
        : await visibleHostAxNode(desktop, host!, draft);
      return node && !inRightAside(host!, node.rect) ? node : undefined;
    }, 'Chat input with its draft in the main area');

    // The main chrome now drives Chat: a pushed page pops with the main Back.
    const chat = t.automation.lxapp('lingxia-showcase-web');
    await chat.logic.eval({ timeout: 20_000 }, async ({ lx }) => {
      await lx.nav.go({ page: 'about' });
    });
    await waitForValue(async () => {
      const current = await chat.nav.current();
      return current.name === 'about' && current.ready ? current : undefined;
    }, 'Chat About page ready in the main');
    await pressMainBack(desktop, platform, host, 'Back returns to the chat');
    await waitForValue(async () => (
      (await chat.nav.current()).name === 'chat' ? true : undefined
    ), 'main Back popped Chat to its chat page');
    await expect(mainChat.view.css('textarea[placeholder="Message..."]'))
      .toHaveValue(draft, { timeout: 30_000 });

    // Closing the promoted main releases it from the main area; Chat can then
    // dock as an aside again. Whether the page outlives the close differs per
    // platform, so the draft goes first and the bare input is what returns.
    await mainChat.view.css('textarea[placeholder="Message..."]').fill('');
    await closeChatSurface(t, app);
    const closed = await app.surfaceLayout();
    expect({
      inSwitcher: switcherIds(closed).includes('lingxia-showcase-web'),
      activeMain: closed.activeMainId === 'lingxia-showcase-web',
    }).toEqual({ inSwitcher: false, activeMain: false });
    await app.logic.eval({ timeout: 20_000 }, async ({ lx }) => {
      await lx.control.workspace.open({ app: 'lingxia-showcase-web', page: 'chat' }, { placement: 'aside', edge: 'end' }).opened;
    });
    await waitForValue(async () => {
      const layout = await app.surfaceLayout();
      return chatAsideSlot(layout)?.visible && !switcherIds(layout).includes('lingxia-showcase-web')
        ? layout
        : undefined;
    }, 'Chat docked as an aside again');
    const docked = await waitForChatInput(desktop, host, 'Chat input back in the right aside');
    expect(inRightAside(host, docked.rect)).toBeTruthy();
  } catch (error) {
    await attachDesktopFailure(t, 'aside-promote', desktop, host);
    throw error;
  } finally {
    // Chat outlives its close; a kept draft would hide other specs' input.
    await t.automation.lxapp('lingxia-showcase-web').page({ name: 'chat' })
      .then((page) => page.view.css('textarea[placeholder="Message..."]').fill(''))
      .catch(() => undefined);
    await closeChatSurface(t, app).catch(() => undefined);
    await app.nav.go({ tab: 'home' }).catch(() => undefined);
    if (host) await restoreHostBounds(desktop, host.id, originalBounds).catch(() => undefined);
  }
});

/** What DESKTOP-OPENAPP-MOVE-001 keeps on Logic's `globalThis` between evals. */
interface OpenAppMoveGlobals {
  __openAppMoveProbe?: {
    handle: AppSurface;
    closes: string[];
    unsubscribe: () => void;
  };
}

interface OpenAppMoveOptions {
  placement: 'main' | 'aside';
  edge?: 'end';
  page?: string;
  query?: Record<string, string>;
}

interface MovedHandleState {
  same: boolean;
  /** `appInstance` and `lx.control.workspace.get({ declared })` of the declared Chat return that same object. */
  lookedUp: boolean;
  realized: string;
  visible: boolean;
  alive: boolean;
  closes: string[];
}

type ChatAsked = { page: string | null; params: Record<string, string> };

/** What Chat's `onOpen` heard last, as its `lxapp.ts` records it. */
async function chatAsked(t: Fixture): Promise<ChatAsked | null> {
  return t.automation.lxapp('lingxia-showcase-web').logic.eval(() => {
    const probe = (globalThis as unknown as {
      showcaseAppState?: { asked?: { page: string | null; params: Record<string, string> } };
    }).showcaseAppState;
    return probe?.asked ?? null;
  });
}

test('moves a live lxapp between aside and main through lx.control.workspace.open({ app })', {
  skip: desktopSkip,
  id: 'DESKTOP-OPENAPP-MOVE-001',
  timeout: DESKTOP_CASE_MS,
  covers: ['lx.control.workspace.get', 'lx.control.workspace.open', 'AppSurface.opened'],
}, async (t) => {
  const app = await desktopApp(t);
  await closeChatSurface(t, app);
  const before = await app.surfaceLayout();
  // The same call moves and reopens, so each step reports where the handle
  // it returned says the app is, and whether a close reached the first one.
  const move = (options: OpenAppMoveOptions) => app.logic.eval(
    { timeout: 20_000 },
    async ({ lx }, options): Promise<MovedHandleState> => {
      const probe = (globalThis as unknown as OpenAppMoveGlobals).__openAppMoveProbe;
      if (!probe) throw new Error('openApp move probe is not installed');
      const { page, query, ...surface } = options;
      const handle = lx.control.workspace.open(
        { app: 'lingxia-showcase-web', ...(page ? { page } : {}), ...(query ? { params: query } : {}) },
        surface,
      );
      await handle.opened;
      return {
        same: handle === probe.handle,
        lookedUp: lx.control.workspace.get({ app: 'lingxia-showcase-web' }) === handle
          && lx.control.workspace.get({ declared: 'lingxia-showcase-web' }) === handle,
        realized: handle.placement,
        visible: handle.visible.get(),
        alive: handle.alive,
        closes: [...probe.closes],
      };
    },
    options,
  );
  try {
    await app.logic.eval({ timeout: 20_000 }, async ({ lx }) => {
      const handle = lx.control.workspace.open({ app: 'lingxia-showcase-web', page: 'chat' }, { placement: 'aside', edge: 'end' });
      await handle.opened;
      const closes: string[] = [];
      let listening = true;
      void handle.closed.then((event) => { if (listening) closes.push(event.reason); });
      const unsubscribe = () => { listening = false; };
      (globalThis as unknown as OpenAppMoveGlobals).__openAppMoveProbe = { handle, closes, unsubscribe };
    });
    await waitForValue(async () => {
      const layout = await app.surfaceLayout();
      return chatAsideSlot(layout)?.visible ? layout : undefined;
    }, 'Chat docked as an aside');
    // Chat is declared in lingxia.yaml: its declaration and the app lookup
    // answer with the handle openApp returned.
    const identity = await app.logic.eval({ timeout: 20_000 }, async ({ lx }) => {
      const probe = (globalThis as unknown as OpenAppMoveGlobals).__openAppMoveProbe;
      if (!probe) throw new Error('openApp move probe is not installed');
      const declared = await lx.control.workspace.openDeclared('lingxia-showcase-web');
      return {
        appInstance: lx.control.workspace.get({ app: 'lingxia-showcase-web' }) === probe.handle,
        declared: lx.control.workspace.get({ declared: 'lingxia-showcase-web' }) === probe.handle,
        openDeclared: declared === probe.handle,
        kind: declared.kind,
      };
    });
    expect(identity).toEqual({ appInstance: true, declared: true, openDeclared: true, kind: 'app' });

    // A page Chat does not configure is refused before anything moves.
    const refused = await app.logic.eval({ timeout: 20_000 }, async ({ lx }) => {
      try {
        await lx.control.workspace.open({ app: 'lingxia-showcase-web', page: 'nowhere' as never }, { placement: 'main' }).opened;
        return 'resolved';
      } catch (error) {
        return (error as { code?: string }).code ?? String(error);
      }
    });
    expect(refused).toBe('E_NOT_FOUND');
    const afterRefused = await app.surfaceLayout();
    expect({
      inSwitcher: switcherIds(afterRefused).includes('lingxia-showcase-web'),
      asideVisible: chatAsideSlot(afterRefused)?.visible ?? false,
    }).toEqual({ inSwitcher: false, asideVisible: true });

    const toMain = await move({ placement: 'main', page: 'about', query: { step: 'main' } });
    expect(toMain).toEqual({
      same: true, lookedUp: true, realized: 'main', visible: true, alive: true, closes: [],
    });
    const mainLayout = await waitForValue(async () => {
      const layout = await app.surfaceLayout();
      return layout.activeMainId === 'lingxia-showcase-web' && !chatAsideSlot(layout) ? layout : undefined;
    }, 'Chat moved into the main');
    expect(switcherIds(mainLayout).includes('lingxia-showcase-web')).toBeTruthy();
    const askedInMain = await waitForValue(async () => {
      const asked = await chatAsked(t);
      return asked?.params.step === 'main' ? asked : undefined;
    }, 'Chat asked for a page as it moved into main');
    expect(askedInMain.page).toBe('about');
    await waitForValue(async () => {
      const { currentPage } = await t.automation.lxapp('lingxia-showcase-web').info();
      return currentPage?.startsWith('pages/about/') || undefined;
    }, 'Chat shows the page it was asked for');

    const toAside = await move({ placement: 'aside', edge: 'end', query: { step: 'aside' } });
    expect(toAside).toEqual({
      same: true, lookedUp: true, realized: 'aside', visible: true, alive: true, closes: [],
    });
    const asideLayout = await waitForValue(async () => {
      const layout = await app.surfaceLayout();
      return chatAsideSlot(layout)?.visible && !switcherIds(layout).includes('lingxia-showcase-web')
        ? layout
        : undefined;
    }, 'Chat moved back into the aside');
    expect(asideLayout.mains.includes('lingxia-showcase-web')).toBeFalsy();
    const askedInAside = await waitForValue(async () => {
      const asked = await chatAsked(t);
      return asked?.params.step === 'aside' ? asked : undefined;
    }, 'Chat asked for params as it moved into the aside');
    expect(askedInAside.page).toBe(null);
  } finally {
    await app.logic.eval(() => {
      const globals = globalThis as unknown as OpenAppMoveGlobals;
      globals.__openAppMoveProbe?.unsubscribe();
      delete globals.__openAppMoveProbe;
    }).catch(() => undefined);
    await closeChatSurface(t, app).catch(() => undefined);
  }
  const afterCleanup = await app.surfaceLayout();
  expect(topology(afterCleanup)).toEqual(topology(before));
});

test('moves a dragged URL aside tab into the main browser without reloading it', {
  skip: desktopSkip,
  id: 'DESKTOP-BROWSER-ASIDE-PROMOTE-001',
  timeout: DESKTOP_CASE_MS,
  covers: ['lx.nav.go', 'BrowserDriver.tabs', 'BrowserDriver.current'],
}, async (t) => {
  const app = await desktopApp(t);
  const desktop = t.automation.desktop;
  const browser = t.automation.browser;
  const platform = await runtimePlatform(app);
  await skipWithoutSystemDrag(t, desktop, platform);
  let host = await showcaseHost(desktop, platform);
  if (!host) throw new Error('visible LingXia host window was not found');
  const originalBounds = { ...host.bounds };
  const namespace = `aside-promote-${Date.now().toString(36)}`;
  const key = `${namespace}-page`;
  const tabsBefore = new Set((await browser.tabs().catch(() => [])).map((tab) => tab.tabId));
  try {
    await closeChatSurface(t, app);
    host = await resizeHostOnScreen(
      desktop,
      host,
      nativeWindowExtent(platform, host, 1_000),
      nativeWindowExtent(platform, host, 640),
    );
    await app.nav.go({ tab: 'home' });
    const url = await writeBrowserAsideFixture(app, namespace, key);
    const opened = await openBrowserAside(app, url, key, 'end');
    await waitForValue(async () => {
      const slot = browserAsideSlot(await app.surfaceLayout());
      return slot?.visible && slot.children.includes(opened.id) ? true : undefined;
    }, 'docked right browser aside');
    const tab = await waitForValue(async () => (
      (await browser.tabs()).find((candidate) => (
        !tabsBefore.has(candidate.tabId) && (candidate.currentUrl ?? '').includes(key)
      ))
    ), 'browser tab behind the aside');
    // Mark the loaded fixture document, not the blank one before it.
    await browser.wait({
      tab: tab.tabId,
      js: `document.readyState === 'complete' && !!document.querySelector('[data-fixture-page]')`,
      timeoutMs: 15_000,
    });
    await browser.eval({ tab: tab.tabId, js: `(globalThis.__asidePromoteProbe = '${key}')` });

    host = await ensureHostForeground(desktop, host);
    await dragAsideTabToSidebar(desktop, platform, host, { title: key, browser: true });

    await waitForValue(async () => (
      layoutHoldsSurface(await app.surfaceLayout(), opened.id) ? undefined : true
    ), 'URL aside gone from the layout');
    // The same tab, now the main browser's active tab, with its document intact.
    const current = await waitForValue(async () => {
      const candidate = await browser.current();
      return candidate?.tabId === tab.tabId ? candidate : undefined;
    }, 'promoted tab active in the main browser');
    expect((current.currentUrl ?? '').includes(key)).toBeTruthy();
    expect(await browser.eval({ tab: tab.tabId, js: 'globalThis.__asidePromoteProbe' })).toBe(key);
    // The Windows sidebar is painted without UIA nodes.
    if (platform === 'macos') {
      await waitForValue(
        () => sidebarTabItem(desktop, host!, [key]),
        'promoted tab listed in the sidebar',
      );
    }
    // The aside handle is gone; the page is the browser's now.
    const handle = await app.logic.eval(({ lx }, key) => {
      const held = lx.nav.surface(key);
      return { registered: held != null, alive: held?.alive ?? false };
    }, key);
    expect(handle).toEqual({ registered: false, alive: false });
  } catch (error) {
    await attachDesktopFailure(t, 'browser-aside-promote', desktop, host);
    throw error;
  } finally {
    await closeNewBrowserTabs(browser, tabsBefore);
    await app.logic.eval(async ({ lx }, namespace) => {
      await lx.fs.remove('lx://userdata/' + namespace, { recursive: true }).catch(() => undefined);
    }, namespace).catch(() => undefined);
    await app.nav.go({ tab: 'home' }).catch(() => undefined);
    if (host) await restoreHostBounds(desktop, host.id, originalBounds).catch(() => undefined);
  }
});

test('workspace list follows a panel through collapse, restoration and a move to main', {
  skip: desktopSkip,
  id: 'DESKTOP-WORKSPACE-PANEL-001', app: SHOWCASE_APP_ID,
  timeout: DESKTOP_CASE_MS,
  covers: ['lx.control.workspace.list', 'lx.control.workspace.collapse', 'lx.control.workspace.restore', 'lx.control.workspace.move'],
}, async t => {
  const app = await desktopApp(t);
  await closeChatSurface(t, app);
  const chat = 'lingxia-showcase-web';
  const original = (await app.surfaceLayout()).activeMainId;
  const listed = () => app.logic.eval(({ lx }, id) => lx.control.workspace.list()
    .filter(row => row.id === id).map(row => row.placement), chat);
  try {
    await app.logic.eval(async ({ lx }) => {
      await lx.control.workspace.open({ app: 'lingxia-showcase-web', page: 'chat' }, { placement: 'aside', edge: 'end' }).opened;
    });
    await waitForValue(async () => chatAsideSlot(await app.surfaceLayout())?.visible || undefined, 'Chat docked');
    await expect.poll(listed).toEqual(['aside']);
    const session = async () => (await t.automation.lxapps.list()).find(item => item.appId === chat)?.sessionId;
    const opened = await session();
    expect(opened).toBeDefined();
    await app.logic.eval(({ lx }) => lx.control.workspace.collapse('panel'));
    await waitForValue(async () => chatAsideSlot(await app.surfaceLayout())?.collapsed || undefined, 'Chat collapsed');
    await app.logic.eval(({ lx }) => lx.control.workspace.restore('panel'));
    await waitForValue(async () => chatAsideSlot(await app.surfaceLayout())?.visible || undefined, 'Chat restored');
    await app.logic.eval(({ lx }, id) => lx.control.workspace.move(id, { to: 'main' }), chat);
    await waitForValue(async () => {
      const layout = await app.surfaceLayout();
      return layout.activeMainId === chat && !chatAsideSlot(layout) ? layout : undefined;
    }, 'Chat moved to main');
    await expect.poll(listed).toEqual(['main']);
    expect(await session()).toBe(opened);
    await app.logic.eval(({ lx }, id) => lx.control.workspace.move(id, { to: 'aside' }), chat);
    await waitForValue(async () => chatAsideSlot(await app.surfaceLayout())?.visible || undefined, 'Chat moved back');
    await expect.poll(listed).toEqual(['aside']);
    expect(await session()).toBe(opened);
  } finally {
    await closeChatSurface(t, app);
    await expect.poll(async () => (await app.surfaceLayout()).activeMainId).toBe(original);
  }
});
