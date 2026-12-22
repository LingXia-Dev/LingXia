import { definePage } from '@lingxia/logic';
import { holdPage, holdPanel } from '../../logic/held-snap';
import { heldSnap, type HeldChoice } from '../../shared/held-snap';

export default definePage({
  data: { held: heldSnap() },
  setup(page) {
    return {
      actions: {
        holdPage: (choice: HeldChoice) => holdPage(page, choice),
        holdPanel: (choice: HeldChoice) => holdPanel(page, choice),
      },
    };
  },
});
