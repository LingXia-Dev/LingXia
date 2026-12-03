import { definePage } from '@lingxia/logic';
import { liveSeries } from '../../shared/lib/live-series';
export default definePage({
  data: {},
  setup() {
    return {
      actions: { liveSeries },
    };
  },
});
