// For specs only: a spec's `holdFirstState` holds this page's first state, so its View waits
// into the "taking longer to load" panel. Otherwise it opens normally.
import { definePage } from '@lingxia/logic';
export default definePage({
  data: { ready: true },
  setup() {
    return {
    };
  },
});
