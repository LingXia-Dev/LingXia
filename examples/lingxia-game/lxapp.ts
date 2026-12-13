import { defineApp } from '@lingxia/logic';
import { scores } from './logic/scores';

export default defineApp({
  async onLaunch() {
    const loaded = await scores.ready;
    if (!loaded.ok) console.warn('scores not restored', loaded.error);
  },
});
