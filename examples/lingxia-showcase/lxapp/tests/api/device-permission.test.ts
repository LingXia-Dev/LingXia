import { expect, test } from '@lingxia/test';

const VALID_STATES = new Set(['granted', 'denied', 'prompt']);

test(
  'DEVICE-PERMISSION-001 | lx.device.permission.get reads location, camera, and photos state without prompting',
  async (t) => {
    const result = await t.app.logic.eval(async ({ lx }) => {
      const check = async (
        name: 'location' | 'camera' | 'photos',
        key: 'permission.location' | 'permission.camera' | 'permission.photos',
      ) => {
        const supported = lx.supports(key);
        if (!supported) return { supported, state: null as string | null, requested: null as string | null };
        const state = await lx.device.permission.get(name);
        const requested = state === 'prompt' ? null : await lx.device.permission.request(name);
        return { supported, state, requested };
      };
      return {
        location: await check('location', 'permission.location'),
        camera: await check('camera', 'permission.camera'),
        photos: await check('photos', 'permission.photos'),
      };
    });

    for (const entry of Object.values(result)) {
      if (entry.supported) {
        expect(VALID_STATES.has(entry.state ?? '')).toBe(true);
        if (entry.requested !== null) {
          expect(entry.requested).toBe(entry.state);
        }
      } else {
        expect(entry.state).toBeNull();
      }
    }
  },
);
