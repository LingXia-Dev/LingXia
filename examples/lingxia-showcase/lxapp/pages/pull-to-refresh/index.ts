import { definePage } from '@lingxia/logic';

export default definePage({
  data: {
    refreshCount: 0,
    lastRefreshTime: null as string | null,
    isRefreshing: false,
  },
  setup(page) {
    // The indicator stays until onRefresh settles; the finish button settles it, standing in for a fetch.
    let finishRefresh: (() => void) | undefined;
    return {
      onRefresh() {
        page.update(d => {
          d.isRefreshing = true;
          d.refreshCount += 1;
          d.lastRefreshTime = new Date().toLocaleTimeString();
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
        startRefresh() {
          void page.refresh();
        },
        stopRefresh() {
          finishRefresh?.();
        },
      },
    };
  },
});
