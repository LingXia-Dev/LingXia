import { expect, test } from '@lingxia/test';
import { sketch } from '@liulidesign/huaping/schema';
import { byId, isTouch, openBoard, still, three } from './board';

test.configure({ app: 'huaping-showcase', timeout: 120_000, pageHealth: { blank: false, frameGap: false } });

test('each tool draws what it says, where and as large as it is dragged', async t => {
  const board = await openBoard(t, three());
  const drawn = [
    ['rectangle', 'rectangle'], ['diamond', 'diamond'], ['ellipse', 'ellipse'], ['stickynote', 'stickynote'],
    ['frame', 'frame'], ['arrow', 'arrow'], ['line', 'line'], ['pen', 'freedraw'],
  ] as const;
  for (const [tool, type] of drawn)
    await t.step(tool, async () => {
      await board.tool(tool);
      await board.drag([40, 180], [200, 270]);
      // A note has its words open at once.
      if (await board.words.count()) await board.endWords();
      const all = await board.until(elements => elements.length > 3 && elements.some(element => element.type === type && !['a', 'b', 'c'].includes(element.id)), `a ${type} is in the file`);
      const made = all.find(element => element.type === type && !['a', 'b', 'c'].includes(element.id))!;
      // Within what a finger misses by; a pen's stroke is smoothed.
      expect(Math.abs(made.x - 40)).toBeLessThan(14);
      expect(Math.abs(made.y - 180)).toBeLessThan(14);
      expect(Math.abs(made.width - 160)).toBeLessThan(16);
      expect(Math.abs(made.height - 90)).toBeLessThan(16);
      await board.undo();
      await board.until(elements => elements.length === 3, 'one undo takes it back');
    });
});

test('a press alone places a shape of the usual size, and its words can be typed at once', async t => {
  const board = await openBoard(t, three());
  await board.tool('rectangle');
  await board.tap([80, 200]);
  await board.until(elements => elements.length === 4, 'the shape is there');
  await board.doubleTap([80, 200]);
  await board.words.type('新的一步');
  await board.endWords();
  const all = await board.until(elements => elements.length === 5, 'the shape and its label are in the file');
  const label = all.find(element => element.type === 'text')!;
  expect((label as unknown as { originalText: string }).originalText).toBe('新的一步');
});

test('an arrow drawn between two shapes holds on to both, and follows when one is moved', async t => {
  const board = await openBoard(t, three());
  await board.tool('arrow');
  await board.drag([60, 40], [260, 100]);
  const [arrow] = (await board.until(elements => elements.some(({ type }) => type === 'arrow'), 'the arrow is in the file')).filter(({ type }) => type === 'arrow');
  const { startBinding, endBinding } = arrow as unknown as Record<'startBinding' | 'endBinding', { elementId: string } | null>;
  expect([startBinding?.elementId, endBinding?.elementId]).toEqual(['a', 'b']);
  await board.tool('select');
  await board.tap([260, 100]);
  await board.drag([260, 100], [260, 220]);
  const after = await board.until(elements => elements.find(({ id }) => id === 'b')!.y > 150, 'the ellipse moved');
  expect(after.find(({ id }) => id === arrow.id)!.height).toBeGreaterThan(arrow.height + 40);
});

test('a line is made point by point, and ends without losing a point', async t => {
  const board = await openBoard(t, three());
  await board.tool('line');
  await board.tap([40, 200]);
  await board.tap([140, 240]);
  await board.tap([240, 200]);
  if (await isTouch(t)) await board.part('done').click();
  else await board.key('Escape');
  const all = await board.until(elements => elements.some(({ type }) => type === 'line'), 'the line is in the file');
  expect((all.find(({ type }) => type === 'line') as unknown as { points: unknown[] }).points).toHaveLength(3);
});

test('the eraser takes away what it goes over and nothing else', async t => {
  const board = await openBoard(t, three());
  await board.tool('eraser');
  await board.drag([200, 200], [262, 60]);
  const left = await board.until(elements => elements.length === 2, 'one is gone');
  expect(left.map(({ id }) => id)).toEqual(['a', 'c']);
  await board.undo();
  await board.until(elements => elements.length === 3, 'it is back');
});

test('a tap of the eraser takes what is on top and leaves what lies under it', async t => {
  const board = await openBoard(t, sketch().shape('under', 'rectangle', [0, 0, 160, 120], { backgroundColor: '#a5d8ff' }).shape('top', 'rectangle', [0, 0, 160, 120], { backgroundColor: '#a5d8ff' }).drawing());
  await board.tool('eraser');
  await board.drag([80, 60], [81, 60]);
  expect((await board.until(elements => elements.length === 1, 'one is gone'))[0].id).toBe('under');
});

test('a shape half drawn when a second finger comes down stays as far as it came', async t => {
  if (!(await isTouch(t))) t.skip('needs a touch screen');
  const board = await openBoard(t, three());
  await board.tool('rectangle');
  const finger = await board.hold([40, 180]);
  await finger.moveTo(await board.onPage([100, 230]));
  await finger.moveTo(await board.onPage([180, 290]));
  await t.app.view.pinch(board.surface, { scale: 1.3, durationMs: 200 });
  await finger.up().catch(() => {});
  const made = (await board.until(elements => elements.length === 4, 'it is kept'))[3];
  expect(made.type).toBe('rectangle');
  expect(made.width > 100 && made.height > 80).toBe(true);
});

test('with the tool kept, one after another is drawn; without, the hand is back at Select', async t => {
  const board = await openBoard(t, three());
  await board.tool('keep');
  await board.tool('rectangle');
  await board.drag([20, 180], [80, 220]);
  await board.drag([100, 180], [160, 220]);
  await board.until(elements => elements.length === 5, 'both are drawn');
  await board.tool('keep');
  await board.tool('rectangle');
  await board.drag([20, 240], [80, 280]);
  await board.until(elements => elements.length === 6, 'the third is drawn');
  await expect(board.part('tool-select')).toHaveAttribute('aria-pressed', 'true');
});

test('the laser points at things and leaves the drawing and what is selected as they were', async t => {
  const board = await openBoard(t, three());
  await board.tap([60, 40]);
  await expect(board.part('selection')).toBeInViewport();
  const file = await board.file();
  await board.tool('laser');
  await board.drag([20, 180], [260, 100]);
  const pointer = await board.hold([20, 200]);
  await pointer.moveTo(await board.onPage([180, 240]));
  await pointer.moveTo(await board.onPage([300, 200]));
  await pointer.up();
  // The page stands still once the trail has faded.
  await board.saved();
  expect(await board.file()).toBe(file);
  await expect(board.part('undo')).toBeDisabled();
  await board.tool('select');
  await expect(board.part('selection')).toBeVisible();
  await board.move([60, 40], [60, 90]);
  await board.until(elements => byId(elements, 'a').y > 30, 'what was selected is still in hand');
});

test('on a board that is only shown a drag points once the laser is taken, and moves the paper once it is put away', async t => {
  const { view } = t.app;
  await t.app.nav.reset({ page: 'board', params: { board: 'large', mode: 'read', at: 's777' } });
  const target = view.testId('board-s777');
  await expect(target).toBeInViewport({ timeout: 20_000 });
  await still(t);
  const button = view.testId('board-zoom-laser');
  const moved = async () => {
    const before = await target.boundingBox();
    const [x, y] = [before.x + before.width / 2, before.y + before.height / 2];
    await view.swipe({ from: [x, y], to: [x + 60, y + 50], input: (await isTouch(t)) ? 'touch' : 'mouse' });
    await still(t);
    return Math.round((await target.boundingBox()).x - before.x);
  };
  await button.click();
  await expect(button).toHaveAttribute('aria-pressed', 'true');
  expect(await moved()).toBe(0);
  await button.click();
  await expect(button).toHaveAttribute('aria-pressed', 'false');
  expect(Math.abs((await moved()) - 60)).toBeLessThan(12);
});
