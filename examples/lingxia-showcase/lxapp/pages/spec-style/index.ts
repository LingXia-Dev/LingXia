// For specs only: colours and font sizes that reach the page as data, so only the run time sees them.
import { definePage } from '@lingxia/logic';
export default definePage({
  data: { tint: '#0f0', broken: '#12', mix: 'color-mix(in oklab, accent 40%, surface)', em: '2em', font: 'italic small-caps 600 18px/1.5 ui-sans-serif' },
  setup() {
    return {};
  },
});
