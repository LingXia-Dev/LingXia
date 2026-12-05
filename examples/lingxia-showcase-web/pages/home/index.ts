import { definePage, lx } from '@lingxia/logic';

export type DemoPage = 'video' | 'canvas' | 'chat' | 'channel' | 'bridge-repro' | 'pullToRefresh';

export default definePage({
  actions: {
    open({ page }: { page: DemoPage }) {
      lx.nav.go({ page });
    },
  },
});
