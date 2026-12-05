import { definePage, lx } from '@lingxia/logic';

export default definePage({
  setup: page => ({
    actions: {
      async goBack() {
        if (page.surface) await page.surface.close();
        else await lx.nav.back();
      },
      // A demo: what a real app would send to its backend is only acknowledged here.
      async submitFeedback(_feedback: { category: string; message: string; email: string }) {
        lx.ui.toast(lx.app.t('feedback.thanks'), { tone: 'success' });
        await page.surface?.close();
      },
    },
  }),
});
