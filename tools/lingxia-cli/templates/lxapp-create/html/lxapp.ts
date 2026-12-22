import { defineApp } from '@lingxia/logic';

// LingXia asks the user to restart into a downloaded update; `lx.app.update.pending.watch` takes that over.
export default defineApp({
  onLaunch() {
    console.log('LingXia app launched');
  },
});
