import { test, expect } from '@lingxia/test'

// lingxia dev --background
// lxdev test tests/pages/__PAGE__.test.ts

test('__PAGE__: errors after the first try, a refusal explained, then signed in', { start: { page: '__PAGE__' } }, async (t) => {
  const view = t.app.view
  await t.step('an empty form marks its fields', async () => {
    await view.testId('__PAGE__-submit').click()
    await expect(view.testId('__PAGE__-email')).toHaveAttribute('aria-invalid', 'true')
  })
  await t.step('a wrong password is refused', async () => {
    await view.testId('__PAGE__-email').fill('ana@example.com')
    await view.testId('__PAGE__-password').fill('wrong')
    await view.testId('__PAGE__-submit').click()
    await expect(view.testId('__PAGE__-failed')).toBeVisible()
  })
  await t.step('the right one signs in', async () => {
    await view.testId('__PAGE__-password').fill('password123')
    await view.testId('__PAGE__-submit').click()
    await expect(view.testId('__PAGE__-signed-in')).toBeVisible()
  })
})
