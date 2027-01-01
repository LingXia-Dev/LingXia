import { expect, test } from '@lingxia/test';
import { byId, openBoard, pair, still, three } from './board';

test.configure({ app: 'huaping-showcase', timeout: 120_000, pageHealth: { blank: false, frameGap: false } });

const labelOf = (elements: readonly { type: string }[], id: string) => elements.find(element => (element as { containerId?: string }).containerId === id) as unknown as { id: string; text: string; originalText: string } | undefined;

test('a double press opens the words of a shape, and they are in the file as they were typed', async t => {
  const board = await openBoard(t, pair());
  await board.doubleTap([90, 50]);
  await expect(board.words).toBeFocused();
  await board.words.fill('登录\n再试一次');
  await board.endWords();
  await board.until(elements => labelOf(elements, 'one')?.originalText === '登录\n再试一次', 'both lines are there');
  await board.undo();
  await board.until(elements => labelOf(elements, 'one')?.originalText === '甲', 'one undo takes the words back');
  await board.redo();
  await board.until(elements => labelOf(elements, 'one')?.originalText === '登录\n再试一次', 'and one redo brings them again');
});

test('long words wrap inside their shape, which grows for them', async t => {
  const board = await openBoard(t, three());
  await board.doubleTap([60, 40]);
  await board.words.fill('这是一段比图形宽得多的文字，写完之后图形应该变高，不应该有字露在外面');
  await board.endWords();
  const all = await board.until(elements => labelOf(elements, 'a') !== undefined, 'the label is there');
  const [shape, label] = [byId(all, 'a'), byId(all, labelOf(all, 'a')!.id)];
  expect(shape.width).toBe(120);
  expect(label.width).toBeLessThanOrEqual(shape.width);
  expect(label.height).toBeLessThanOrEqual(shape.height);
  expect((label as unknown as { text: string }).text.split('\n').length).toBeGreaterThan(3);
});

test('a text stands on its own; emptied, it is gone', async t => {
  const board = await openBoard(t, three());
  await board.tool('text');
  await board.tap([60, 200]);
  await board.words.type('旁注');
  await board.endWords();
  const made = (await board.until(elements => elements.length === 4, 'the text is there')).find(({ type }) => type === 'text')!;
  await board.doubleTap([made.x + made.width / 2, made.y + made.height / 2]);
  await expect(board.words).toHaveValue('旁注');
  await board.words.fill('');
  await board.endWords();
  await board.until(elements => elements.length === 3, 'nothing empty stays behind');
});

test('a long line that is typed over with a short one stays in sight', async t => {
  const board = await openBoard(t, three());
  await board.tool('text');
  await board.tap([60, 220]);
  await board.words.fill('很长的一行字'.repeat(24));
  await still(t);
  await board.words.fill('短');
  await still(t);
  const [at, page] = [await board.words.boundingBox(), await board.surface.boundingBox()];
  expect(at.x).toBeGreaterThanOrEqual(page.x);
  expect(at.x + at.width).toBeLessThanOrEqual(page.x + page.width);
});

test('an arrow takes words in its middle, and they stay there when it moves', async t => {
  const board = await openBoard(t, pair());
  await board.doubleTap([270, 50]);
  await board.words.type('通过');
  await board.endWords();
  const all = await board.until(elements => labelOf(elements, 'join') !== undefined, 'the arrow has a label');
  const label = byId(all, labelOf(all, 'join')!.id);
  expect(Math.abs(label.x + label.width / 2 - 270)).toBeLessThan(6);
  await board.move([390, 20], [390, 160]);
  const after = await board.until(elements => byId(elements, 'two').y > 100, 'the end moved');
  expect(byId(after, label.id).y).toBeGreaterThan(label.y + 30);
});

test('leaving while words are typed keeps them', async t => {
  const board = await openBoard(t, three());
  await board.doubleTap([60, 40]);
  await board.words.type('没写完');
  await board.leave();
  await board.until(elements => labelOf(elements, 'a')?.originalText === '没写完', 'they are in the file');
});

test('words typed while the file is saved again and again are not cut or doubled', async t => {
  const board = await openBoard(t, three());
  await board.doubleTap([60, 40]);
  let said = '';
  for (const part of ['第一句，', '第二句，', '第三句。']) {
    await board.words.type(part);
    said += part;
    // The field is still open when they are in the file.
    await board.until(elements => labelOf(elements, 'a')?.originalText === said, `"${said}" is saved`);
    await expect(board.words).toHaveValue(said);
    await expect(board.words).toBeFocused();
  }
  await board.endWords();
  await board.until(elements => labelOf(elements, 'a')?.originalText === said, 'all three are there');
});
