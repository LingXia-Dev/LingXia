import { test } from 'node:test';
import assert from 'node:assert/strict';
import { FILLS, STROKES, SketchError, applyOps, parseDrawing, serializeDrawing, sketch } from './index.ts';
import { runRecipe } from './recipe.ts';
import { editOps } from '../source/agentEdits.ts';

const make = () => sketch().shape('a', 'rectangle', [0, 0, 120, 60], { text: 'A', link: 'https://example.com' }).frame('f', 'Frame', [200, -20, 200, 120]).shape('b', 'ellipse', [240, 0, 120, 60]).arrow('go', 'a', 'b', { text: 'then' }).drawing();

test('a sketch is the same each time, and a file any app that knows the format opens', () => {
  assert.equal(serializeDrawing(make()), serializeDrawing(make()));
  const { drawing, problems } = parseDrawing(serializeDrawing(make()));
  assert.deepEqual(problems, []);
  assert.deepEqual(drawing.elements, make().elements);
});

test('words, names, links and arrows end up where the format keeps them', () => {
  const by = Object.fromEntries(make().elements.map(element => [element.id, element]));
  assert.equal(by['a-text'].containerId, 'a');
  assert.equal(by.a.link, 'https://example.com');
  assert.equal(by.f.name, 'Frame');
  assert.equal(by.b.frameId, 'f');
  assert.deepEqual([by.go.startBinding.elementId, by.go.endBinding.elementId], ['a', 'b']);
  assert.equal(by['go-text'].containerId, 'go');
});

test('inserting a template twice gives each copy its own group, frame, labels and arrows', () => {
  const picture = { id: 'photo', mimeType: 'image/png', dataUrl: 'data:image/png;base64,AA==', width: 20, height: 10 };
  const other = { ...picture, id: 'photo-2', dataUrl: 'data:image/png;base64,Ag==' };
  const template = sketch(make()).group(['a', 'b']).image('p', picture, [10, 150, 20, 10]).image('q', other, [50, 150, 20, 10]).drawing();
  const base = sketch().image('first', { ...picture, dataUrl: 'data:image/png;base64,AQ==' }, [0, 0, 20, 10]).drawing();
  const plan = sketch(base).insert(template).insert(template, { at: [500, 200] });
  const { drawing, problems } = applyOps(base, plan.ops());
  assert.deepEqual(problems, []);
  const [first, ...added] = drawing.elements;
  assert.equal(first.id, 'first');
  assert.equal(new Set([...template.elements, ...added].map(each => each.id)).size, template.elements.length * 3);
  const groups = new Set([by(template).a.groupIds[0]]);
  for (const [copy, x, y] of [[added.slice(0, template.elements.length), 0, -20], [added.slice(template.elements.length), 500, 200]]) {
    const of = type => copy.find(each => each.type === type);
    const [a, b, arrow, frame] = ['rectangle', 'ellipse', 'arrow', 'frame'].map(of);
    assert.deepEqual([a.x, frame.y, b.frameId], [x, y, frame.id]);
    assert.deepEqual([arrow.startBinding.elementId, arrow.endBinding.elementId], [a.id, b.id]);
    assert.equal(copy.find(each => each.originalText === 'then').containerId, arrow.id);
    assert.ok(a.boundElements.some(each => each.id === arrow.id));
    assert.deepEqual(a.groupIds, b.groupIds);
    groups.add(a.groupIds[0]);
    const photos = copy.filter(each => each.type === 'image');
    assert.deepEqual(photos.map(each => drawing.files[each.fileId].dataURL), [picture.dataUrl, other.dataUrl]);
  }
  assert.equal(groups.size, 3);
  assert.equal(drawing.files[first.fileId].dataURL, base.files.photo.dataURL);
  assert.deepEqual(sketch(base).insert(sketch().drawing()).ops(), []);
  assert.throws(() => sketch().insert(template, { at: [Infinity, 0] }), /insert.*at/);
});

test('a prefixed copy can be edited and connected by name in the same step', () => {
  const base = make();
  const plan = sketch(base).insert(base, { prefix: 'b-', at: [800, 20] }).setText('b-a', 'Copy').arrow('next', 'b', 'b-a');
  const { drawing, problems } = applyOps(base, plan.ops());
  assert.deepEqual(problems, []);
  const copy = by(drawing);
  assert.equal(copy['b-a-text'].originalText, 'Copy');
  assert.equal(copy['b-b'].frameId, 'b-f');
  assert.equal(copy['b-go'].startBinding.elementId, 'b-a');
  assert.equal(copy.next.endBinding.elementId, 'b-a');
  assert.throws(() => plan.insert(base, { prefix: 'b-' }), /b-a/);
  assert.throws(() => sketch().text('b-go-text', 'Here', [0, 0]).insert(base, { prefix: 'b-' }), /b-go-text/);
});

test('a prefixed copy cannot join a group already on the board', () => {
  const pair = sketch().text('one', 'One', [0, 0]).text('two', 'Two', [0, 40]).group(['one', 'two']).drawing();
  const copy = sketch().insert(pair, { prefix: 'b-' }).drawing();
  const group = 'b-' + pair.elements[0].groupIds[0];
  assert.equal(copy.elements[0].groupIds[0], group);
  const renamed = { ...copy, elements: copy.elements.map(element => ({ ...element, id: 'other-' + element.id })) };
  assert.throws(() => sketch(renamed).insert(pair, { prefix: 'b-' }), error => error.message.includes(group));
});

test('paper and app data survive the edit and the file, and null clears the data', () => {
  const base = make();
  const plan = sketch(base).setCustomData('a', { owner: 'Ada' }).background(FILLS.sky).move('b', 4, 0);
  const { drawing } = parseDrawing(serializeDrawing(applyOps(base, plan.ops()).drawing));
  assert.deepEqual(by(drawing).a.customData, { owner: 'Ada' });
  assert.equal(drawing.appState.viewBackgroundColor, FILLS.sky);
  const clear = sketch(drawing).setCustomData('a', null);
  assert.equal(by(applyOps(drawing, clear.ops()).drawing).a.customData ?? null, null);
  assert.throws(() => plan.setCustomData('a', { date: new Date() }), /customData/);
});

test('labels start aligned and standalone words wrap at a point or beside a shape', () => {
  const words = 'One two three four five';
  const label = { text: 'Yes', textAlign: 'right', verticalAlign: 'bottom' };
  const plan = sketch().shape('a', 'ellipse', [0, 0, 160, 100], label).arrow('go', 'a', [300, 0], label)
    .text('t', words, [0, 300], { width: 70 }).text('u', words, { place: { side: 'left', of: 'a' } }, { width: 70 });
  const items = by(plan.drawing());
  for (const id of ['a-text', 'go-text']) assert.deepEqual([items[id].textAlign, items[id].verticalAlign], ['right', 'bottom']);
  for (const id of ['t', 'u']) {
    assert.equal(items[id].width, 70);
    assert.match(items[id].text, /\n/);
  }
});

test('an arrow to nothing is a mistake in the code, and says so', () => {
  assert.throws(() => sketch().arrow('go', 'a', 'b'), /there is no "a"/);
});

test('a pen stroke through a few points runs through all of them', () => {
  const through = [[10, 60], [20, 30], [35, 15], [45, 40], [55, 62]];
  const [stroke] = sketch().pen('p', through).drawing().elements;
  assert.ok(stroke.points.length > through.length);
  for (const [x, y] of through) assert.ok(stroke.points.some(([dx, dy]) => Math.hypot(stroke.x + dx - x, stroke.y + dy - y) < 4), `near ${x}, ${y}`);
});

const by = drawing => Object.fromEntries(drawing.elements.map(element => [element.id, element]));
const fails = (work, code, id) => assert.throws(work, error => error instanceof SketchError && error.code === code && error.elementId === id && error.message.includes(`"${id}"`));

test('a sketch goes on from a drawing, and says what changed in it', () => {
  const before = make();
  const plan = sketch(before).move('a', 0, 100).setText('a', 'Start').style(['b'], { strokeColor: '#e03131' }).remove('f').line('under', [[0, 300], [200, 300]]);
  const { drawing, problems } = applyOps(before, plan.ops());
  assert.deepEqual(problems, []);
  const [was, now] = [by(before), by(drawing)];
  assert.deepEqual([now.a.y, now['a-text'].originalText, now.b.strokeColor, now.f, now.b.frameId ?? null, now.under.type], [was.a.y + 100, 'Start', '#e03131', undefined, null, 'line']);
  assert.ok(now.go.points.at(-1)[1] < 0, 'the arrow follows');
  assert.deepEqual(drawing.elements.map(({ id }) => id), plan.drawing().elements.map(({ id }) => id));
  assert.deepEqual(sketch(before).ops(), []);
});

test('beside something, a shape needs no numbers and stands clear', () => {
  const drawing = sketch(make()).shape('c', 'diamond', { place: { side: 'bottom', of: 'a' } }).text('t', 'A note', { place: { side: 'left', of: 'a' } }).drawing();
  const { a, c, t } = by(drawing);
  assert.ok(c.y >= a.y + a.height);
  assert.deepEqual([c.width, c.height], [180, 120]);
  assert.ok(t.x + t.width <= a.x);
});

test('a frame goes around what it is told to hold, labels too', () => {
  const { box, a, b } = by(sketch().shape('a', 'rectangle', [0, 0, 120, 60], { text: 'A' }).shape('b', 'ellipse', [240, 0, 120, 60]).shape('c', 'ellipse', [900, 0, 120, 60]).frame('box', 'Both', { around: ['a', 'b'] }).drawing());
  assert.deepEqual([box.name, a.frameId, b.frameId], ['Both', 'box', 'box']);
  assert.ok(box.x < 0 && box.x + box.width > 360 && box.x + box.width < 900);
});

test('a picture brings its bytes once, and the app’s own values are kept', () => {
  const picture = { id: 'p1', mimeType: 'image/png', dataUrl: 'data:image/png;base64,AA==', width: 640, height: 320 };
  const plan = sketch(make()).image('one', picture, { place: { side: 'bottom', of: 'a' } }, { customData: { row: 7 } }).image('two', picture, [0, 600, 100, 50]);
  const { drawing } = applyOps(make(), plan.ops());
  const { one, two } = by(drawing);
  assert.deepEqual([one.width, one.height, two.width, one.customData], [320, 160, 100, { row: 7 }]);
  assert.deepEqual(Object.keys(drawing.files), ['p1']);
  assert.deepEqual(by(parseDrawing(serializeDrawing(drawing)).drawing).one.customData, { row: 7 });
});

test('a mistake names the element it is about', () => {
  const plan = () => sketch(make());
  fails(() => plan().move(['a', 'gone'], 1, 1), 'NO_ELEMENT', 'gone');
  fails(() => plan().shape('a', 'ellipse', [0, 0, 1, 1]), 'BAD_ELEMENT', 'a');
  fails(() => plan().shape('n', 'ellipse', [0, 0, NaN, 1]), 'BAD_OP', 'n');
  fails(() => plan().shape('n', 'ellipse', [0, 0, 10, 10], { hue: 'red' }), 'BAD_OP', 'n');
  fails(() => plan().shape('n', 'ellipse', { place: { side: 'bottom', of: 'gone' } }), 'NO_ELEMENT', 'gone');
  fails(() => plan().line('n', [[0, 0]]), 'BAD_OP', 'n');
  const locked = applyOps(make(), [{ op: 'update', id: 'b', set: { locked: true } }]).drawing;
  fails(() => sketch(locked).remove('b'), 'LOCKED_ELEMENT', 'b');
});

const two = () => sketch().shape('a', 'rectangle', [0, 0, 180, 80]).shape('b', 'rectangle', [300, 200, 180, 80]);
const endsOf = plan => {
  const { x, y, points } = plan.drawing().elements.find(({ id }) => id === 'go');
  return [points[0], points.at(-1)].map(([dx, dy]) => [Math.round(x + dx), Math.round(y + dy)]);
};

test('an arrow leaves and arrives by the side it is told, straight or in right angles', () => {
  for (const elbowed of [false, true]) {
    assert.deepEqual(endsOf(two().arrow('go', { id: 'a', side: 'bottom' }, { id: 'b', side: 'left' }, { elbowed })), [[90, 86], [294, 240]]);
    assert.deepEqual(endsOf(two().arrow('go', { id: 'a', side: 'left' }, { id: 'b', side: 'top' }, { elbowed })), [[-6, 40], [390, 194]], 'also by one that faces away');
  }
});

test('a side holds when the shape moves', () => {
  const plan = two().arrow('go', { id: 'a', side: 'bottom' }, 'b');
  assert.deepEqual(endsOf(sketch(plan.drawing()).move('a', 0, 40))[0], [90, 126]);
});

test('an arrow may end free at a point', () => {
  const plan = two().arrow('go', { id: 'a', side: 'right' }, [260, 40]);
  assert.deepEqual(endsOf(plan), [[186, 40], [260, 40]]);
  assert.equal(plan.drawing().elements.find(({ id }) => id === 'go').endBinding, null);
  assert.deepEqual(endsOf(sketch().arrow('go', [0, 0], [50, 20])), [[0, 0], [50, 20]]);
});

test('an end that is none says what one is', () => {
  assert.throws(() => two().arrow('go', { id: 'a', side: 'inside' }, 'b'), /"side" is one of top, right, bottom, left/);
  assert.throws(() => two().arrow('go', [0, Number.NaN], 'b'), /an id, at \{ id, side \} or at a point/);
  assert.throws(() => two().arrow('go', 'a', { id: 'a', side: 'top' }), /needs two elements/);
});

test('an option that would not show is refused with those that do', () => {
  const refused = [
    [plan => plan.line('l', [[0, 0], [9, 9]], { endArrowhead: 'arrow' }), /"endArrowhead" does nothing on the line "l"; it takes .*strokeColor/],
    [plan => plan.arrow('go', 'a', 'b', { backgroundColor: '#ffffff' }), /"backgroundColor" does nothing on the arrow/],
    [plan => plan.shape('e', 'ellipse', [0, 0, 9, 9], { rounded: true }), /"rounded" does nothing on the ellipse/],
    [plan => plan.pen('p', [[0, 0], [9, 9]], { strokeStyle: 'dashed' }), /"strokeStyle" does nothing on the pen/],
  ];
  for (const [draw, message] of refused) assert.throws(() => draw(two()), error => error instanceof SketchError && message.test(error.message));
  assert.doesNotThrow(() => two().line('l', [[0, 0], [9, 9]], { rounded: undefined, endArrowhead: undefined }));
});

test('a style has its range, and a font its name', () => {
  const box = options => () => sketch().shape('s', 'rectangle', [0, 0, 90, 90], options);
  assert.throws(box({ opacity: 120 }), /"opacity" must be .*100/);
  assert.throws(box({ fontFamily: 5 }), /"fontFamily" must be one of hand, sans, code/);
  assert.throws(box({ rounded: 'yes' }), /"rounded" must be true or false/);
  const drawing = box({ opacity: 0.5, text: 'x', fontFamily: 'sans' })().drawing();
  assert.deepEqual([drawing.elements[0].opacity, drawing.elements[1].fontFamily], [0.5, 6]);
});

test('an arrow between two that stand beside each other shows on both sides of a word or two', () => {
  for (const side of ['right', 'left', 'bottom', 'top']) {
    const { go, 'go-text': label } = by(sketch().shape('a', 'rectangle', [0, 0, 180, 80]).shape('b', 'diamond', { place: { side, of: 'a' } }).arrow('go', 'a', 'b', { text: 'out of stock' }).drawing());
    const isRow = side === 'right' || side === 'left';
    assert.ok((isRow ? go.width - label.width : go.height - label.height) >= 30, side);
  }
  const { b, c } = by(sketch().shape('a', 'rectangle', [0, 0, 180, 80]).shape('b', 'rectangle', { place: { side: 'right', of: 'a', gap: 300 } }).frame('f', 'F', [0, 400, 600, 400]).shape('c', 'rectangle', { place: { side: 'inside', of: 'f', gap: 50 } }).drawing());
  assert.deepEqual([b.x, c.x, c.y], [480, 50, 450]);
});

test('a label another program colored keeps its color when the words and the outline change', () => {
  const other = JSON.parse(serializeDrawing(sketch().shape('a', 'ellipse', [0, 0, 120, 60], { strokeColor: STROKES.blue, text: 'A' }).drawing()));
  other.elements.find(each => each.containerId === 'a').strokeColor = '#123456';
  const imported = sketch(parseDrawing(other).drawing).setText('a', 'Again').style('a', { strokeColor: STROKES.green });
  assert.equal(by(imported.drawing())['a-text'].strokeColor, '#123456');
});

test('standalone words have one color, with textColor winning in either order', () => {
  const plan = sketch().text('t', 'Hello', [0, 0], { textColor: STROKES.red, strokeColor: STROKES.blue });
  assert.equal(by(plan.drawing()).t.strokeColor, STROKES.red);
  assert.equal(by(plan.style('t', { textColor: STROKES.teal, strokeColor: STROKES.red }).drawing()).t.strokeColor, STROKES.teal);
  assert.equal(by(plan.style('t', { strokeColor: STROKES.blue }).drawing()).t.strokeColor, STROKES.blue);
  assert.throws(() => plan.style('t', { textColor: null }), /standalone text.*outline/);
  assert.throws(() => sketch().text('t', 'Title', [0, 0], { textColor: null }), /textColor/);
});

test('words keep a color of their own when the outline changes, and the others follow it', () => {
  const plan = sketch()
    .shape('stop', 'rectangle', [0, 0, 180, 80], { text: 'Stop', backgroundColor: STROKES.red, textColor: '#ffffff' })
    .shape('note', 'stickynote', [0, 200, 180, 180], { text: 'Later', textColor: STROKES.blue })
    .shape('plain', 'rectangle', [300, 0, 180, 80], { text: 'Plain', strokeColor: STROKES.red })
    .arrow('go', 'stop', 'plain', { text: 'then', strokeColor: STROKES.green, textColor: STROKES.blue });
  const colorOf = drawing => ['stop', 'note', 'plain', 'go'].map(id => by(drawing)[`${id}-text`].strokeColor);
  assert.deepEqual(colorOf(plan.drawing()), ['#ffffff', STROKES.blue, STROKES.red, STROKES.blue]);
  assert.deepEqual(colorOf(plan.style(['stop', 'plain'], { strokeColor: STROKES.teal }).drawing()), ['#ffffff', STROKES.blue, STROKES.teal, STROKES.blue]);
  assert.deepEqual(colorOf(plan.style(['stop', 'plain', 'go'], { textColor: STROKES.teal }).drawing()), [STROKES.teal, STROKES.blue, STROKES.teal, STROKES.teal]);
  plan.style('go', { textColor: null, strokeColor: STROKES.red }).style('note-text', { textColor: null });
  assert.equal(by(plan.drawing())['go-text'].strokeColor, STROKES.red);
  assert.equal(by(plan.drawing())['note-text'].strokeColor, STROKES.ink);
  assert.equal(by(plan.style('go', { strokeColor: STROKES.green }).drawing())['go-text'].strokeColor, STROKES.green);
  const dark = sketch().shape('stop', 'rectangle', [0, 0, 180, 80], { text: 'Stop', backgroundColor: '#1e1e1e' });
  const words = drawing => by(drawing)['stop-text'].strokeColor;
  assert.equal(words(dark.drawing()), '#ffffff', 'dark words on a dark fill cannot be read');
  assert.equal(words(dark.style('stop', { backgroundColor: FILLS.sky }).drawing()), STROKES.ink);
  assert.equal(words(dark.style('stop', { backgroundColor: FILLS.sky, strokeColor: STROKES.red }).drawing()), STROKES.red);
  assert.throws(() => sketch().shape('s', 'rectangle', [0, 0, 90, 90], { textColor: '#ffffff' }), /no "text" for "textColor"/);
  assert.throws(() => sketch().shape('f', 'frame', [0, 0, 90, 90], { text: 'F' }), /a frame is `frame\(id, name, box\)`/);
});

test('what no board could draw is refused with what it takes', () => {
  const box = [0, 0, 90, 90];
  const picture = { id: 'p1', mimeType: 'image/png', dataUrl: 'https://example.com/p.png', width: 64, height: 32 };
  const refused = [
    [() => sketch().shape('s', 'rectangle', box, { strokeColor: 'red' }), /"strokeColor" must be hex, such as STROKES\.red .* not "red"/],
    [() => two().style('a', { backgroundColor: 'sky' }), /"backgroundColor" must be hex, such as FILLS\.sky/],
    [() => two().shape('s', 'rectangle', { place: { side: 'outside', of: 'a' } }), /cannot be placed "outside"; "side" is one of top, right, bottom, left, inside/],
    [() => two().shape('s', 'rectangle', { place: { side: 'bottom', of: 'a', gap: -1 } }), /"gap" is a number from 0/],
    [() => sketch().shape('s', 'box', box), /no shape "box" .* one of rectangle/],
    [() => sketch().shape('s', 'rectangle'), /needs a box of \[x, y, width, height\], or \{ place/],
    [() => two().shape('s', 'rectangle', { place: { side: 'bottom', of: 'a' }, width: -5 }), /"width" and "height" are numbers from 0/],
    [() => sketch().shape('s', 'text', box), /no shape "text" .* one of rectangle/],
    [() => sketch().shape('s', 'rectangle', box, { text: 12 }), /words of "s" must be text, "" for none, not 12/],
    [() => sketch().shape(5, 'rectangle', box), /an id is text of your own, .* not 5/],
    [() => sketch().text('t', undefined, [0, 0]), /words of "t" must be text/],
    [() => sketch().text('t', 'hi', { x: 10, y: 20 }), /"t" needs a point \[x, y\], or \{ place/],
    [() => sketch().text('t', 'hi'), /"t" needs a point \[x, y\], or \{ place/],
    [() => two().setText('b', undefined), /words of "b" must be text, "" for none, not undefined/],
    [() => two().frame('f', 'F'), /"f" needs a box/],
    [() => two().line('l', [0, 0, 90, 90]), /"l" needs two points or more, each \[x, y\]/],
    [() => two().line('l', [{ x: 0, y: 0 }, { x: 9, y: 9 }]), /"l" needs two points or more, each \[x, y\]/],
    [() => two().pen('p'), /"p" needs points, each \[x, y\]/],
    [() => sketch().image('i', picture, box), /starts with "data:image\/".*readImage/],
    [() => two().move('a', Number.NaN, 0), /cannot be moved by NaN, 0/],
    [() => two().remove(undefined), /an id or a list of ids, not undefined/],
    [() => two().style('a', { color: '#ff0000' }), /there is no "color"; it takes strokeColor/],
    [() => sketch('{}'), /goes on from a drawing/],
  ];
  for (const [draw, message] of refused) assert.throws(draw, error => error instanceof SketchError && (assert.match(error.message, message), true));
});

test('one sketch of many calls gives what a new one for each call gives', () => {
  const calls = [
    plan => plan.shape('c', 'diamond', { place: { side: 'bottom', of: 'a' } }, { text: 'Is it so, or is it not?' }),
    plan => plan.arrow('down', 'a', { id: 'c', side: 'top' }, { text: 'and', elbowed: true }).arrow('back', 'c', 'b'),
    plan => plan.setText('b', 'More words than the shape has room for, so that it grows'),
    plan => plan.shape('far', 'stickynote', [2000, 0, 180, 180], { text: 'Far' }).text('t', 'Free', [210, 0]),
    plan => plan.move('c', 40, 200).move('f', 0, -300),
    plan => plan.frame('g', 'New', { around: ['a', 'c'] }).frame('h', 'Round the far one', [1900, -100, 400, 400]),
    plan => plan.style(['a', 'go'], { strokeColor: STROKES.red, fontSize: 30 }).setText('a', ''),
    plan => plan.remove(['c', 'h']).setText('a', 'A again').remove('f'),
  ];
  const start = parseDrawing(serializeDrawing(make())).drawing;
  const plan = sketch(start);
  let drawing = start;
  for (const [i, call] of calls.entries()) {
    drawing = call(sketch(drawing)).drawing();
    assert.deepEqual(call(plan).drawing(), drawing, `call ${i}`);
  }
  const redone = applyOps(start, plan.ops());
  assert.deepEqual(redone.problems, []);
  assert.deepEqual(redone.drawing.elements.map(({ id, x, y }) => [id, x, y]), drawing.elements.map(({ id, x, y }) => [id, x, y]));
});

test('a call reads what it is about, not the whole drawing', () => {
  let reads = 0;
  const { drawing } = parseDrawing(serializeDrawing(two().shape('far', 'rectangle', [3000, 0, 180, 80]).drawing()));
  const watched = drawing.elements.map(element => (element.id === 'far' ? { ...element, get isDeleted() { return reads++, false; } } : element));
  const plan = sketch({ ...drawing, elements: watched }).shape('c', 'rectangle', [0, 400, 180, 80]);
  reads = 0;
  plan.shape('d', 'rectangle', [300, 400, 180, 80], { text: 'D' }).arrow('go', 'a', 'd').move('a', 0, 20).setText('d', 'Done').style('d', { opacity: 50 }).remove('c');
  assert.equal(reads, 0);
});

test('an agent reads what a field takes when it wrote something else', () => {
  const drawing = two().drawing();
  const answers = [
    [{ do: 'update', id: 'a', strokeColor: 'red' }, /"red"; it is hex/],
    [{ do: 'update', id: 'a', strokeWidth: 3 }, /one of 1, 2, 4/],
    [{ do: 'update', id: 'a', opacity: 200 }, /a number from 0 to 100/],
    [{ do: 'delete', ids: 'a' }, /a list of at least one id: \["a"\]/],
    [{ do: 'order', ids: ['a'], to: 'top' }, /one of front, forward, backward, back/],
    [{ do: 'move', ids: ['a'], place: { side: 'bottom', of: 'b', gap: -5 } }, /"gap" must be 0 or more/],
  ];
  for (const [edit, message] of answers) assert.match(editOps(drawing, [edit]).problems[0].message, message);
});

test('a recipe of an edit does all it does at once', () => {
  const plan = two();
  runRecipe(it => it.move('a', 5, 0), plan);
  assert.equal(by(plan.drawing()).a.x, 5);
  assert.throws(() => runRecipe(async it => it.move('a', 5, 0), plan), /cannot wait for anything; get what it needs first/);
});
