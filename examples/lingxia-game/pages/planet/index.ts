import { definePage } from '@lingxia/logic';
import { scores } from '../../logic/scores';
import { toGames } from '../../logic/nav';

export default definePage({
  follow: { forest: scores.pick(s => s.forest ?? '') },
  actions: {
    games: toGames,
    save({ forest }: { forest: string }) {
      if (forest.length <= 8192) scores.update(d => { d.forest = forest; });
    },
  },
});
