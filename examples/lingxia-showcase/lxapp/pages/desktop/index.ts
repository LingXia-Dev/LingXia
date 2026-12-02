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
    const offs: (() => void)[] = [];
    const stopListening = () => {
      for (const off of offs.splice(0)) off();
    };
    const run = async (open: () => Promise<unknown>) => {
      try {
        await open();
      } catch (error) {
        console.warn('[Desktop] open failed:', error);
        lx.ui.toast(lx.app.t('desktop.openFailed'));
      }
    };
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
      offs.push(surface.onMessage((payload) => {
        const message = (payload as { message?: unknown } | null)?.message;
        page.update(d => {
          if (placement === 'window') d.windowMessage = String(message ?? '');
          else d.floatMessage = String(message ?? '');
        });
      }));
      await surface.opened;
    };
    const actions = {
      openWindow: () => run(() => openPage(WINDOW_KEY, 'window')),
      openFloat: () => run(() => openPage(FLOAT_KEY, 'float')),
      openAside: () => run(() => lx.nav.go({ url: WEB_URL }, { placement: 'aside', edge: 'right' })),
      openShowcaseWeb: () => run(() => lx.nav.go({ app: 'lingxia-showcase-web' }, { placement: 'aside', edge: 'right' })),
      openTab: () => run(() => lx.nav.go({ url: WEB_URL }, { placement: 'main' })),
      // The host declares the terminal for macOS and Windows, where this tab shows.
      openTerminal: () => run(() => lx.host.terminal.open()),
      // The product's scheme: every window, panel and aside follows it.
      switchAppearance: () => run(() => lx.host.appearancePreference.set(lx.app.appearance.get() === 'dark' ? 'light' : 'dark')),
    };
    return {
      onLoad() {
        page.update(d => {
          d.canWindow = lx.supports('surface.window');
          d.canTab = lx.supports('surface.tab');
        });
      },
      onUnload: stopListening,
      actions,
    };
  },
});
