import { expect, test } from '@lingxia/test';
import { drawsContent, survivesDeviceLoss } from './canvas';

test('plant, water and switch to night on Pocket Planet', {
  start: { page: 'home' },
  // three logs the loss the test causes as an error.
  expectErrors: ['WebGPU Device Lost'],
}, async t => {
  const view = t.app.view;
  await view.testId('home-planet').click();
  const planet = view.testId('planet');
  await expect(planet).toHaveAttribute('data-state', 'open', { timeout: 20_000 });
  await drawsContent(t, planet);
  const count = Number(await planet.getAttribute('data-trees'));
  await view.testId('planet-sow').click();
  await expect(planet).toHaveAttribute('data-trees', String(count+1));
  await view.testId('planet-water').click();
  await view.testId('planet-sky').click();
  await expect(planet).toHaveAttribute('data-sky', 'night');
  await survivesDeviceLoss(t, planet, 'planet');
  await expect(planet).toHaveAttribute('data-trees', String(count+1));
  await view.testId('planet-back').click();
  await expect(view.testId('home-planet')).toBeVisible();
});
