import { expect, test } from '@lingxia/test';
import { drawsContent, holdsFrameRate, survivesDeviceLoss } from './canvas';

test('pond draws, and food dropped on the water is eaten and scored', { start: { page: 'pond' }, timeout: 90_000 }, async (t) => {
  const view = t.app.view;
  const pond = view.testId('pond');
  await expect(pond).toHaveAttribute('data-state', 'open', { timeout: 20_000 });
  await expect(pond).toHaveAttribute('data-phase', 'ready');
  await drawsContent(t, pond);

  await t.step('the first tap starts the round; koi eat what falls near them', async () => {
    const box = await pond.boundingBox();
    // Between the koi placed at the middle and the one above it, clear of both.
    await view.tap([box.x + box.width * 0.4, box.y + box.height * 0.47]);
    await expect(pond).toHaveAttribute('data-phase', 'playing');
    await view.tap([box.x + box.width * 0.6, box.y + box.height * 0.5]);
    const eaten = await t.waitFor(async () => Number(await pond.getAttribute('data-eaten')), { timeout: 20_000 });
    expect(eaten).toBeGreaterThan(0);
    expect(Number(await pond.getAttribute('data-score'))).toBeGreaterThanOrEqual(eaten);
  });

  await t.step('a lost device opens the pond again, with the round where it was', async () => {
    const score = await pond.getAttribute('data-score');
    await survivesDeviceLoss(t, pond, 'pond');
    expect(await pond.getAttribute('data-phase')).toBe('playing');
    expect(Number(await pond.getAttribute('data-score'))).toBeGreaterThanOrEqual(Number(score));
  });

  await t.step('it holds its frame rate', () => holdsFrameRate(t, 'pond'));
});
