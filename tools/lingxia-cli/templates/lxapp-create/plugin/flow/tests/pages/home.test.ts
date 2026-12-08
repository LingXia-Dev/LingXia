import { test, expect } from '@lingxia/test'

// Specs run in the target App/Runner, separate from Logic and Views.
// `start` relaunches the app on a page first. Drive it through t.app.view locators.
//
// lingxia dev --background
// lxdev test tests/pages/home.test.ts
// open test-results/<run>/report.html

test('the flow asks to confirm', { start: { page: 'home' } }, async (t) => {
  const view = t.app.view
  await expect(view.testId('plugin-prompt')).toBeVisible()
  await expect(view.testId('plugin-confirm')).toBeVisible()
})
