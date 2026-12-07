import { test, expect } from '@lingxia/test'

// lingxia dev --background
// lxdev test tests/pages/__PAGE__.test.ts

test('__PAGE__: a step is checked before the next, then the application is sent', { start: { page: '__PAGE__' } }, async (t) => {
  const view = t.app.view
  const next = view.testId('__PAGE__-next')
  await t.step('an empty first step stays', async () => {
    await next.click()
    await expect(view.testId('__PAGE__-company')).toHaveAttribute('aria-invalid', 'true')
  })
  await t.step('fill the steps', async () => {
    await view.testId('__PAGE__-company').fill('Northwind')
    await view.testId('__PAGE__-email').fill('ops@northwind.example')
    await next.click()
    await view.testId('__PAGE__-plan-business').click()
    await next.click()
    await expect(view.testId('__PAGE__-review')).toContainText('Northwind')
  })
  await t.step('agree and send', async () => {
    await view.testId('__PAGE__-terms').click()
    await next.click()
    await expect(view.testId('__PAGE__-done')).toBeVisible()
  })
})
