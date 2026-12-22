import { definePage } from '@lingxia/logic';
import { liveSeries } from '../../logic/live-series';
export default definePage({
  data: {},
  setup() {
    return {
      actions: { liveSeries },
    };
  },
});
