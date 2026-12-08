import { definePage, lx } from '@lingxia/logic';

export type DemoPage = 'actions' | 'video' | 'canvas' | 'chat' | 'channel' | 'bridge-repro' | 'pull-to-refresh';

export default definePage({
  actions: {
    open({ page }: { page: DemoPage }) {
      lx.nav.go({ page });
    },
  },
});
