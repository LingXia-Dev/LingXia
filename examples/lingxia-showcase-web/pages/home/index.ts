import { definePage, lx } from '@lingxia/logic';

export type DemoPage = 'video' | 'chat' | 'channel' | 'bridge-repro' | 'pullToRefresh';

export default definePage({
  actions: {
    async open({ page }: { page: DemoPage }) {
      await lx.nav.go({ page });
    },
  },
});
