import { definePage, lx } from '@lingxia/logic';

export type Appearance = 'system' | 'light' | 'dark';
export type Digest = 'daily' | 'weekly' | 'never';

export interface Settings {
  appearance: Appearance;
  notifications: boolean;
  digest: Digest;
}

const defaults: Settings = { appearance: 'system', notifications: true, digest: 'weekly' };
// The stored record's key; settings outlive the page, so they live in lx.storage, not only in data.
const STORE_KEY = '__PAGE__';

function decode(value: unknown): Settings {
  const stored = (value ?? {}) as Partial<Settings>;
  return { ...defaults, ...stored };
}

export default definePage({
  data: {
    settings: defaults,
    account: { name: 'Ana Lima', email: 'ana@example.com' } as { name: string; email: string } | null,
  },
  setup(page) {
    // Saved first: a change the store refuses rejects, and the control shows it as not taken.
    const save = async (change: Partial<Settings>) => {
      const next = { ...page.data.settings, ...change };
      await lx.storage.set(STORE_KEY, next);
      page.update(d => { d.settings = next; });
    };
    return {
      async onLoad() {
        const stored = await lx.storage.get(STORE_KEY, { decode });
        if (stored) page.update(d => { d.settings = stored; });
      },
      actions: {
        setAppearance({ appearance }: { appearance: Appearance }) {
          return save({ appearance });
        },
        setNotifications({ on }: { on: boolean }) {
          return save({ notifications: on });
        },
        setDigest({ digest }: { digest: Digest }) {
          return save({ digest });
        },
        async signOut() {
          await lx.storage.delete(STORE_KEY);
          page.update(d => {
            d.account = null;
            d.settings = defaults;
          });
        },
      },
    };
  },
});
