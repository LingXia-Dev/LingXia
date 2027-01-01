import { definePage, lx } from '@lingxia/logic';

export default definePage({
  data: { webview: false },
  setup(page) {
    return {
      onLoad() {
        page.set({ webview: lx.supports('webview') });
      },
    };
  },
});
