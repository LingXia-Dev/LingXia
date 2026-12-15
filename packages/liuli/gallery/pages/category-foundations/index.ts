// Generated from the doc file by scripts/generate.mjs; do not edit.
import { definePage } from '@lingxia/logic';
import { audioNext, audioPause, audioPlay, audioPrevious, audioRate, audioRepeat, audioSeek, audioSkipTo, player } from '../../logic/audio';
import { publish, returnToWorkspaceWhenWide, signIn } from '../../logic/pages';

export default definePage({
  follow: { audio: player.state },
  setup(thisPage) {
    let unwatch: (() => void) | undefined;
    let covered = false;
    return {
      onLoad() {
        unwatch = returnToWorkspaceWhenWide("category-foundations", thisPage.env, () => covered);
      },
      onShow() {
        covered = false;
      },
      onHide() {
        covered = true;
      },
      onUnload() {
        unwatch?.();
      },
      actions: {
        publish,
        signIn,
        audioPlay, audioPause, audioSeek, audioNext, audioPrevious, audioSkipTo, audioRate, audioRepeat,
      },
    };
  },
});
