import { test } from '@lingxia/test';

// Scratch: Table Long (virtualized rows): at rest, scrolled far, and sorted by total, light/dark at 100 and 200 %. Not committed.
const pause = (ms: number) => new Promise<void>(resolve => setTimeout(resolve, ms));
const looks = [['light', 1], ['dark', 1], ['light', 2], ['dark', 2]] as const;

test('tablelong: table', { start: { page: 'table' }, timeout: 500_000 }, async (tc) => {
  const view = tc.app.view;
  await pause(2000);
  for (const [theme, textScale] of looks) {
    for (let n = 0; n < 2; n += 1) { await view.environment({ theme, still: true, textScale }); await pause(1500); }
    await view.testId('orders').scrollIntoView();
    await pause(600);
    await tc.attach(`long-rest-${theme}-${textScale * 100}.png`, await view.screenshot());
    // Rows past the drawn window do not exist yet, so fling the list rather than locate a far row.
    const box = await view.testId('orders').boundingBox();
    const x = box.x + box.width / 2;
    for (let i = 0; i < 8; i += 1) {
      await view.swipe({ from: [x, box.y + box.height - 24], to: [x, box.y + 80], durationMs: 70, hold: 0 });
      await pause(250);
    }
    await pause(1500);
    await tc.attach(`long-far-${theme}-${textScale * 100}.png`, await view.screenshot());
    await view.testId('orders-sort-total').click();
    await pause(300);
    await view.testId('orders-sort-total').click();
    await pause(900);
    await tc.attach(`long-sorted-${theme}-${textScale * 100}.png`, await view.screenshot());
    await view.testId('orders-sort-id').click();
    await pause(700);
  }
  await view.environment({ theme: null, textScale: null });
});
