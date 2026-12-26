// For specs only: records what navigation tells this page (its first visibility, each change of
// `page.visible`, each `onLoad` and `onParams` with its params, each `onShow`), for the reuse and
// visibility checks. A spec that sets `globalThis.navOrder` also gets each entry there.
import { definePage } from '@lingxia/logic';

export default definePage({
  data: {
    firstVisible: null as boolean | null,
    visibleLog: [] as boolean[],
    log: [] as string[],
  },
  setup(page) {
    const firstVisible = page.visible.get();
    const visibleLog: boolean[] = [];
    let loaded = false;
    const hear = (entry: string) => {
      (globalThis as { navOrder?: string[] }).navOrder?.push(entry);
      page.update((d) => { d.log.push(entry); });
    };
    page.visible.watch((visible) => {
      visibleLog.push(visible);
      if (loaded) page.set({ visibleLog: [...visibleLog] });
    });
    return {
      onLoad(params) {
        loaded = true;
        hear(`load ${JSON.stringify(params)}`);
        page.set({ firstVisible, visibleLog: [...visibleLog] });
      },
      onParams(params) {
        hear(`params ${JSON.stringify(params)}`);
      },
      onShow() {
        hear('show');
      },
    };
  },
});
