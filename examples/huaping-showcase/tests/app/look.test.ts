import { expect, test } from '@lingxia/test';
import { type DrawingElement, FILLS, STROKES, sketch, type TextElement } from '@liulidesign/huaping/schema';
import { type Board, byId, canReadClipboard, isPhone, isTouch, openBoard, pair, still, three } from './board';
import { lightness } from './pixels';

test.configure({ app: 'huaping-showcase', timeout: 120_000, pageHealth: { blank: false, frameGap: false } });

type Fields = Readonly<Record<string, unknown>>;
const fields = async (board: Board, id: string) => byId(await board.until(() => true, ''), id) as unknown as Fields;
const has = (element: Fields, wanted: Fields) => expect(Object.fromEntries(Object.keys(wanted).map(key => [key, element[key]]))).toEqual({ ...wanted });
const drawn = (board: Board, type: string, count = 1) => board.until(all => all.filter(element => element.type === type).length === count, `${count} ${type}`).then(all => all.filter(element => element.type === type).slice(-1)[0] as unknown as Fields);

test('what was drawn with last is there on another board, and after coming back', async t => {
  const first = await openBoard(t, three());
  await first.tool('rectangle');
  await first.style('stroke-red');
  await first.style('fill-pink');
  await first.drag([0, 200], [120, 280]);
  await drawn(first, 'rectangle', 2);
  const second = await openBoard(t, three());
  t.defer(async () => {
    // Later tests expect the look a new person has.
    const last = await openBoard(t, three());
    await last.tool('rectangle');
    await last.style('stroke-ink');
    await last.style('fill-none');
  });
  await second.tool('ellipse');
  await second.drag([0, 200], [120, 280]);
  has(await drawn(second, 'ellipse', 2), { strokeColor: STROKES.red, backgroundColor: FILLS.pink });
});

test('words are readable on a dark fill by themselves, and get a color of their own while they are typed', async t => {
  const board = await openBoard(t, sketch().shape('one', 'rectangle', [0, 0, 180, 100], { text: '甲', backgroundColor: STROKES.ink }).shape('two', 'rectangle', [360, 0, 180, 100]).drawing());
  expect((await fields(board, 'one-text')).strokeColor).toBe('#ffffff');
  await board.doubleTap([450, 50]);
  await board.words.waitFor();
  await board.words.fill('乙');
  // On a phone the keyboard stands where the panel would.
  if (!(await isPhone(t))) {
    await board.part('style-panel-text-blue').click();
    await board.endWords();
    const words = await drawn(board, 'text', 2);
    has(words, { containerId: 'two', strokeColor: STROKES.blue });
  } else await board.endWords();
  await board.tap([20, 90]);
  await expect(board.part('selection')).toBeInViewport();
  await board.style('fill-mint');
  await board.until(all => (byId(all, 'one-text') as unknown as Fields).strokeColor === STROKES.ink, 'they are dark on a light fill');
});

test('words written in a shape without an outline can be read', async t => {
  const board = await openBoard(t, sketch().shape('one', 'rectangle', [0, 0, 180, 100], { strokeColor: 'transparent', backgroundColor: FILLS.mint }).drawing());
  await board.doubleTap([90, 50]);
  await board.words.fill('看得见');
  await board.endWords();
  has(await drawn(board, 'text'), { containerId: 'one', text: '看得见', strokeColor: STROKES.ink });
});

const wordsOf = (all: readonly DrawingElement[], text: string) => all.find((element): element is TextElement => element.type === 'text' && element.text === text)!;

test('words of a dark shape are dark once they stand on the paper, and light again inside', async t => {
  const board = await openBoard(t, sketch().shape('a', 'rectangle', [0, 0, 160, 100], { text: '夜', backgroundColor: STROKES.ink }).drawing());
  const until = (isInside: boolean, strokeColor: string, why: string) => board.until(all => (wordsOf(all, '夜').containerId !== null) === isInside && wordsOf(all, '夜').strokeColor === strokeColor, why);
  await board.tap([20, 90]);
  await board.menu('wordsOut');
  await until(false, STROKES.ink, 'dark on the paper');
  await board.boardAction('selectAll', [60, 230]);
  await board.menu('wordsIn');
  await until(true, '#ffffff', 'light on the dark shape');
});

test('an arrow at words on their own goes to the shape they are given', async t => {
  const board = await openBoard(t, sketch().text('note', '白天', [20, 40]).shape('c', 'diamond', [300, 160, 120, 80]).arrow('join', 'note', 'c').drawing());
  const { x, y, width, height } = wordsOf(await board.until(() => true, ''), '白天');
  await board.tap([x + width / 2, y + height / 2]);
  await board.menu('shapeAround');
  const all = await board.until(elements => wordsOf(elements, '白天').containerId !== null, 'the words have a shape');
  const join = byId(all, 'join');
  expect(join.type === 'arrow' && [join.startBinding?.elementId, join.endBinding?.elementId]).toEqual([wordsOf(all, '白天').containerId, 'c']);
});

test('the words of an arrow are dragged along it, and an undo puts them back', async t => {
  const board = await openBoard(t, sketch(pair()).setText('join', '是').drawing());
  const label = (all: Parameters<Parameters<Board['until']>[0]>[0]) => all.find(element => element.type === 'text' && element.containerId === 'join')!;
  const before = label(await board.until(all => label(all) !== undefined, 'it has words'));
  const middle = [before.x + before.width / 2, before.y + before.height / 2] as const;
  await board.move(middle, [middle[0] - 50, middle[1]]);
  const after = label(await board.until(all => label(all).x < before.x - 30, 'they are further left'));
  expect(Math.abs(after.y - before.y)).toBeLessThan(6);
  await board.undo();
  await board.until(all => Math.abs(label(all).x - before.x) < 1, 'they are in the middle again');
});

test('a line drawn click by click is closed and can be filled', async t => {
  const board = await openBoard(t, three());
  await board.tool('line');
  for (const at of [[0, 160], [120, 160], [60, 240], [0, 160]] as const) await board.tap(at);
  has(await drawn(board, 'line'), { polygon: true });
  await expect(board.part('selection')).toBeInViewport();
  await board.style('fill-sky');
  await board.until(all => all.find(({ type }) => type === 'line')!.backgroundColor === FILLS.sky, 'it is filled');
  await board.choose('line', '边角', '圆角');
  await board.until(all => (all.find(({ type }) => type === 'line') as unknown as Fields).roundness !== null, 'its corners are round');
});

test('what is picked is copied as a picture', async t => {
  const board = await openBoard(t, three());
  const canRead = await canReadClipboard(t);
  await board.tap([60, 40]);
  await board.menu('copyPicture');
  await expect.poll(() => t.app.logic.eval(({ lx }) => lx.clipboard.kinds()), { timeout: 12_000 }).toEqual(['image']);
  await expect(board.part('problem')).toHaveCount(0);
  if (!canRead) return;
  const head = () => t.app.logic.eval(async ({ lx }) => {
    const read = await lx.clipboard.read({ kind: 'image' });
    const item = read.status === 'ok' ? read.items[0] : undefined;
    if (item?.kind !== 'image') return '';
    return String.fromCharCode(...new Uint8Array(await lx.fs.file(item.path).bytes()).subarray(1, 4));
  });
  expect(await head()).toBe('PNG');
});

test('all that is locked is unlocked at once, and what a frame holds is picked together', async t => {
  const drawing = sketch().shape('a', 'rectangle', [20, 40, 120, 80]).shape('b', 'ellipse', [240, 40, 120, 80]).frame('f', '组', { around: ['a', 'b'] }).shape('c', 'diamond', [480, 40, 120, 80]).drawing();
  const board = await openBoard(t, { ...drawing, elements: drawing.elements.map(element => (element.id === 'c' ? { ...element, locked: true } : element)) });
  await board.boardAction('unlockAll', [360, 220]);
  await board.until(all => !byId(all, 'c').locked, 'it is unlocked');
  const { x, y } = byId(await board.until(() => true, ''), 'f');
  await board.tap([x + 1, y + 60]);
  await board.menu('selectInside');
  await board.part('selection-delete').click();
  const left = await board.until(all => all.length === 2, 'both are gone');
  expect(left.map(({ id }) => id).sort()).toEqual(['c', 'f']);
});

test('away from the drawing there is a way back to it', async t => {
  const board = await openBoard(t, three());
  await expect(board.part('back')).toHaveCount(0);
  const { width, height } = await board.surface.boundingBox();
  await board.tool('hand');
  const input = (await isTouch(t)) ? 'touch' : 'mouse';
  for (let i = 0; i < 6 && !(await board.part('back').count()); i++) await t.app.view.scrub(board.surface, { from: [width - 40, height / 2], to: [40, height / 2], input });
  await board.part('back').click();
  await still(t);
  await expect(board.part('back')).toHaveCount(0);
  await expect(board.part('a')).toBeVisible();
});

test('inside an empty shape a finger moves it on a tablet and the paper on a phone, and the mouse draws a box', async t => {
  const board = await openBoard(t, three());
  const [touch, phone] = [await isTouch(t), await isPhone(t)];
  await board.drag([60, 40], [100, 100]);
  await still(t);
  const isMoved = touch && !phone;
  const { x, y } = byId(await board.until(all => byId(all, 'a').y > 40 === isMoved, isMoved ? 'the shape moved' : 'it stayed'), 'a');
  if (isMoved) expect([Math.round(x / 10), Math.round(y / 10)]).toEqual([4, 6]);
  await expect(board.part('selection')).toHaveCount(isMoved ? 1 : 0);
});

test('words are taken out of their shape and given one again, and what is alike is picked together', async t => {
  const board = await openBoard(t, sketch().shape('a', 'rectangle', [0, 0, 120, 80], { text: '收集' }).shape('b', 'rectangle', [200, 60, 120, 80]).shape('c', 'diamond', [420, 160, 120, 80]).drawing());
  const wordOf = (all: readonly DrawingElement[]) => all.find((element): element is TextElement => element.type === 'text')!;
  await board.tap([20, 0]);
  await board.menu('wordsOut');
  expect(wordOf(await board.until(all => wordOf(all).containerId === null, 'the words stand alone')).text).toBe('收集');
  await board.undo();
  await board.until(all => wordOf(all).containerId === 'a', 'they are inside again');
  await board.menu('wordsOut');
  await board.until(all => wordOf(all).containerId === null, 'and out');
  await board.tap([60, 230]);
  await board.tap([200, 80]);
  await board.menu('selectAlike');
  await board.part('selection-delete').click();
  const left = await board.until(all => !all.some(({ type }) => type === 'rectangle'), 'both boxes are gone');
  expect(left.map(({ type }) => type).sort()).toEqual(['diamond', 'text']);
  const { x, y, width, height } = wordOf(left);
  await board.tap([x + width / 2, y + height / 2]);
  await board.menu('shapeAround');
  const made = await board.until(all => wordOf(all).containerId !== null, 'the words have a shape');
  expect(byId(made, wordOf(made).containerId!).width).toBeGreaterThan(wordOf(made).width);
  await board.undo();
  await board.until(all => wordOf(all).containerId === null, 'they stand alone');
  await board.boardAction('selectAll', [60, 230]);
  await board.menu('wordsIn');
  await board.until(all => wordOf(all).containerId === 'c', 'they are in the diamond');
});

test('on a dark page the drawing is light on dark, and the file keeps the colors of a light one', async t => {
  t.defer(() => t.app.view.environment(null));
  await t.app.view.environment({ appearance: 'dark' });
  const board = await openBoard(t, three());
  await board.tool('rectangle');
  await board.drag([0, 180], [120, 260]);
  const [made] = (await board.until(all => all.length === 4, 'it is drawn')).slice(3);
  expect(made.strokeColor).toBe('#1e1e1e');
  await board.style('fill-sky');
  await board.until(all => byId(all, made.id).backgroundColor === FILLS.sky, 'its fill is that of a light page');
  // The paper and that fill as they are drawn: both far darker than what the file says.
  await still(t);
  const [paper, fill] = await lightness(t, [await board.onPage([260, 220]), await board.onPage([60, 220])]);
  expect(paper).toBeLessThan(60);
  expect(fill).toBeLessThan(140);
  expect(fill).toBeGreaterThan(paper + 5);
});
