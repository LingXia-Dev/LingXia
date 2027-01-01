import { expect, test } from '@lingxia/test';
import { sketch } from '@liulidesign/huaping/schema';
import { byId, idsOf, isPhone, isTouch, openBoard, pair, still, three } from './board';

test.configure({ app: 'huaping-showcase', timeout: 120_000, pageHealth: { blank: false, frameGap: false } });

type Fields = Readonly<Record<string, unknown>>;
const fieldsOf = (elements: Parameters<typeof byId>[0], id: string) => byId(elements, id) as unknown as Fields;

test('every choice for a shape is in the file, on what is picked and nothing else', async t => {
  const board = await openBoard(t, three());
  await board.tap([60, 40]);
  await expect(board.part('selection')).toBeInViewport();
  await board.style('fill-mint');
  const before = fieldsOf(await board.until(elements => byId(elements, 'a').backgroundColor === '#b2f2bb', 'it is filled'), 'b');
  for (const [group, row, name, field, value] of [
    ['fill', '填充样式', '交叉线', 'fillStyle', 'cross-hatch'],
    ['line', '线条粗细', '特粗', 'strokeWidth', 4],
    ['line', '线条样式', '点线', 'strokeStyle', 'dotted'],
    ['line', '手绘程度', '潦草', 'roughness', 2],
  ] as const) {
    await board.choose(group, row, name);
    await board.until(elements => fieldsOf(elements, 'a')[field] === value, `${row} is ${name}`);
  }
  await board.choose('line', '边角', '圆角');
  await board.until(elements => fieldsOf(elements, 'a').roundness !== null, 'its corners are round');
  await board.choose('line', '边角', '直角');
  await board.until(elements => fieldsOf(elements, 'a').roundness === null, 'and sharp');
  expect(fieldsOf(await board.until(() => true, ''), 'b')).toEqual(before);
});

test('a color that is typed goes on, and one that is none does not', async t => {
  const board = await openBoard(t, three());
  await board.tap([60, 40]);
  await expect(board.part('selection')).toBeInViewport();
  await board.inStyle('color', async () => {
    await board.part('style-panel-stroke-more').click();
    await board.part('style-panel-stroke-code').click();
    // Half of one stays while it is typed, and changes nothing.
    await board.part('style-panel-stroke-code').type('f');
    await expect(board.part('style-panel-stroke-code')).toHaveValue(/f$/);
    expect(byId(await board.until(() => true, ''), 'a').strokeColor).toBe('#1e1e1e');
    await board.part('style-panel-stroke-code').fill('#12ab9f');
    await board.part('style-panel-stroke-code').press('Enter');
    // The palette lies over the page until it is closed.
    await board.part('style-panel-stroke-code').press('Escape');
  });
  await board.until(elements => byId(elements, 'a').strokeColor === '#12ab9f', 'the color is there');
  await board.undo();
  await board.until(elements => byId(elements, 'a').strokeColor !== '#12ab9f', 'typed letter by letter it is one step');
});

test('how much shows through is dragged, and is one step to undo', async t => {
  const board = await openBoard(t, three());
  await board.tap([60, 40]);
  await expect(board.part('selection')).toBeInViewport();
  await board.inStyle('color', async () => {
    const slider = board.part('style-panel-opacity');
    if (!(await slider.count())) await board.part('style-panel-more').click();
    await slider.scrollIntoView();
    const { width, height } = await slider.boundingBox();
    await t.app.view.scrub(slider, { from: [width - 8, height / 2], to: [width / 2, height / 2] });
  });
  const faint = byId(await board.until(elements => byId(elements, 'a').opacity < 100, 'it is fainter'), 'a').opacity;
  expect(faint).toBeGreaterThan(20);
  expect(faint).toBeLessThan(80);
  await board.undo();
  await board.until(elements => byId(elements, 'a').opacity === 100, 'one undo takes it back');
});

test('an arrow turns at right angles, and takes the ends it is given', async t => {
  const board = await openBoard(t, pair());
  await board.tap([270, 50]);
  await expect(board.part('selection')).toBeInViewport();
  await board.choose('arrow', '箭头类型', '折线');
  await board.until(elements => fieldsOf(elements, 'join').elbowed === true, 'it has right angles');
  await board.choose('arrow', '箭头类型', '曲线');
  await board.until(elements => fieldsOf(elements, 'join').elbowed === false && fieldsOf(elements, 'join').roundness !== null, 'it is bent');
  for (const [end, head, field] of [['startHead', 'circle', 'startArrowhead'], ['endHead', 'triangle', 'endArrowhead'], ['endHead', 'none', 'endArrowhead']] as const) {
    await board.inStyle('arrow', async () => {
      await board.part(`style-panel-${end}`).click();
      await board.part(`style-panel-${end}-${head}`).click();
    });
    await board.until(elements => fieldsOf(elements, 'join')[field] === (head === 'none' ? null : head), `${end} is ${head}`);
  }
  const { startBinding, endBinding } = fieldsOf(await board.until(() => true, ''), 'join') as { startBinding: Fields; endBinding: Fields };
  expect([startBinding.elementId, endBinding.elementId]).toEqual(['one', 'two']);
});

test('words take a font, a size and a side, and their shape keeps them inside', async t => {
  const board = await openBoard(t, pair());
  await board.tap([20, 20]);
  await expect(board.part('selection')).toBeInViewport();
  const label = (elements: Parameters<typeof byId>[0]) => elements.find(element => element.type === 'text' && element.containerId === 'one') as unknown as Fields;
  const before = label(await board.until(() => true, ''));
  await board.choose('text', '文字大小', '特大');
  await board.until(elements => Number(label(elements).fontSize) > Number(before.fontSize), 'the words are larger');
  await board.choose('text', '字体', '代码');
  await board.until(elements => label(elements).fontFamily !== before.fontFamily, 'in another font');
  await board.choose('text', '文字对齐', '左对齐');
  const now = label(await board.until(elements => label(elements).textAlign === 'left', 'at the left'));
  const shape = fieldsOf(await board.until(() => true, ''), 'one') as { x: number; y: number; width: number; height: number };
  expect(Number(now.x)).toBeGreaterThanOrEqual(shape.x);
  expect(Number(now.y) + Number(now.height)).toBeLessThanOrEqual(shape.y + shape.height + 0.5);
});

test('a shape becomes another kind and keeps its words and its arrow', async t => {
  const board = await openBoard(t, pair());
  await board.tap([20, 20]);
  await expect(board.part('selection')).toBeInViewport();
  await board.choose('shape', '形状', '菱形');
  const elements = await board.until(all => byId(all, 'one').type === 'diamond', 'it is a diamond');
  expect(elements.some(element => element.type === 'text' && element.containerId === 'one')).toBe(true);
  expect((fieldsOf(elements, 'join').startBinding as Fields).elementId).toBe('one');
});

test('what is set before drawing is how the next one is drawn', async t => {
  const board = await openBoard(t, three());
  await board.tool('ellipse');
  await board.style('stroke-red');
  if (await isPhone(t)) await board.tool('ellipse');
  await board.drag([20, 180], [90, 230]);
  const drawn = await board.until(elements => elements.length === 4, 'it is drawn');
  expect(drawn.find(element => idsOf([element])[0] === 'own')?.strokeColor).toBe('#e03131');
  expect(drawn.filter(({ strokeColor }) => strokeColor === '#e03131')).toHaveLength(1);
});

test('several that differ say so, and take one look together', async t => {
  const board = await openBoard(t, sketch().shape('a', 'rectangle', [0, 0, 120, 80], { strokeColor: '#e03131' }).shape('b', 'rectangle', [200, 0, 120, 80], { strokeColor: '#1971c2' }).drawing());
  await board.boardAction('selectAll', [60, 200]);
  await expect(board.part('selection')).toBeInViewport();
  await board.inStyle('color', async () => {
    // Neither color is given out as that of both.
    for (const color of ['red', 'blue']) await expect(board.part(`style-panel-stroke-${color}`)).not.toBeChecked();
  });
  await board.style('stroke-green');
  await board.until(elements => new Set(elements.map(({ strokeColor }) => strokeColor)).size === 1, 'both have it');
  await board.undo();
  const back = await board.until(elements => byId(elements, 'a').strokeColor === '#e03131', 'one undo gives both back');
  expect(byId(back, 'b').strokeColor).toBe('#1971c2');
});

test('the color of a line is taken from another shape, and Escape or a press beside it takes none', async t => {
  const board = await openBoard(t, sketch(three()).style('b', { strokeColor: '#2f9e44' }).drawing());
  await board.tap([60, 40]);
  await expect(board.part('selection')).toBeInViewport();
  if (!(await isTouch(t))) {
    await board.takeColor('stroke');
    await board.key('Escape');
    await board.tap([202, 100]);
    await still(t);
    expect(byId(await board.until(() => true, ''), 'a').strokeColor).toBe('#1e1e1e');
    await board.tap([60, 40]);
  }
  await board.takeColor('stroke');
  await board.tap([60, 240]);
  await still(t);
  expect(byId(await board.until(() => true, ''), 'a').strokeColor).toBe('#1e1e1e');
  if (!(await board.part('selection').count())) await board.tap([60, 40]);
  await board.takeColor('stroke');
  await board.tap([202, 100]);
  const after = await board.until(elements => byId(elements, 'a').strokeColor === '#2f9e44', 'it has the color');
  expect(byId(after, 'a').backgroundColor).toBe('transparent');
});

test('a color is taken from another shape with one press, and what was picked stays picked', async t => {
  const drawing = sketch(three()).style('b', { backgroundColor: '#ffd43b' }).drawing();
  const board = await openBoard(t, drawing);
  await board.tap([60, 0]);
  await expect(board.part('selection')).toBeInViewport();
  await board.takeColor('fill');
  await board.tap([260, 100]);
  const after = await board.until(elements => byId(elements, 'a').backgroundColor === '#ffd43b', 'it has the fill');
  expect(byId(after, 'b').backgroundColor).toBe('#ffd43b');
  await board.part('selection-delete').click();
  expect(idsOf(await board.until(elements => elements.length === 2, 'the first is gone'))).toEqual(['b', 'c']);
});
