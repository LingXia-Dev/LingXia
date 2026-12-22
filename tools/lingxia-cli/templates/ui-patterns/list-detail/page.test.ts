import { test, expect } from '@lingxia/test'

// lingxia dev --background
// lxdev test tests/pages/__PAGE__.test.ts

test('__PAGE__: search, open a record and approve it', { start: { page: '__PAGE__' } }, async (t) => {
  const view = t.app.view
  await t.step('search narrows the list', async () => {
    await view.testId('__PAGE__-search').fill('lisbon')
    await expect(view.testId('__PAGE__-row-r-217')).toBeVisible()
    await expect(view.testId('__PAGE__-row-r-218')).toBeHidden()
    await view.testId('__PAGE__-search').fill('')
  })
  await t.step('open a request and approve it', async () => {
    await view.testId('__PAGE__-row-r-218').click()
    await expect(view.testId('__PAGE__-detail')).toBeVisible()
    await view.testId('__PAGE__-approve').click()
    await expect(view.testId('__PAGE__-approve')).toBeDisabled()
    await expect(view.testId('__PAGE__-status')).toHaveText('Approved')
  })
})
