import { definePage } from '@lingxia/logic';
import { scores } from '../../logic/scores';
import { toGames } from '../../logic/nav';

export default definePage({
  actions: {
    /** Leaves the game for the list. */
    games: toGames,
    /** A ride that reached the station again. */
    rode() {
      scores.update(d => { d.rides += 1; });
    },
  },
});
