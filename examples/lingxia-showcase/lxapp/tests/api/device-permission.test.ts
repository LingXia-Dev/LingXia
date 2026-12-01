import { expect, test } from '@lingxia/test';

const VALID_STATES = new Set(['granted', 'denied', 'prompt']);

test(
  {
    id: 'DEVICE-PERMISSION-001',
    title: 'lx.device.permission.get reads location, camera, and photos state without prompting',
    capabilities: [],
  },
  async (t) => {
    const result = await t.app.eval<{
      location: { supported: boolean; state: string | null };
      camera: { supported: boolean; state: string | null };
      photos: { supported: boolean; state: string | null };
    }>({
      script: `
        const check = async (name, key) => {
          const supported = lx.supports(key);
          if (!supported) return { supported, state: null };
          const state = await lx.device.permission.get(name);
          return { supported, state };
        };
        return {
          location: await check('location', 'permission.location'),
          camera: await check('camera', 'permission.camera'),
          photos: await check('photos', 'permission.photos'),
        };
      `,
    });

    for (const [name, entry] of Object.entries(result)) {
      if (entry.supported) {
        expect(VALID_STATES.has(entry.state ?? '')).toBe(true);
      } else {
        expect(entry.state).toBeNull();
      }
      void name;
    }
  },
);
