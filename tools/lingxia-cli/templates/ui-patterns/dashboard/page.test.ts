import { test, expect } from '@lingxia/test'

// lingxia dev --background
// lxdev test tests/pages/__PAGE__.test.ts

test('__PAGE__: the figures follow the period', { start: { page: '__PAGE__' } }, async (t) => {
  const view = t.app.view
  const revenue = view.testId('__PAGE__-revenue')
  await expect(view.testId('__PAGE__-top')).toContainText('Linen shirt')
  const week = await revenue.textContent()
  await t.step('switch to the month', async () => {
    await view.testId('__PAGE__-period-month').click()
    await expect(view.testId('__PAGE__-period-month')).toBeChecked()
    await expect(revenue).not.toHaveText(week)
  })
})
