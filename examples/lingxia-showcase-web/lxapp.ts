import { defineApp, lx, type AppLifecycleEventArgs } from '@lingxia/logic';

const moreFeedbackByLanguage = {
  "en-US": "Feedback",
  "zh-CN": "反馈",
} as const;

function moreFeedbackLabel(tag: string): string {
  const language = tag.toLowerCase().startsWith("zh") ? "zh-CN" : "en-US";
  return moreFeedbackByLanguage[language];
}

function applyMoreActions(tag = lx.app.language.get()) {
  void lx.app.moreActions.replace([
    {
      icon: 'public/chat.png',
      label: moreFeedbackLabel(tag),
      onSelect: async () => {
        try {
          await lx.nav.open({ page: 'feedback' }, {
            placement: 'float',
            position: 'bottom',
            size: { width: '100%', height: '80%' },
            interaction: {
              closeButton: true,
              dismiss: 'none',
              modal: true,
            },
          }).opened;
        } catch (error) {
          console.warn('failed to open feedback surface', error);
        }
      },
    },
  ]).catch((error) => console.warn('more actions update failed', error));
}

/** What a reopen delivered, for the showcase desktop specs, which read `globalThis.showcaseAppState`. */
const probe = { lastShow: undefined as AppLifecycleEventArgs | undefined };
(globalThis as Record<string, unknown>).showcaseAppState = probe;

export default defineApp({
  onLaunch() {
    console.log('LingXia Showcase (WebView) launched');

    lx.app.language.watch((tag) => {
      applyMoreActions(tag);
    });

    lx.app.update.onError((failure) => {
      console.warn('Update failed', failure);
    });
  },

  onShow(options?: AppLifecycleEventArgs) {
    // Showcase desktop specs read what a reopen delivered.
    probe.lastShow = options;
    applyMoreActions();
  },
});
