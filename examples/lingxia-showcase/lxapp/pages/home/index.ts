import { definePage, lx, type AppearancePreference } from '@lingxia/logic';
import { appState, publicIp } from '../../logic/app';

export default definePage({
  data: {
    /** Who was greeted last, and when (ms); the View words it. */
    greetName: '',
    greetedAt: 0,
    greetCount: 0,
    imageUrl: 'https://cn.bing.com/th?id=OHR.BulgariaRocks_EN-US3184562282_UHD.jpg',
    appVersion: '',
  },
  // Showcase is its host's Control app, so it reads and sets the product-wide preferences;
  // the scheme and language it renders in arrive as `env.appearance` and `env.language`.
  follow: {
    publicIp,
    appearancePreference: lx.control.preferences.appearance,
    languagePreference: lx.control.preferences.language,
  },
  setup: page => ({
    onLoad() {
      const { version, channel } = lx.app.info;
      page.set({ appVersion: channel && channel !== 'release' ? `v${version} (${channel})` : `v${version}` });
    },
    onShow() {
      appState.lifecycle.pageShows++;
    },
    onHide() {
      appState.lifecycle.pageHides++;
    },
    actions: {
      setAppearance(preference: AppearancePreference) {
        return lx.control.preferences.appearance.set(preference);
      },
      setDisplayLanguage(preference: string) {
        return lx.control.preferences.language.set(preference);
      },
      openLiquidGlass() {
        return lx.nav.go({ tab: 'liquid-glass' });
      },
      async greet({ name }: { name: string }) {
        page.update(d => {
          d.greetName = name;
          d.greetedAt = Date.now();
          d.greetCount += 1;
        });
        // Settles once the View has the greeting, so the button's pending state covers the render.
        await page.flush();
      },
    },
  }),
});
