import { definePage, lx, type } from '@lingxia/logic';
import { liveSeries } from '../../logic/live-series';
import { holdPage, holdPanel } from '../../logic/held-snap';
import { heldSnap, type HeldChoice } from '../../shared/held-snap';

export default definePage({
  // Specs show one group in place with `group`.
  params: type<{ group?: string; spec?: string; media?: string }>(),
  data: { webview: false, group: '', spec: '', packagedMedia: false, dipped: false, held: heldSnap() },
  setup(thisPage) {
    const actions = {
      holdPage: (choice: HeldChoice) => holdPage(thisPage, choice),
      holdPanel: (choice: HeldChoice) => holdPanel(thisPage, choice),
      liveSeries,
      interrupt() {
        thisPage.update(d => { d.dipped = true; });
        thisPage.after(100, () => thisPage.set({ dipped: false }));
      },
    };
    return {
      onLoad({ group, spec, media }) {
        const webview = lx.supports('webview');
        thisPage.set({ webview, group: group === 'web' && !webview ? '' : group ?? '' });
        if (spec) thisPage.set({ spec, packagedMedia: media === 'packaged' });
      },
      actions,
    };
  },
});
