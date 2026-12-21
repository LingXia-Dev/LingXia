// For specs only: `toggle` takes the date field off the page and brings it back, as a pane
// switch would, while its picker may cover the page.
import { definePage } from '@lingxia/logic';
export default definePage({
  data: { shown: true },
  setup(page) {
    const actions = {
      toggle() {
        page.update(d => { d.shown = !d.shown; });
      },
    };
    return {
      actions,
    };
  },
});
