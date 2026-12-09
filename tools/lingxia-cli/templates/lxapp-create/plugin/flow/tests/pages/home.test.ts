import { test, expect } from '@lingxia/test'
import type { FlowResult } from '../../pages/home/index'

// Specs run in the target App/Runner, separate from Logic and Views. Under `lingxia dev` the
// playground is the home lxapp, so the page opens as a host would open it.
//
// lingxia dev --background
// lxdev test tests/pages/home.test.ts
// open test-results/<run>/report.html

test('confirming closes the flow with the prompt', async (t) => {
  const prompt = 'Approve the transfer?'
  const page = t.app.plugin.openNative<FlowResult>('{{APP_ID}}', { page: 'home', params: { prompt } })
  await page.opened
  await expect(page.view.testId('plugin-prompt')).toHaveText(prompt)
  await page.view.testId('plugin-confirm').click()
  expect(await page.result).toEqual({ status: 'ok', value: { status: 'confirmed', message: prompt } })
})
