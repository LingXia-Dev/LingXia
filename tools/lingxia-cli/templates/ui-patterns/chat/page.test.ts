import { test, expect } from '@lingxia/test'

// lingxia dev --background
// lxdev test tests/pages/__PAGE__.test.ts

test('__PAGE__: send a message and see the reply', { start: { page: '__PAGE__' } }, async (t) => {
  const view = t.app.view
  const field = view.testId('__PAGE__-composer')
  await field.fill('See you there')
  await view.testId('__PAGE__-composer-send').click()
  await expect(field).toHaveValue('')
  // Two messages are seeded, so the new one is the third and the reply the fourth.
  await expect(view.testId('__PAGE__-message-m3')).toBeAttached()
  await expect(view.testId('__PAGE__-message-m4')).toBeAttached()
  await expect(view.testId('__PAGE__-typing')).toBeHidden()
})
