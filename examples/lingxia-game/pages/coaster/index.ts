import { definePage } from '@lingxia/logic';
import { scores } from '../../logic/scores';

export default definePage({
  actions: {
    /** A ride that reached the station again. */
    rode() {
      scores.update(d => { d.rides += 1; });
    },
  },
});
