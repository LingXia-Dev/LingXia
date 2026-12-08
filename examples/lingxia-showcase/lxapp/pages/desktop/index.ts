import { definePage, lx, type PageSurface } from '@lingxia/logic';

const WINDOW_KEY = 'desktop-window';
const FLOAT_KEY = 'desktop-float';
const WEB_URL = 'https://cn.bing.com/';

export default definePage({
  data: {
    canWindow: false,
    canTab: false,
    /** What the opened page sent back with "Send then close", per placement. */
    windowMessage: '',
    floatMessage: '',
  },
  setup(page) {
    // A hidden page comes back as it was; a closed one opens anew under the same key.
    const openPage = async (key: string, placement: 'window' | 'float') => {
      const existing = lx.nav.surface(key);
      if (existing?.kind === 'page' && existing.alive) return existing.show();
      const params = { from: 'desktop' };
      const surface: PageSurface = placement === 'window'
        ? lx.nav.open({ page: 'surface', params }, {
            placement: 'window',
            chrome: lx.supports('surface.window.fullChrome') ? 'full' : 'system',
            key,
            size: { width: 480, height: 640 },
          })
        : lx.nav.open({ page: 'surface', params }, { placement: 'float', key, size: { width: '60%', height: '75%' } });
      surface.onMessage(payload => {
        const message = String((payload as { message?: unknown } | null)?.message ?? '');
        page.set(placement === 'window' ? { windowMessage: message } : { floatMessage: message });
      }, { signal: page.signal });
      await surface.opened;
    };
    return {
      onLoad() {
        page.set({ canWindow: lx.supports('surface.window'), canTab: lx.supports('surface.tab') });
      },
      actions: {
        openWindow: () => openPage(WINDOW_KEY, 'window'),
        openFloat: () => openPage(FLOAT_KEY, 'float'),
        openAside: () => lx.nav.go({ url: WEB_URL }, { placement: 'aside', edge: 'right' }),
        openShowcaseWeb: () => lx.control.workspace.open({ app: 'lingxia-showcase-web' }, { placement: 'aside', edge: 'right' }),
        openTab: () => lx.nav.go({ url: WEB_URL }, { placement: 'main' }),
        // The host declares the terminal for macOS and Windows, where this tab shows.
        openTerminal: () => lx.control.terminal.open(),
        // The product's scheme: every window, panel and aside follows it.
        switchAppearance: () => lx.control.preferences.appearance.set(lx.app.appearance.get() === 'dark' ? 'light' : 'dark'),
      },
    };
  },
});
