import { definePage } from '@lingxia/logic';
import { scores } from '../../logic/scores';
import { toGames } from '../../logic/nav';

export default definePage({
  follow: { best: scores.pick(s => s.pond) },
  actions: {
    /** Leaves the game for the list. */
    games: toGames,
    /** A finished round: keeps `score` if it beats the best. */
    record({ score }: { score: number }) {
      if (Number.isInteger(score) && score > scores.get().pond) scores.update(d => { d.pond = score; });
    },
  },
});
