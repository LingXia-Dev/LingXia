import { definePage } from '@lingxia/logic';
import { scores } from '../../logic/scores';

export default definePage({
  follow: { best: scores.pick(s => s.pond) },
  actions: {
    /** A finished round: keeps `score` if it beats the best. */
    record({ score }: { score: number }) {
      if (Number.isInteger(score) && score > scores.get().pond) scores.update(d => { d.pond = score; });
    },
  },
});
