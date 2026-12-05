import { definePage, derive, lx, type AppearancePreference } from '@lingxia/logic';
import { appState, publicIp } from '../../shared/lib/app';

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
    appearancePreference: lx.host.appearancePreference,
    // As `string`: the View's read-only data type turns `'auto' | (string & {})` into an object.
    languagePreference: derive([lx.host.languagePreference], (preference): string => preference),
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
        return lx.host.appearancePreference.set(preference);
      },
      setDisplayLanguage(preference: string) {
        return lx.host.languagePreference.set(preference);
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
