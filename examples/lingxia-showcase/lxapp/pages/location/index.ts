import { definePage, lx } from '@lingxia/logic';

export default definePage({
  actions: {
    getLocation() {
      return lx.device.location({ signal: AbortSignal.timeout(10_000) });
    },
  },
});
