import { test, expect } from '@lingxia/test'

// lingxia dev --background
// lxdev test tests/pages/__PAGE__.test.ts

test('__PAGE__: open a document, then start a new one', { start: { page: '__PAGE__' } }, async (t) => {
  const view = t.app.view
  await t.step('a document opens in the editor', async () => {
    await view.testId('__PAGE__-row-d-2').click()
    await expect(view.testId('__PAGE__-editor')).toBeVisible()
  })
  await t.step('a new document comes first and opens', async () => {
    await view.testId('__PAGE__-new').click()
    await expect(view.testId('__PAGE__-row-d-4')).toBeVisible()
    await expect(view.testId('__PAGE__-editor')).toBeVisible()
  })
})
