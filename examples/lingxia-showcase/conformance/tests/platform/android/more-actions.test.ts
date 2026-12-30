import { expect, test } from '@lingxia/test';
import { androidDevice } from '@lingxia/test/showcase/helpers/android-device.js';
import { CONFORMANCE_APP_ID } from '../../conformance.js';

const args = globalThis.__LINGXIA_AUTOMATION_HOST__?.args ?? {} as Record<string, string>;
test.configure({ skip: args.platform === 'android' ? undefined : 'Android only' });

test('the capsule keeps the last accepted action and invokes only its replacement', {
  id: 'ANDROID-MORE-ACTIONS-001', app: CONFORMANCE_APP_ID, start: { page: 'spec-capsule' },
  covers: ['lx.app.moreActions.replace'], timeout: 60000,
  requires: { args: ['androidDevice'] }, reason: 'requires the Android hierarchy fixture',
}, async t => {
  const device = androidDevice(t);
  const logic = t.app.logic;
  // The conformance guest declares no actions. Leave the Showcase menu intact.
  t.defer(() => logic.eval(async ({ lx }) => {
    await lx.app.moreActions.replace([]);
    await lx.storage.delete('menuSelection');
  }));
  const code = await logic.eval(async ({ lx }) => {
    await lx.storage.delete('menuSelection');
    let selections = '';
    const action = (label: string) => ({
      label, icon: 'public/missing.svg',
      onSelect: () => lx.storage.set('menuSelection', selections += label),
    });
    await lx.app.moreActions.replace([action('Old entry')]);
    await lx.app.moreActions.replace([action('New entry')]);
    try {
      await lx.app.moreActions.replace(Array.from({ length: 8 }, (_, i) => action('Overflow ' + i)));
      return 'accepted';
    } catch (error) { return (error as { code: string }).code; }
  });
  expect(code).toBe('E_INVALID_ARG');
  const find = async (label: RegExp) => (await device.nodes()).find(n => label.test(n.text) || label.test(n.description));
  const more = /^(More|更多)$/i;
  await expect.poll(async () => Boolean(await find(more))).toBe(true);
  await device.tap((await find(more))!);
  await expect.poll(async () => Boolean(await find(/^New entry$/))).toBe(true);
  expect(await find(/^(Old entry|Overflow )/)).toBeUndefined();
  await device.tap((await find(/^New entry$/))!);
  await expect.poll(() => logic.eval(({ lx }) => lx.storage.get('menuSelection'))).toBe('New entry');
});
