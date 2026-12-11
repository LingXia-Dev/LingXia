import { expect, test } from '@lingxia/test';
import { drawsContent, holdsFrameRate, survivesDeviceLoss } from './canvas';

test('the coaster builds its park, draws and rides', {
  start: { page: 'coaster' },
  timeout: 180_000,
  // three logs the loss the test causes as an error.
  expectErrors: ['WebGPU Device Lost'],
}, async (t) => {
  const view = t.app.view;
  const coaster = view.testId('coaster');
  // The park builds in stages on the device: phones take a while.
  await expect(coaster).toHaveAttribute('data-state', 'open', { timeout: 120_000 });
  await expect(view.testId('progress')).toBeHidden({ timeout: 30_000 });
  await drawsContent(t, coaster);

  await t.step('ride it from the front seat', async () => {
    await view.testId('ride').click();
    await expect(coaster).toHaveAttribute('data-mode', 'ride');
    await expect(view.testId('speed')).toBeVisible();
  });

  await t.step('a lost device builds the park again and keeps riding', async () => {
    await survivesDeviceLoss(t, coaster, 'coaster', 120_000);
    await expect(coaster).toHaveAttribute('data-mode', 'ride');
  });

  await t.step('it holds its frame rate', () => holdsFrameRate(t, 'coaster'));
});
