import { definePage, lx } from '@lingxia/logic';

export default definePage({
  actions: {
    /** The shop is an lxapp of its own: scripts/sheet.sh builds it and puts it in the host. */
    async shop() {
      await lx.nav.open({ app: 'record-shop' }, { placement: 'sheet', size: { height: '60%' } }).opened;
    },
  },
});
