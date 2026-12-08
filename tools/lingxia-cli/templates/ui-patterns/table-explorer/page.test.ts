import { test, expect } from '@lingxia/test'

// lingxia dev --background
// lxdev test tests/pages/__PAGE__.test.ts

test('__PAGE__: search, sort and page through the records', { start: { page: '__PAGE__' } }, async (t) => {
  const view = t.app.view
  const table = view.testId('__PAGE__-table')
  await expect(table).toContainText('Adventure Works 1')
  await t.step('a search narrows the rows', async () => {
    await view.testId('__PAGE__-search').fill('contoso')
    await expect(table).toContainText('Contoso 1')
    await expect(table).not.toContainText('Northwind')
    await view.testId('__PAGE__-search').fill('')
  })
  await t.step('a header sorts by its column', async () => {
    await view.testId('__PAGE__-table-sort-name').click()
    await expect(view.testId('__PAGE__-table-sort-name')).toHaveAttribute('aria-sort', 'descending')
  })
  await t.step('the next page', async () => {
    await view.testId('__PAGE__-pages-next').click()
    await expect(view.testId('__PAGE__-pages-previous')).toBeEnabled()
  })
})
