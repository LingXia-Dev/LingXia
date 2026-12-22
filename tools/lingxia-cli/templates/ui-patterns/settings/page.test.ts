import { test, expect } from '@lingxia/test'

// lingxia dev --background
// lxdev test tests/pages/__PAGE__.test.ts

test('__PAGE__: a switch saves, and sign-out asks first', { start: { page: '__PAGE__' } }, async (t) => {
  const view = t.app.view
  await t.step('turn push notifications off', async () => {
    const push = view.testId('__PAGE__-push')
    await push.click()
    await expect(push).not.toBeChecked()
  })
  await t.step('choose the dark appearance', async () => {
    await view.testId('__PAGE__-appearance-dark').click()
    await expect(view.testId('__PAGE__-appearance-dark')).toBeChecked()
  })
  await t.step('sign out through the confirmation', async () => {
    await view.testId('__PAGE__-sign-out').click()
    await view.testId('__PAGE__-confirm-confirm').click()
    await expect(view.testId('__PAGE__-signed-out')).toBeVisible()
  })
})
