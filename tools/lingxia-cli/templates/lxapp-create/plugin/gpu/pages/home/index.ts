import { definePage, lx } from '@lingxia/logic';

export default definePage({
  data: {
    prompt: 'Confirm from {{APP_DISPLAY_NAME}}',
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
      onLoad(params?: { prompt?: string }) {
        const prompt = params?.prompt?.trim();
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
