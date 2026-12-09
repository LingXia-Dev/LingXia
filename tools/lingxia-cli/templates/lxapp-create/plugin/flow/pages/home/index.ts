import { definePage, lx, type } from '@lingxia/logic';

export interface FlowParams {
  prompt?: string;
}

export interface FlowResult {
  status: 'confirmed';
  /** What the user typed, or the prompt they confirmed. */
  message: string;
}

export default definePage({
  params: type<FlowParams>(),
  result: type<FlowResult>(),
  // The opener's words; the View words the page itself from i18n/.
  data: {
    prompt: '',
  },
  setup(page) {
    const actions = {
      async confirm(params?: { note?: string }) {
        const note = params?.note?.trim();
        await lx.plugin.close({
          status: 'confirmed',
          message: note || page.data.prompt,
        });
      },
      async cancel() {
        await lx.plugin.close();
      },
    };

    return {
      onLoad(params) {
        const prompt = params.prompt?.trim();
        if (prompt) {
          page.update(d => {
            d.prompt = prompt;
          });
        }
      },
      actions,
    };
  },
});
