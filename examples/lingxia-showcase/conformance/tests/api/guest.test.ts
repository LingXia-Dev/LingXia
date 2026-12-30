import { expect, test } from '@lingxia/test';
import { CONFORMANCE_APP_ID } from '../conformance.js';

test('a guest cannot claim the host update flow or exit the host', {
  id: 'LOGIC-GUEST-CONTROL', app: CONFORMANCE_APP_ID, start: { page: 'home' },
  covers: ['lx.control.update.claim', 'lx.control.exit'],
}, async t => {
  const role = await t.app.logic.eval(({ lx }) => lx.app.info.role);
  expect(role).toBe('guest');
  const result = await t.app.logic.eval(({ lx }) => {
    if (lx.app.info.role !== 'guest') throw new Error('Requires the guest fixture');
    const refusal = (call: () => void) => {
      try { call(); return 'accepted'; }
      catch (error) { return (error as { code: string }).code; }
    };
    return {
      claim: refusal(() => lx.control.update.claim()),
      exit: refusal(() => lx.control.exit()),
    };
  });
  expect(result).toEqual({ claim: 'E_PERMISSION_DENIED', exit: 'E_PERMISSION_DENIED' });
  expect(await t.app.logic.eval(({ lx }) => lx.app.info.appId)).toBe(CONFORMANCE_APP_ID);
});
