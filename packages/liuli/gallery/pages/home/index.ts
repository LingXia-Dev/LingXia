import { publish, pushEntryWhenNarrow, rememberEntry, rememberedEntry, signIn, takeHandedOff } from '../../logic/pages';
import { definePage } from '@lingxia/logic';
import { audioNext, audioPause, audioPlay, audioPrevious, audioRate, audioRepeat, audioSeek, audioSkipTo, player } from '../../logic/audio';

export default definePage({
  data: { page: '' },
  follow: { audio: player.state },
  setup(thisPage) {
    let unwatch = undefined as (() => void) | undefined;
    let covered = false;
    const actions = {
      // The workspace's choice, kept so the layout that follows a resize or relaunch opens on it.
      async select({ page }: { page: string }) {
        thisPage.update(d => { d.page = page; });
        rememberEntry(page === 'home' ? '' : page);
      },
      async publish() {
        await publish();
      },
      async signIn() {
        await signIn();
      },
      audioPlay, audioPause, audioSeek, audioNext, audioPrevious, audioSkipTo, audioRate, audioRepeat,
    };
    return {
      // `home?page=stat` opens on that page; without one, on the entry the workspace last showed.
      async onLoad(query?: { page?: string }) {
        // A page named in the query wins over one a closing page handed off before this home opened.
        if (query?.page) takeHandedOff();
        const page = query?.page || (await rememberedEntry());
        if (page) thisPage.update(d => { d.page = page; });
        unwatch = pushEntryWhenNarrow(() => thisPage.data.page, thisPage.env, () => covered);
      },
      onShow() {
        covered = false;
        const page = takeHandedOff();
        if (page) thisPage.update(d => { d.page = page; });
      },
      onHide() {
        covered = true;
      },
      onUnload() {
        unwatch?.();
      },
      actions,
    };
  },
});
