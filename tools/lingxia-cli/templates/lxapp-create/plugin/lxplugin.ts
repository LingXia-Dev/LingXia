import { definePlugin, lx } from '@lingxia/logic';
import type { FlowParams } from './pages/home/index';

export default definePlugin({
  async greet(name: string): Promise<string> {
    return `Hello, ${name}! From {{APP_ID}}.`;
  },

  async openFlow(params?: FlowParams) {
    return lx.plugin.open({
      page: 'home',
      params: {
        prompt: params?.prompt ?? 'Confirm from {{APP_DISPLAY_NAME}}',
      },
    });
  },
});
