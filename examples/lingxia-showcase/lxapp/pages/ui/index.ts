import {
  definePage,
  type,
  lx,
  type ActionSheetResult,
  type NavigationBarPatch,
  type SurfaceSizeValue,
  type PageSurface,
  type SurfaceEdge,
  type SurfaceFloatPosition,
  type TabBarItemPatch,
  type TabName,
  type ToastHandle,
  type ToastOptions,
} from '@lingxia/logic';

type Demo = 'navigation' | 'toast' | 'actionsheet' | 'modal' | 'navbar' | 'tabbar' | 'appearance';
type ToastStyle = NonNullable<ToastOptions['tone']> | 'loading';
type ToastPosition = NonNullable<ToastOptions['position']>;
type Preference = 'auto' | 'light' | 'dark';

/** What the View sends when it asks for a demo surface. */
export interface DemoSurfaceConfig {
  verb: 'float' | 'window' | 'lxapp' | 'aside';
  edge: SurfaceEdge;
  position: SurfaceFloatPosition;
  /** Window decoration; only a window reads it. */
  chrome: 'system' | 'full';
  width?: SurfaceSizeValue;
  height?: SurfaceSizeValue;
}

/** The status line under the surface demo, worded by the View. */
type SurfaceStatus =
  | { kind: 'idle' | 'notSupported' }
  | { kind: 'opened'; surface: string; placement: string }
  | { kind: 'shown' | 'hidden' }
  | { kind: 'closed'; reason: string }
  | { kind: 'message'; text: string; closed?: string };

const DEMOS: readonly string[] = ['navigation', 'toast', 'actionsheet', 'modal', 'navbar', 'tabbar', 'appearance'];
const DEMO_PAGE_SURFACE_KEY = 'surface-demo-page';
const ASIDE_URLS = ['https://www.deepseek.com/', 'https://cn.bing.com/', 'https://opensource.adobe.com/'];
const TOAST_STYLES = { default: 'ui.toast.default', success: 'ui.toast.success', danger: 'ui.toast.danger', loading: 'ui.toast.loading' } as const satisfies Record<ToastStyle, string>;
const TOAST_POSITIONS = { top: 'ui.toast.top', center: 'ui.toast.center', bottom: 'ui.toast.bottom' } as const satisfies Record<ToastPosition, string>;
const NAV_TITLES = {
  navigation: 'ui.navTitle.navigation',
  toast: 'ui.navTitle.toast',
  actionsheet: 'ui.navTitle.actionsheet',
  modal: 'ui.navTitle.modal',
  navbar: 'ui.navTitle.navbar',
  tabbar: 'ui.navTitle.tabbar',
  appearance: 'ui.navTitle.appearance',
} as const satisfies Record<Demo, string>;
/** A title typed into the navbar demo, or a demo's title as a key the View words. */
type NavTitle = string | { message: (typeof NAV_TITLES)[Demo] };
type ToastWord = (typeof TOAST_STYLES)[ToastStyle] | (typeof TOAST_POSITIONS)[ToastPosition];
const LAST_INSTANCE_TAG_KEY = 'lifecycle:lastInstanceTag';
const MAX_EVENTS = 8;

// Module scope: evaluated once per app session and shared by every live instance of this route.
let moduleCounter = 0;

export default definePage({
  params: type<{ type?: string }>(),
  data: {
    webview: lx.supports('webview'),
    currentType: 'navigation' as Demo,
    navTitle: null as NavTitle | null,
    instanceTag: '',
    previousInstanceTag: '',
    logicCounter: 0,
    moduleCounter: 0,
    events: [] as string[],
    modalResult: null as { status: 'ok' | 'canceled' } | null,
    actionSheetResult: null as ActionSheetResult | null,
    toastStyle: 'success' as ToastStyle,
    toastPosition: 'center' as ToastPosition,
    surfaceDemo: { status: { kind: 'idle' } as SurfaceStatus, active: false, visible: false },
    appearance: { preference: 'auto' as Preference, resolved: 'light' },
  },
  setup(page) {
    // The toast the hide button dismisses, and which aside tab opens next.
    let lastToast: ToastHandle | undefined;
    let asideTab = 0;
    // Observers of the current demo surface; a new surface replaces them.
    let surfaceWatch: AbortController | undefined;

    // The log lives in `data`, so it only shows this instance's events.
    function record(event: string) {
      const stamp = new Date().toLocaleTimeString();
      page.update(d => { d.events = [...d.events, `${stamp}  ${event}`].slice(-MAX_EVENTS); });
    }
    function syncAppearance() {
      page.set({ appearance: { preference: lx.control.preferences.appearance.get() ?? 'auto', resolved: lx.app.appearance.get() } });
    }
    function setSurface(patch: Partial<typeof page.data.surfaceDemo>) {
      page.update(d => { d.surfaceDemo = { ...d.surfaceDemo, ...patch }; });
    }
    function observe(surface: PageSurface) {
      surfaceWatch?.abort();
      surfaceWatch = new AbortController();
      const { signal } = surfaceWatch;
      surface.onMessage(payload => {
        const message = payload && typeof payload === 'object' ? (payload as { message?: unknown }).message || payload : payload;
        setSurface({ status: { kind: 'message', text: typeof message === 'string' ? message : JSON.stringify(message) } });
      }, { signal });
      // Opener-side and page-side toggles both arrive here, so the controls follow a surface that hides itself.
      let first = true;
      surface.visible.watch(visible => {
        // The current value comes first; only a change is news.
        if (first) return void (first = false);
        setSurface({ visible, status: { kind: visible ? 'shown' : 'hidden' } });
      }, { signal });
      void surface.closed.then(event => {
        if (signal.aborted) return;
        const status = page.data.surfaceDemo.status;
        setSurface({
          active: false,
          visible: false,
          status: status.kind === 'message' ? { ...status, closed: event.reason } : { kind: 'closed', reason: event.reason },
        });
      });
    }
    // A key is an identity, not a slot: reopening under a live key would orphan the old surface.
    async function releaseDemoSurface() {
      const existing = lx.nav.surface(DEMO_PAGE_SURFACE_KEY);
      if (!existing || !('close' in existing)) return;
      // A surface that is already closing is gone either way; open the new one regardless.
      await existing.close().catch(() => {});
    }
    const demo = {
      async open(cfg: DemoSurfaceConfig) {
        const size = { width: cfg.width, height: cfg.height };
        if (cfg.verb === 'lxapp') {
          const app = lx.control.workspace.open({ app: 'lingxia-showcase-web' }, { placement: 'aside', edge: cfg.edge });
          await app.opened;
          return app;
        }
        // Each click opens the next url as another tab of the one browser aside.
        if (cfg.verb === 'aside') {
          const tab = lx.nav.open({ url: ASIDE_URLS[asideTab++ % ASIDE_URLS.length] }, { placement: 'aside', edge: cfg.edge, size });
          await tab.opened;
          return tab;
        }
        await releaseDemoSurface();
        if (cfg.verb === 'window') {
          const chrome = cfg.chrome === 'full' && lx.supports('nav.window.fullChrome') ? 'full' : 'system';
          const window = lx.nav.open({ page: 'surface' }, { placement: 'window', chrome, key: DEMO_PAGE_SURFACE_KEY, size });
          await window.opened;
          return window;
        }
        const float = lx.nav.open({ page: 'surface' }, { placement: 'float', position: cfg.position, key: DEMO_PAGE_SURFACE_KEY, size });
        await float.opened;
        return float;
      },
    };
    async function pick<T extends string>(labels: Record<T, ToastWord>) {
      const items = Object.entries<ToastWord>(labels).map(([id, label]) => ({ id, label: lx.app.t(label) }));
      const result = await lx.ui.actionSheet({ items });
      return result.status === 'canceled' ? null : (result.id as T);
    }

    lx.app.appearance.watch(syncAppearance, { signal: page.signal });
    page.signal.addEventListener('abort', () => surfaceWatch?.abort());

    return {
      async onLoad({ type }) {
        const demo = typeof type === 'string' && DEMOS.includes(type) ? (type as Demo) : 'navigation';
        // A fresh tag per entry shows that leaving ends the instance; storage keeps the previous one.
        const tag = Math.random().toString(16).slice(2, 6).toUpperCase();
        page.set({ currentType: demo, navTitle: { message: NAV_TITLES[demo] }, instanceTag: tag, moduleCounter });
        syncAppearance();
        record('onLoad');
        const previous = await lx.storage.get(LAST_INSTANCE_TAG_KEY);
        page.set({ previousInstanceTag: typeof previous === 'string' ? previous : '—' });
        await lx.storage.set(LAST_INSTANCE_TAG_KEY, tag);
      },
      onReady() { record('onReady'); },
      onShow() {
        syncAppearance();
        record('onShow');
      },
      onHide() { record('onHide'); },
      onUnload() { record('onUnload'); },
      actions: {
        bumpLogicCounter() {
          page.update(d => { d.logicCounter += 1; });
        },
        bumpModuleCounter() {
          moduleCounter += 1;
          page.set({ moduleCounter });
        },
        async setAppearance(preference: Preference) {
          await lx.control.preferences.appearance.set(preference);
          syncAppearance();
        },
        // Push this page again: each entry is its own instance, up to the stack cap.
        goToNavigationDemo() {
          return lx.nav.go({ page: 'ui', params: { type: 'navigation' } });
        },
        toast({ message, durationMs, modal }: { message: string; durationMs: number; modal: boolean }) {
          const style = page.data.toastStyle;
          lastToast = lx.ui.toast(message || 'Hello Toast!', {
            ...(style === 'loading' ? { loading: true } : { tone: style }),
            durationMs,
            position: page.data.toastPosition,
            modal,
          });
        },
        dismissToast() {
          lastToast?.dismiss();
        },
        async selectToastStyle() {
          const style = await pick(TOAST_STYLES);
          if (style) page.set({ toastStyle: style });
        },
        async selectToastPosition() {
          const position = await pick(TOAST_POSITIONS);
          if (position) page.set({ toastPosition: position });
        },
        // Mixed-language options show that the native sheet lays out both scripts.
        async actionSheet() {
          page.set({ actionSheetResult: null });
          const items = ['View Details', '查看日志', 'Send Email', '删除'];
          const result = await lx.ui.actionSheet({ items: items.map((label, index) => ({ id: String(index), label })) });
          page.set({ actionSheetResult: result });
          if (result.status === 'canceled') lx.ui.toast(lx.app.t('ui.dismissed'));
          else lx.ui.toast(`Selected: ${items[Number(result.id)]}`, { tone: 'success' });
        },
        async dialog({ title, message: asked, hasCancel, cancelText, confirmText }: { title: string; message: string; hasCancel: boolean; cancelText: string; confirmText: string }) {
          const message = asked || lx.app.t('ui.modalContent');
          const confirm = confirmText || lx.app.t('common.ok');
          const confirmed = hasCancel
            ? await lx.ui.confirm(title, { message, confirmText: confirm, cancelText: cancelText || lx.app.t('common.cancel') })
            : (await lx.ui.alert(title, { message, confirmText: confirm }), true);
          page.set({ modalResult: { status: confirmed ? 'ok' : 'canceled' } });
        },
        clearDialogResult() {
          page.set({ modalResult: null });
        },
        async openSurfaceDemo(cfg: DemoSurfaceConfig) {
          // A window is a property of the host build, so ask before trying.
          if (cfg.verb === 'window' && !lx.supports('nav.window')) {
            setSurface({ status: { kind: 'notSupported' }, active: false, visible: false });
            lx.ui.toast(lx.app.t('ui.notSupported'));
            return;
          }
          setSurface({ status: { kind: 'idle' } });
          const surface = await demo.open(cfg);
          // Aside tabs accumulate; only a single float or window drives the show/hide/close controls.
          const single = cfg.verb === 'float' || cfg.verb === 'window';
          setSurface({ status: { kind: 'opened', surface: surface.kind, placement: surface.placement }, active: single, visible: single });
          if (surface.kind === 'page') observe(surface);
        },
        // The demo only opens its own page under its key, so a live surface there is that page.
        async showActiveSurface() {
          const surface = lx.nav.surface(DEMO_PAGE_SURFACE_KEY);
          if (surface?.kind === 'page') await surface.show();
        },
        async hideActiveSurface() {
          const surface = lx.nav.surface(DEMO_PAGE_SURFACE_KEY);
          if (surface?.kind === 'page') await surface.hide();
        },
        async closeActiveSurface() {
          const surface = lx.nav.surface(DEMO_PAGE_SURFACE_KEY);
          if (surface?.kind === 'page') await surface.close();
        },
        // A GPU page's title is its View's `<page title>`, so it travels as page data.
        setPageTitle(title: string) {
          page.set({ navTitle: title });
        },
        setHomeButton(homeButton: NavigationBarPatch['homeButton']) {
          return page.navigationBar.update({ homeButton });
        },
        resetNavigationBar() {
          page.set({ navTitle: null });
          return page.navigationBar.update({ homeButton: 'auto' });
        },
        async setTabBarVisible(visible: boolean) {
          await lx.app.tabBar.update({ visibility: visible ? 'visible' : 'hidden' });
          lx.ui.toast(lx.app.t(visible ? 'ui.shown' : 'ui.hidden'), { tone: 'success', durationMs: 800 });
        },
        updateTabBarItem({ tab, patch }: { tab: TabName; patch: TabBarItemPatch }) {
          return lx.app.tabBar.update({ items: { [tab]: patch } });
        },
      },
    };
  },
});
