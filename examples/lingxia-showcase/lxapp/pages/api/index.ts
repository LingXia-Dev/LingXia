import { definePage, lx } from '@lingxia/logic';

const WEBSITE = 'https://www.deepseek.com/';

export default definePage({
  data: { loadCount: 0, webview: lx.supports('webview'), desktop: lx.host.info.formFactor === 'desktop' },
  setup: page => ({
    onLoad() {
      page.update(d => { d.loadCount += 1; });
    },
    actions: {
      openApp(target: { app: 'liuli-gallery' } | { app: 'jinshu-showcase' } | { app: 'huaping-showcase' } | { app: 'lingxia-game' }) {
        return lx.nav.go(target);
      },
      /** Showcase Web where the person picks: its own default opening, or its chat as a bottom sheet over this app (the main area where hosts have no sheets). */
      async openShowcaseWeb() {
        const choice = await lx.ui.actionSheet({
          items: [{ id: 'default', label: lx.app.t('api.openIn.default') }, { id: 'sheet', label: lx.app.t('api.openIn.sheet') }],
        });
        if (choice.status === 'canceled') return;
        if (choice.id === 'sheet') await lx.nav.open({ app: 'lingxia-showcase-web', page: 'chat' }, { placement: 'sheet' }).opened;
        else await lx.nav.go({ app: 'lingxia-showcase-web' });
      },
      async openWebsite() {
        if (!lx.supports('webview')) return lx.openExternal(WEBSITE);
        const choice = await lx.ui.actionSheet({
          items: [{ id: 'self', label: lx.app.t('api.openIn.self') }, { id: 'aside', label: lx.app.t('api.openIn.aside') }, { id: 'external', label: lx.app.t('api.openIn.external') }],
        });
        if (choice.status === 'canceled') return;
        if (choice.id === 'external') await lx.openExternal(WEBSITE);
        else if (choice.id === 'aside') await lx.nav.open({ url: WEBSITE }, { placement: 'aside' }).opened;
        else await lx.nav.go({ url: WEBSITE });
      },
      async exitApp() {
        const exit = await lx.ui.confirm(lx.app.t('api.exit'), { message: lx.app.t('api.exitConfirm'), tone: 'danger', confirmText: lx.app.t('api.exitAction'), cancelText: lx.app.t('common.cancel') });
        if (exit) await lx.control.exit();
      },
    },
  }),
});
