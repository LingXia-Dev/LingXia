import { expect, test } from '@lingxia/test';
import { sketch } from '@liulidesign/huaping/schema';
import { byId, idsOf, isTouch, openBoard, pair, three } from './board';

test.configure({ app: 'huaping-showcase', timeout: 120_000, pageHealth: { blank: false, frameGap: false } });

type Ends = { readonly startBinding: { readonly elementId: string } | null; readonly endBinding: { readonly elementId: string } | null };
const endsOf = (element: object) => [(element as Ends).startBinding?.elementId ?? null, (element as Ends).endBinding?.elementId ?? null];

test('the button beside a shape makes the next one, joined to it, and its words can be typed at once', async t => {
  const board = await openBoard(t, three());
  await board.tap([60, 40]);
  await expect(board.part('selection')).toBeInViewport();
  const { width } = await board.part('a').boundingBox();
  const beside = (6 + ((await isTouch(t)) ? 38 : 26)) / (width / 120);
  await board.tap([60, 80 + beside]);
  const elements = await board.until(all => all.some(element => element.type === 'arrow'), 'the next step is there');
  const next = elements.find(element => element.type === 'rectangle' && element.id !== 'a')!;
  expect(idsOf([next])).toEqual(['own']);
  expect(next.y).toBeGreaterThan(80);
  expect(endsOf(elements.find(({ type }) => type === 'arrow')!)).toEqual(['a', next.id]);
  await board.words.waitFor();
  await board.words.fill('下一步');
  await board.endWords();
  await board.until(all => all.some(element => element.type === 'text' && element.containerId === next.id), 'its words are in it');
});

test('the end of an arrow is taken off its shape and put on another', async t => {
  const board = await openBoard(t, sketch().shape('one', 'rectangle', [0, 0, 140, 80]).shape('two', 'rectangle', [320, 0, 140, 80]).shape('three', 'rectangle', [320, 200, 140, 80]).arrow('join', 'one', 'two').drawing());
  await board.tap([230, 40]);
  await expect(board.part('selection')).toBeInViewport();
  const { x, width, y, points } = byId(await board.until(() => true, ''), 'join') as unknown as { x: number; width: number; y: number; points: readonly (readonly [number, number])[] };
  const [dx, dy] = points[points.length - 1];
  expect(width).toBeGreaterThan(60);
  await board.drag([x + dx, y + dy], [240, 160]);
  await board.until(all => endsOf(byId(all, 'join'))[1] === null, 'it is off');
  await board.drag([240, 160], [390, 240]);
  await board.until(all => endsOf(byId(all, 'join'))[1] === 'three', 'it is on the other');
  expect(endsOf(byId(await board.until(() => true, ''), 'join'))[0]).toBe('one');
  await board.undo();
  await board.undo();
  await board.until(all => endsOf(byId(all, 'join'))[1] === 'two', 'two steps back it is as before');
});

test('a line is bent in its middle', async t => {
  const board = await openBoard(t, sketch().shape('a', 'rectangle', [0, 140, 120, 80]).line('line', [[0, 0], [300, 0]]).drawing());
  await board.tap([60, 0]);
  await expect(board.part('selection')).toBeInViewport();
  await board.drag([150, 0], [150, 70]);
  const bent = byId(await board.until(all => (byId(all, 'line') as unknown as { points: unknown[] }).points.length === 3, 'it has a point more'), 'line');
  expect(Math.abs(bent.height - 70)).toBeLessThan(14);
});

test('deleting a shape leaves its arrow whole, and undo joins them again', async t => {
  const board = await openBoard(t, pair());
  await board.tap([380, 20]);
  await board.part('selection-delete').click();
  const left = await board.until(all => !all.some(({ id }) => id === 'two'), 'it is gone');
  expect(endsOf(byId(left, 'join'))).toEqual(['one', null]);
  expect(byId(left, 'join').width).toBeGreaterThan(60);
  await board.undo();
  await board.until(all => endsOf(byId(all, 'join'))[1] === 'two', 'they are joined again');
});

test('with Pick several on, points of a line are tapped, dragged together and deleted', async t => {
  if (!(await isTouch(t))) t.skip('needs a finger: a test has no Shift for the mouse');
  const board = await openBoard(t, sketch().shape('a', 'rectangle', [0, 240, 120, 80]).line('line', [[0, 0], [160, 0], [160, 160], [320, 160]]).drawing());
  const points = (elements: readonly object[]) => {
    const { x, y, points: run } = elements.find(element => (element as { id: string }).id === 'line') as { x: number; y: number; points: readonly (readonly [number, number])[] };
    return run.map(([dx, dy]) => [x + dx, y + dy]);
  };
  await board.tap([160, 0]);
  await board.part('selection-several').click();
  await board.tap([160, 160]);
  await board.tap([320, 160]);
  await board.drag([320, 160], [320, 90]);
  const moved = points(await board.until(all => points(all)[3][1] < 130, 'they moved'));
  expect(moved).toHaveLength(4);
  expect(Math.abs(moved[2][1] - moved[3][1])).toBeLessThan(2);
  expect(moved.slice(0, 2).flat().map(Math.round)).toEqual([0, 0, 160, 0]);
  await board.part('selection-delete').click();
  await board.until(all => points(all).length === 2, 'they are gone');
  await board.undo();
  await board.undo();
  await board.until(all => points(all).length === 4 && Math.abs(points(all)[3][1] - 160) < 1, 'two steps back it is as before');
});
