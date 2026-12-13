import { expect, test } from '@lingxia/test';

test('home lists all four games and opens one', { start: { page: 'home' } }, async (t) => {
  const view = t.app.view;
  await expect(view.testId('home-pond')).toBeVisible();
  await expect(view.testId('home-planet')).toBeVisible();
  await expect(view.testId('home-marble')).toBeVisible();
  await expect(view.testId('home-coaster')).toBeVisible();
  await expect(view.testId('engine-pond')).toHaveText('PixiJS');
  for (const game of ['marble', 'planet', 'coaster']) {
    await expect(view.testId('engine-' + game)).toHaveText('three.js');
  }
  await view.testId('home-pond').click();
  await expect(view.testId('pond')).toBeVisible();
  await view.testId('pond-back').click();
  await expect(view.testId('home-pond')).toBeVisible();
});
