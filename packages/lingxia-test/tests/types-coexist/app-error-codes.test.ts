// An app declares its own error codes once; specs then expect them by code.
import { test } from '@lingxia/test';

declare module '@lingxia/test' {
  interface AppErrorCodes {
    OVER_QUOTA: true;
    PAYMENT_DECLINED: true;
  }
}

test('app-defined codes are expected by code', async (t) => {
  const quota = () => Promise.reject(Object.assign(new Error('over quota'), { code: 'OVER_QUOTA' }));
  await t.reject(quota, { code: 'OVER_QUOTA' });
  // LingXia's own codes stay accepted next to the app's.
  await t.reject(quota, { code: 'E_TIMEOUT' });
  // @ts-expect-error A code the app did not declare does not compile.
  await t.reject(quota, { code: 'QUOTA_EXCEEDED' });
});

test.fail('declined payment', { expected: { code: 'PAYMENT_DECLINED' } }, async () => {});
// @ts-expect-error `expected.code` is checked the same way.
test.fail('undeclared', { expected: { code: 'CARD_EXPIRED' } }, async () => {});
