// Generated from the doc file by scripts/generate.mjs; do not edit.
import { definePage } from '@lingxia/logic';
import { publish, returnToWorkspaceWhenWide, signIn } from '../../shared/pages';

export default definePage({
  setup(thisPage) {
    let unwatch: (() => void) | undefined;
    return {
      onLoad() {
        unwatch = returnToWorkspaceWhenWide("conversation-scroll-button", thisPage.env);
      },
      onUnload() {
        unwatch?.();
      },
      actions: {
        publish,
        signIn,
      },
    };
  },
});
