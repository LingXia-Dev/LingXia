import { definePlugin, lx } from '@lingxia/logic';

export default definePlugin({
  async greet(name: string): Promise<string> {
    return `Hello, ${name}! From {{APP_ID}}.`;
  },

  async openFlow() {
    return lx.plugin.open({ page: 'home' });
  },
});
