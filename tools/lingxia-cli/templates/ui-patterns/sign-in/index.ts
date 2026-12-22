import { definePage, LxError } from '@lingxia/logic';

const pause = (ms: number) => new Promise<void>(resolve => setTimeout(resolve, ms));

export default definePage({
  data: {
    user: null as { email: string; remembered: boolean } | null,
  },
  actions: page => ({
    // Replace with your service's call. A refusal is an LxError the View words; never text from here.
    async signIn({ email, password, remember }: { email: string; password: string; remember: boolean }) {
      await pause(300);
      if (password !== 'password123') {
        throw new LxError('wrong email or password', { code: 'E_PERMISSION_DENIED' });
      }
      page.update(d => { d.user = { email: email.trim(), remembered: remember }; });
    },
    signOut() {
      page.update(d => { d.user = null; });
    },
  }),
});
