import { definePage, type } from '@lingxia/logic';
import { liveSeries } from '../../shared/lib/live-series';
import { heldSnap, holdPage, holdPanel, type HeldChoice } from '../../shared/lib/held-snap';

export default definePage({
  // Specs show one group in place with `group`.
  params: type<{ group?: string; spec?: string; media?: string }>(),
  data: { group: '', spec: '', packagedMedia: false, dipped: false, held: heldSnap() },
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
        if (group) thisPage.set({ group });
        if (spec) thisPage.set({ spec, packagedMedia: media === 'packaged' });
      },
      actions,
    };
  },
});
