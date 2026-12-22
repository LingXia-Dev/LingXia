import { expect, test } from '@lingxia/test';

// A tile's name and amount show only when drawn whole inside it; one that does not fit is hidden, never cut by the tile's edge.
test('treemap: every caption shown sits whole inside its tile', { id: 'TREEMAP-CAPTION-001', start: { page: 'treemap-chart' }, timeout: 90_000 }, async (t) => {
  const view = t.app.view;
  const problems: string[] = [];
  let shown = 0;
  for (const chart of ['storage', 'sales']) {
    const tiles = view.css(`[data-testid^="${chart}-tile-"]`);
    const count = await tiles.count();
    expect(count).toBeGreaterThan(3);
    for (let i = 0; i < count; i += 1) {
      const id = await tiles.nth(i).getAttribute('data-testid');
      const tile = await view.testId(id!).boundingBox();
      const captions = view.css(`[data-testid="${id}"] span`);
      for (let j = 0; j < await captions.count(); j += 1) {
        const caption = captions.nth(j);
        if (await caption.opacity() === 0) continue;
        shown += 1;
        const box = await caption.boundingBox();
        if (box.x < tile.x - 0.5 || box.x + box.width > tile.x + tile.width + 0.5)
          problems.push(`${id}: "${await caption.textContent()}" is ${Math.round(box.width)} pt wide in a ${Math.round(tile.width)} pt tile`);
      }
    }
  }
  expect(shown, 'the large tiles show their captions').toBeGreaterThan(4);
  expect(problems, problems.join('\n') || 'every caption fits').toEqual([]);
});
