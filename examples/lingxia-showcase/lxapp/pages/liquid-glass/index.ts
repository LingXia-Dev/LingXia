import { definePage, lx } from '@lingxia/logic';

export default definePage({
  setup: () => ({
    actions: {
      async setAppearance(appearance: 'light' | 'dark') {
        await lx.control.preferences.appearance.set(appearance);
      },
    },
  }),
});
