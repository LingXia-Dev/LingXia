import { definePage } from '@lingxia/logic';

export default definePage({
  data: { dipped: false },
  setup: page => ({
    actions: {
      // Reverses the fade 100 ms in, sooner than two taps can land.
      interrupt() {
        page.set({ dipped: true });
        page.after(100, () => page.set({ dipped: false }));
      },
    },
  }),
});
