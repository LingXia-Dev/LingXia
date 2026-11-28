import { definePlugin, lx } from '@lingxia/logic';

export interface FlowParams {
  prompt?: string;
}

export interface FlowResult {
  status: 'confirmed';
  message: string;
}

export default definePlugin({
  async greet(name: string): Promise<string> {
    return `Hello, ${name}! From {{APP_ID}}.`;
  },

  async openFlow(params?: FlowParams) {
    return lx.plugin.open<FlowResult>('home', {
      params: {
        prompt: params?.prompt ?? 'Confirm from {{APP_DISPLAY_NAME}}',
      },
    });
  },
});
