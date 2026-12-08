import { definePage } from '@lingxia/logic';

export default definePage({
  data: {
    heroPaused: false as boolean,
    pushedLiveHd: '' as string,
    pushedLiveSd: '' as string,
    pushedRec: '' as string,
    rotatedSameUrl: false as boolean,
  },
  setup(page) {
    const registerStreams = (token: string) => {
      const hd = page.videoStream({
        provider: 'showcase.camera',
        params: { channel: 1, quality: '720p', mode: 'live' },
        credentials: { token },
      });
      const sd = page.videoStream({
        provider: 'showcase.camera',
        params: { quality: '360p', channel: 1, mode: 'live' },
        credentials: { token },
      });
      const rec = page.videoStream({
        provider: 'showcase.camera.single',
        params: { clip: 'rec-1', quality: '360p', mode: 'recording' },
        credentials: { token },
      });
      return { hd, sd, rec };
    };

    return {
      onLoad() {
        try {
          const { hd, sd, rec } = registerStreams('token-v1');
          page.update(d => {
            d.pushedLiveHd = hd;
            d.pushedLiveSd = sd;
            d.pushedRec = rec;
          });
        } catch {
          // Host without showcase.camera leaves pushed stream URLs empty.
        }
      },
      actions: {
        // Logic drives the page's video state declaratively through page.data.
        pauseHero() {
          page.update(d => { d.heroPaused = true; });
        },
        playHero() {
          page.update(d => { d.heroPaused = false; });
        },
        rotatePushedToken(params: { token: string }) {
          const prevHd = page.data.pushedLiveHd;
          const rotatedHd = page.videoStream({
            provider: 'showcase.camera',
            // Reversed key order verifies canonical JSON deduplication.
            params: { mode: 'live', quality: '720p', channel: 1 },
            credentials: { token: params.token },
          });
          const same = prevHd !== '' && rotatedHd === prevHd;
          page.update(d => {
            d.rotatedSameUrl = same;
          });
          return { same, url: rotatedHd };
        },
      },
    };
  },
});
