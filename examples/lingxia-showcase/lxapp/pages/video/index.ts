import { definePage } from '@lingxia/logic';
export default definePage({
  data: {},
  setup(page) {
    const actions = {
      // Logic drives the page's player through the <video id> that shows it.
      async pauseHero() {
        await page.video('hero').pause();
      },
      async playHero() {
        await page.video('hero').play();
      },
      async qualityFromLogic(params: { quality: string }) {
        await page.video('quality').setQuality(params.quality);
      },
    };
    return {
      actions,
    };
  },
});
