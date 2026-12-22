import { expect, test } from '@lingxia/test';
import { drawsContent, survivesDeviceLoss } from './canvas';

test('marble plays on the board and keeps the round after device loss', {
  start: { page: 'home' },
  // three logs the loss the test causes as an error.
  expectErrors: ['WebGPU Device Lost'],
}, async t => {
  const view = t.app.view;
  await view.testId('home-marble').click();
  const board = view.testId('marble');
  await expect(board).toHaveAttribute('data-state', 'open', { timeout: 20_000 });
  await drawsContent(t, board);
  await view.testId('marble-sound').click();
  await view.testId('marble-left').click();
  await expect(board).toHaveAttribute('data-shots', '2');
  await survivesDeviceLoss(t, board, 'marble');
  await expect(board).toHaveAttribute('data-shots', '2');
  await view.testId('marble-back').click();
  await expect(view.testId('home-marble')).toBeVisible();
});
