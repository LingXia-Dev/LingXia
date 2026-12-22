import { test, expect } from '@lingxia/test'

// Specs run in the target App/Runner, separate from Logic and WebViews. Under `lingxia dev` the
// playground is the home lxapp, so the page opens as a host would open it.
//
// lingxia dev --background
// lxdev test tests/pages/home.test.ts
// open test-results/<run>/report.html

test('the page greets by name', async (t) => {
  const page = t.app.plugin.openNative('{{APP_ID}}', { page: 'home' })
  await page.opened
  await page.view.testId('home-name').fill('Ada')
  await page.view.testId('home-greet').click()
  await expect(page.view.testId('home-greeting')).toHaveText('Hello, Ada! (#1)')
  await page.close()
  expect(await page.result).toEqual({ status: 'canceled' })
})
