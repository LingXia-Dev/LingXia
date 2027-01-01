import { expect, test } from '@lingxia/test';

const VALID_STATES = new Set(['granted', 'denied', 'prompt']);

test(
  'DEVICE-PERMISSION-001 | lx.device.permission.get reads each device permission state without prompting',
  async (t) => {
    const result = await t.app.logic.eval(async ({ lx }) => {
      const check = async (
        name: 'location' | 'camera' | 'photos' | 'microphone',
        key: 'device.permission.location' | 'device.permission.camera' | 'device.permission.photos' | 'device.permission.microphone',
      ) => {
        const supported = lx.supports(key);
        if (!supported) return { supported, state: null as string | null, requested: null as string | null };
        const state = await lx.device.permission.get(name);
        const requested = state === 'prompt' ? null : await lx.device.permission.request(name);
        return { supported, state, requested };
      };
      return {
        location: await check('location', 'device.permission.location'),
        camera: await check('camera', 'device.permission.camera'),
        photos: await check('photos', 'device.permission.photos'),
        microphone: await check('microphone', 'device.permission.microphone'),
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
