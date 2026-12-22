import { definePage } from '@lingxia/logic';
import { scores } from '../../logic/scores';
import { toGames } from '../../logic/nav';

export default definePage({
  follow: { best: scores.pick(s => s.photos ?? 0) },
  actions: {
    record({ points }: { points: number }) {
      if (Number.isInteger(points) && points <= 12 && points > (scores.get().photos ?? 0)) {
        scores.update(d => { d.photos = points; });
      }
    },
    /** Leaves the game for the list. */
    games: toGames,
    /** A ride that reached the station again. */
    rode() {
      scores.update(d => { d.rides += 1; });
    },
  },
});
