import { expect, test } from '@lingxia/test';

// The four carets are stacked on the callout's edges; only the one on the side it landed is drawn.
test('tour: only the caret on the side the callout landed shows', {
  id: 'TOUR-CARET-001', start: { page: 'tour' }, timeout: 60_000,
}, async (t) => {
  const view = t.app.view;
  await view.testId('tour-start').click();
  const caret = (side: string) => view.testId(`tour-caret-${side}`);
  // The first target sits at the top of the page, so the callout lands below it.
  await expect.poll(() => caret('bottom').opacity()).toBe(1);
  for (const side of ['top', 'end', 'start']) expect(await caret(side).opacity()).toBe(0);
});
