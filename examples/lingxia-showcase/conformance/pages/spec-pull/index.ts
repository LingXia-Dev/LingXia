// For specs only: each refresh holds until the page's button finishes it.
import { definePage } from '@lingxia/logic';
export default definePage({
  data: { refreshCount: 0, isRefreshing: false },
  setup(page) {
    let finishRefresh: (() => void) | undefined;
    return {
      onRefresh() {
        page.update(d => {
          d.isRefreshing = true;
          d.refreshCount += 1;
        });
        return new Promise<void>(resolve => {
          finishRefresh = () => {
            finishRefresh = undefined;
            page.set({ isRefreshing: false });
            resolve();
          };
        });
      },
      actions: {
        finish() {
          finishRefresh?.();
        },
      },
    };
  },
});
