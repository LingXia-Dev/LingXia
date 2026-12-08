import { test, expect } from '@lingxia/test'

// lingxia dev --background
// lxdev test tests/pages/__PAGE__.test.ts

test('__PAGE__: the playlist chooses what plays', { start: { page: '__PAGE__' } }, async (t) => {
  const view = t.app.view
  await expect(view.testId('__PAGE__-player')).toBeVisible()
  await view.testId('__PAGE__-episode-e2').click()
  await expect(view.testId('__PAGE__-episode-e2')).toBeSelected()
  await view.testId('__PAGE__-next').click()
  await expect(view.testId('__PAGE__-episode-e3')).toBeSelected()
})
