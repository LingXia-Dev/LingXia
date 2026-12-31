import { test } from 'node:test';
import assert from 'node:assert/strict';
import { applyOps, emptyDrawing, sketch } from '../schema/index.ts';
import { isHit } from '../geometry/outline.ts';
import { leastWidth, roughMeter } from '../geometry/text.ts';
import { middleOf, rotated } from '../geometry/box.ts';
import { opsBetween } from '../schema/ops.ts';
import { advance, advanceStroke, begin, colorAt, finish, liveOf } from './act.ts';
import { DEFAULT_STYLE, newLinear, newStroke } from './create.ts';
import { addOps, copied, moveOps, movedElements, reshapeOps, resizedElements, resizeOps, steppedOnly, turnedElements, withoutPoints } from './edit.ts';
import { draggedBox, handlesOf, selectionOf } from './handles.ts';
import { flowInto, grownFrom } from './grow.ts';
import { lineOf, newPath, withPoint } from './path.ts';
import { byId, flow, labeled, run, shape } from '../testing/make.mjs';

const boardOf = (drawing, selected, more = {}) => ({ drawing, selected: new Set(selected), scope: null, tool: 'select', style: DEFAULT_STYLE, zoom: 1, isCoarse: false, meter: roughMeter, ...more });
const pointsOf = ({ x, y, points }) => points.map(([dx, dy]) => [Math.round(x + dx), Math.round(y + dy)]);
const at = point => ({ point, isFree: true });

test('the end of a line goes where it is dragged, and what someone else changed meanwhile stays', () => {
  const line = { ...newLinear('line', [[0, 0], [200, 100]]), id: 'line' };
  const drawing = run(emptyDrawing(), addOps(emptyDrawing(), [line], roughMeter));
  const act = advance(boardOf(drawing, ['line']), begin(boardOf(drawing, ['line']), at([200, 100])), at([240, 120]));
  const recolored = run(drawing, [{ op: 'update', id: 'line', set: { strokeColor: '#e03131' } }]);
  const next = byId(run(recolored, finish(boardOf(recolored, ['line']), act).ops), 'line');
  assert.equal(next.strokeColor, '#e03131');
  assert.deepEqual(pointsOf(next), [[0, 0], [240, 120]]);
  assert.equal(liveOf(boardOf(recolored, ['line']), act).elements[0].strokeColor, '#e03131');
  const gone = run(drawing, [{ op: 'delete', ids: ['line'] }]);
  assert.deepEqual(finish(boardOf(gone, ['line']), act).ops, [], 'a line that was taken away does not come back');
});

test('the middle stretch of a right-angled arrow is dragged sideways, and stays there when a shape moves', () => {
  let drawing = run(emptyDrawing(), addOps(emptyDrawing(), [shape('a', 'rectangle', 0, 0, 100, 60), shape('b', 'rectangle', 400, 200, 100, 60)], roughMeter));
  const drawn = advance(boardOf(drawing, [], { tool: 'arrow', style: { ...DEFAULT_STYLE, elbowed: true } }), begin(boardOf(drawing, [], { tool: 'arrow', style: { ...DEFAULT_STYLE, elbowed: true } }), { point: [100, 30] }), { point: [400, 230] });
  drawing = run(drawing, finish(boardOf(drawing, [], { tool: 'arrow' }), drawn).ops);
  const { id } = drawing.elements.at(-1);
  const stretch = handlesOf(drawing.elements, new Set([id]), 1, false).find(({ handle }) => handle.kind === 'stretch');
  const [x, y] = stretch.at;
  const board = boardOf(drawing, [id]);
  drawing = run(drawing, finish(board, advance(board, begin(board, at([x, y])), at([x + 70, y + 15]))).ops);
  const inner = arrow => pointsOf(arrow).slice(1, -1);
  assert.deepEqual(inner(byId(drawing, id)).map(([px]) => px), [Math.round(x + 70), Math.round(x + 70)]);
  assert.equal(byId(drawing, id).fixedSegments.length, 1);
  drawing = run(drawing, moveOps(drawing, ['b'], 0, 60));
  assert.deepEqual(inner(byId(drawing, id)).map(([px]) => px), [Math.round(x + 70), Math.round(x + 70)]);
  assert.equal(byId(drawing, id).endBinding.elementId, 'b');
});

test('a line that comes back to its first point is a shape that can be filled', () => {
  const ground = { drawing: emptyDrawing(), style: DEFAULT_STYLE, reach: 9, meter: roughMeter };
  let path = newPath('line', [0, 0], DEFAULT_STYLE);
  for (const point of [[100, 0], [100, 100]]) ({ path } = withPoint(ground, path, point));
  assert.ok(!lineOf(ground, path).polygon);
  const closed = withPoint(ground, path, [2, 3]);
  assert.ok(closed.isDone);
  assert.equal(lineOf(ground, closed.path).polygon, true);
});

test('a marquee takes a group whole, and thousands of shapes at once', () => {
  const many = Array.from({ length: 4000 }, (_, i) => ({ ...shape(`s${i}`, 'rectangle', (i % 80) * 20, Math.floor(i / 80) * 20, 10, 10), groupIds: i < 2000 ? [`g${i % 2}`] : [] }));
  const { drawing } = applyOps(emptyDrawing(), addOps(emptyDrawing(), many, roughMeter));
  const board = boardOf(drawing, []);
  const take = to => finish(board, advance(board, begin(board, { point: [-5, -5] }), { point: to })).selected;
  const started = process.cpuUsage();
  assert.equal(take([2000, 2000]).size, 4000);
  assert.ok(process.cpuUsage(started).user < 2_000_000);
  assert.equal(take([12, 12]).size, 1000, 'one of a group brings the others');
});

test('a pen that goes around things picks what is mostly inside, and one that goes across draws a box', () => {
  const stroke = { ...newStroke([[300, 40], [340, 60], [380, 40]], [], DEFAULT_STYLE, 0.5), id: 'ink' };
  const drawing = run(emptyDrawing(), addOps(emptyDrawing(), [shape('a', 'rectangle', 0, 0, 100, 60), shape('b', 'rectangle', 60, 200, 100, 60), shape('c', 'rectangle', 600, 0, 100, 60), stroke], roughMeter));
  const board = boardOf(drawing, []);
  const go = (points, more = { isPen: true }) => {
    let act = begin(board, { point: points[0], ...more });
    for (const point of points.slice(1)) act = advance(board, act, { point, ...more });
    return { live: liveOf(board, act), selected: [...finish(board, act).selected].sort() };
  };
  // Around the first and the stroke, cutting a corner off the first and touching the one below.
  const around = [[-20, 90], [-20, -20], [200, -40], [420, -10], [420, 90], [250, 110], [120, 210], [0, 110]];
  assert.deepEqual(go(around).selected, ['a', 'ink']);
  assert.ok(go(around).live.loop && !go(around).live.marquee);
  assert.deepEqual(go(around, { altKey: true }).selected, ['a', 'ink'], 'with Alt a mouse does too');
  assert.equal(go(around, {}).live.loop, undefined);
  const across = [[-20, -20], [200, 60], [450, 120]];
  assert.deepEqual([go(across).selected, go(across).live.loop], [['a', 'ink'], undefined]);
  assert.deepEqual(go([[-20, 150], [300, 152], [-10, 151]]).selected, [], 'out and back is no loop');
});

test('while several are picked a finger goes around things too, and what was picked stays', () => {
  const drawing = run(emptyDrawing(), addOps(emptyDrawing(), [shape('a', 'rectangle', 0, 0, 100, 60), shape('b', 'rectangle', 60, 200, 100, 60), shape('c', 'rectangle', 600, 0, 100, 60)], roughMeter));
  const go = (points, more) => {
    const board = boardOf(drawing, ['c'], { isCoarse: true, ...more });
    let act = begin(board, { point: points[0], isFinger: true });
    for (const point of points.slice(1)) act = advance(board, act, { point, isFinger: true });
    return { live: liveOf(board, act), selected: [...finish(board, act, 1).selected].sort() };
  };
  const around = [[-40, 110], [-40, -40], [200, -40], [200, 110], [0, 120]];
  const looped = go(around, { isAdding: true });
  assert.deepEqual(looped.selected, ['a', 'c']);
  assert.ok(looped.live.loop && !looped.live.marquee);
  assert.ok(go(around, {}).live.marquee, 'without it the same way is a box');
  const across = go([[-40, -40], [100, 100], [240, 290]], { isAdding: true });
  assert.deepEqual([across.selected, across.live.loop], [['a', 'b', 'c'], undefined], 'and straight across it is one with it as well');
});

/** A line of these points, selected alone, with some of them picked. */
const onLine = (points, picked, more = {}, type = 'line') => {
  const { set = {}, others = [], ...rest } = more;
  const line = { ...newLinear(type, points), id: 'line', ...set };
  const drawing = run(emptyDrawing(), addOps(emptyDrawing(), [...others, line], roughMeter));
  return boardOf(drawing, ['line'], { points: picked, ...rest });
};
const pull = (board, from, to, more = {}) => advance(board, begin(board, { ...at(from), ...more }), { ...at(to), ...more });
const lineAfter = (board, act) => byId(run(board.drawing, finish(board, act).ops), 'line');
const ZIGZAG = [[0, 0], [100, 80], [200, 0], [300, 80]];

test('Shift and a press picks a point or lets it go, and does not touch the line', () => {
  for (const zoom of [1, 0.5, 3]) {
    const press = picked => {
      const board = onLine(ZIGZAG, picked, { zoom });
      return finish(board, begin(board, { ...at([100, 80]), shiftKey: true }), 2);
    };
    assert.deepEqual(press(undefined), { ops: [], points: [1] });
    assert.deepEqual(press([3]), { ops: [], points: [3, 1] });
    assert.deepEqual(press([3, 1]), { ops: [], points: [3] });
  }
  const trembling = onLine(ZIGZAG, [3]);
  assert.deepEqual(finish(trembling, pull(trembling, [100, 80], [101, 81], { shiftKey: true })).points, [3, 1]);
  const locked = onLine(ZIGZAG, undefined, { set: { locked: true } });
  assert.equal(finish(locked, begin(locked, { ...at([100, 80]), shiftKey: true })).points, undefined);
});

test('while several are picked a tap picks a point, and a place between two adds none', () => {
  const board = onLine(ZIGZAG, undefined, { isAdding: true, isCoarse: true });
  const tapped = point => finish(board, begin(board, { ...at(point), isFinger: true }), 1);
  assert.deepEqual(tapped([106, 84]).points, [1]);
  assert.equal(tapped([150, 40]).points, undefined);
  assert.deepEqual(tapped([150, 40]).ops, []);
  const near = { ...shape('box', 'rectangle', 310, 40, 120, 80), backgroundColor: '#a5d8ff' };
  const beside = onLine(ZIGZAG, undefined, { isAdding: true, isCoarse: true, others: [near] });
  assert.deepEqual([...finish(beside, begin(beside, { ...at([318, 80]), isFinger: true }), 1).selected].sort(), ['box', 'line'], 'a tap in a shape beside the end is for the shape');
});

test('picked points go the same way together, and another goes alone', () => {
  const board = onLine(ZIGZAG, [1, 3]);
  assert.deepEqual(pointsOf(lineAfter(board, pull(board, [100, 80], [110, 120]))), [[0, 0], [110, 120], [200, 0], [310, 120]]);
  assert.deepEqual(pointsOf(lineAfter(board, pull(board, [200, 0], [220, -40]))), [[0, 0], [100, 80], [220, -40], [300, 80]]);
  // Alone the point would be let go on its neighbor here.
  assert.equal(lineAfter(board, pull(board, [100, 80], [198, 3])).points.length, 4, 'none of several is given up');
  const { ops } = finish(board, begin(board, at([100, 80])));
  assert.deepEqual(ops, [], 'a press alone moves nothing');
  const grid = onLine(ZIGZAG, [1, 3], { grid: 20 });
  assert.deepEqual(pointsOf(lineAfter(grid, advance(grid, begin(grid, { point: [100, 80] }), { point: [113, 117] }))), [[0, 0], [120, 120], [200, 0], [320, 120]], 'the one in hand goes to the grid');
});

test('one pressed with Shift and dragged at once goes with the others, all by the way of the hand', () => {
  const board = onLine(ZIGZAG, [3]);
  const act = pull(board, [106, 86], [106, 126], { shiftKey: true });
  assert.deepEqual(pointsOf(lineAfter(board, act)), [[0, 0], [100, 120], [200, 0], [300, 120]], 'where in the handle it is held does not matter');
  assert.deepEqual(finish(board, act).points, [3, 1]);
  const first = onLine(ZIGZAG, undefined);
  assert.equal(finish(first, pull(first, [100, 80], [100, 120], { shiftKey: true })).points, undefined, 'there is nothing to go with');
});

test('while several are picked only a picked point is dragged: elsewhere beside the line one goes around things', () => {
  const finger = { isFinger: true };
  const board = onLine(ZIGZAG, [1], { isAdding: true, isCoarse: true, others: [shape('box', 'rectangle', -90, 40, 40, 40)] });
  const way = [[-18, -6], [-110, 20], [-110, 100], [-30, 100], [-20, 0]];
  let act = begin(board, { ...at(way[0]), ...finger });
  for (const point of way.slice(1)) act = advance(board, act, { ...at(point), ...finger });
  assert.equal(act.kind, 'marquee');
  const { ops, selected } = finish(board, act);
  assert.deepEqual([ops, [...selected].sort()], [[], ['box', 'line']]);
  assert.deepEqual(pointsOf(lineAfter(board, pull(board, [100, 80], [100, 120], finger))), [[0, 0], [100, 120], [200, 0], [300, 80]]);
});

test('a point dragged while the line gets more or fewer leaves the line as it has become', () => {
  const board = onLine(ZIGZAG, undefined);
  const act = pull(board, [100, 80], [100, 160]);
  const line = byId(board.drawing, 'line');
  const later = set => ({ ...board, drawing: { ...board.drawing, elements: [{ ...line, ...set }] } });
  assert.deepEqual(finish(later({ points: line.points.slice(0, 2) }), act).ops, []);
  assert.equal(finish(later({ strokeColor: '#e03131' }), act).ops.length > 0, true, 'another color is no reason to give it up');
});

test('picked points of a turned line move as the hand does', () => {
  const board = onLine(ZIGZAG, undefined, { set: { angle: Math.PI / 2 } });
  const places = handlesOf(board.drawing.elements, board.selected, 1, false).filter(({ handle }) => handle.kind === 'point' && !handle.isNew).map(({ at: place }) => place);
  const moved = { ...board, points: [0, 2] };
  const [x, y] = places[2];
  const next = pointsOf(lineAfter(moved, pull(moved, [x, y], [x + 30, y + 50])));
  assert.deepEqual(next, places.map(([px, py], i) => (i % 2 ? [px, py] : [px + 30, py + 50]).map(Math.round)));
});

test('the one corner where a closed line ends is picked and moved as one', () => {
  const square = [[0, 0], [100, 0], [100, 100], [0, 100], [0, 0]];
  const board = onLine(square, [0, 2]);
  assert.deepEqual(finish(board, begin(board, { ...at([0, 0]), shiftKey: true })).points, [2]);
  assert.deepEqual(pointsOf(lineAfter(board, pull(board, [100, 100], [120, 130]))), [[20, 30], [100, 0], [120, 130], [0, 100], [20, 30]]);
});

test('ends of an arrow among the picked ones are attached and let go as when dragged alone', () => {
  const [left, right] = [shape('left', 'rectangle', 0, 0, 100, 60), shape('right', 'rectangle', 400, 0, 100, 60)];
  const low = shape('low', 'rectangle', 400, 300, 100, 60);
  const board = onLine([[50, 330], [250, 200], [360, 330]], [0, 1, 2], { others: [left, right, low] }, 'arrow');
  const to = (from, by) => advance(board, begin(board, { point: from }), { point: [from[0] + by[0], from[1] + by[1]] });
  const held = lineAfter(board, to([250, 200], [80, 0]));
  assert.deepEqual([held.startBinding, held.endBinding?.elementId], [null, 'low'], 'an end that comes to a shape is on it');
  assert.equal(liveOf(board, to([250, 200], [80, 0])).targetId, 'low');
  const on = { ...board, drawing: run(board.drawing, finish(board, to([250, 200], [80, 0])).ops) };
  const line = byId(on.drawing, 'line');
  const bend = pointsOf(line)[1];
  const off = byId(run(on.drawing, finish(on, advance(on, begin(on, { point: bend }), { point: [bend[0] - 120, bend[1] - 90] })).ops), 'line');
  assert.equal(off.endBinding, null, 'and off it once it is taken away');
  assert.ok(!byId(run(on.drawing, finish(on, advance(on, begin(on, { point: bend }), { point: [bend[0] - 120, bend[1] - 90] })).ops), 'low').boundElements?.some(({ id }) => id === 'line'));
});

test('points are taken out of a line while two are left', () => {
  const line = (points, more) => byId(onLine(points, undefined, more).drawing, 'line');
  assert.deepEqual(pointsOf(withoutPoints(line(ZIGZAG), [1, 3])), [[0, 0], [200, 0]]);
  assert.equal(withoutPoints(line(ZIGZAG), [0, 1, 3]), null);
  const square = line([[0, 0], [100, 0], [100, 100], [0, 100], [0, 0]], { set: { polygon: true } });
  assert.deepEqual(pointsOf(withoutPoints(square, [0])), [[100, 0], [100, 100], [0, 100], [100, 0]], 'a closed one stays closed');
  const opened = withoutPoints(square, [0, 2]);
  assert.deepEqual([pointsOf(opened), opened.polygon], [[[100, 0], [0, 100]], false]);
});

test('from a shape the way back is along the arrow that leads to it', () => {
  const drawing = flow();
  assert.equal(grownFrom(drawing, 'session'), 'login');
  assert.equal(grownFrom(drawing, 'login'), null);
});

test('a shape dragged out of its frame or into one shows as it will land, and the frame that takes it is marked', () => {
  const drawing = run(emptyDrawing(), addOps(emptyDrawing(), [shape('frame', 'frame', 0, 0, 300, 300), shape('box', 'rectangle', 50, 50, 100, 60)], roughMeter));
  assert.equal(byId(drawing, 'box').frameId, 'frame');
  const board = boardOf(drawing, ['box']);
  const drag = (of, from, to) => advance(of, advance(of, begin(of, at(from)), at([from[0] + 9, from[1]])), at(to));
  const out = liveOf(board, drag(board, [100, 80], [500, 80]));
  assert.deepEqual([out.elements.find(({ id }) => id === 'box').frameId, out.frameId], [null, null]);
  const outside = run(drawing, finish(board, drag(board, [100, 80], [500, 80])).ops);
  const next = boardOf(outside, ['box']);
  const back = liveOf(next, drag(next, [500, 80], [110, 80]));
  assert.deepEqual([back.elements.find(({ id }) => id === 'box').frameId, back.frameId], ['frame', 'frame']);
  const onto = boardOf(outside, ['frame']);
  assert.equal(liveOf(onto, drag(onto, [300, 150], [620, 150])).elements.find(({ id }) => id === 'box')?.frameId, 'frame', 'a frame made larger takes what comes to stand in it');
});

test('a new frame around the words of an arrow leaves them with the arrow', () => {
  const drawing = flow();
  const words = { ...shape('words', 'text', 270, 30, 40, 20), containerId: 'arrow', text: 'yes', originalText: 'yes' };
  const labeled = run(drawing, addOps(drawing, [words], roughMeter));
  const { x, y, width, height } = byId(labeled, 'words');
  const framed = run(labeled, addOps(labeled, [shape('frame', 'frame', x - 5, y - 5, width + 10, height + 10)], roughMeter));
  assert.equal(byId(framed, 'words').frameId, null);
});

test('a bend goes when it is pulled straight, dropped on its neighbor or pressed twice', () => {
  const bent = { ...newLinear('arrow', [[0, 0], [100, 80], [200, 0]]), id: 'line' };
  const drawing = run(emptyDrawing(), addOps(emptyDrawing(), [bent], roughMeter));
  const board = boardOf(drawing, ['line']);
  const after = (from, to, taps) => pointsOf(byId(run(drawing, finish(board, to ? advance(board, begin(board, at(from)), at(to)) : begin(board, at(from)), taps).ops), 'line'));
  assert.deepEqual(after([100, 80], [100, 1]), [[0, 0], [200, 0]]);
  assert.deepEqual(after([100, 80], [198, 3]), [[0, 0], [200, 0]]);
  assert.deepEqual(after([100, 80], null, 2), [[0, 0], [200, 0]]);
  assert.deepEqual(after([200, 0], [102, 78]), [[0, 0], [102, 78]]);
  assert.deepEqual(after([100, 80], [100, 40]), [[0, 0], [100, 40], [200, 0]]);
  assert.equal(finish(board, begin(board, at([50, 40])), 2).ops.length, 0, 'the place to add a point is no point yet');
});

test('an arrow drawn out and back again leaves nothing', () => {
  const board = boardOf(emptyDrawing(), [], { tool: 'arrow' });
  const act = advance(board, advance(board, begin(board, at([10, 10])), at([80, 10])), at([11, 10]));
  assert.deepEqual(finish(board, act), { ops: [] });
});

test('a rectangle turns into an ellipse with its words and arrows', () => {
  const drawing = flow();
  const next = run(drawing, reshapeOps(drawing, ['login', 'arrow'], 'ellipse'));
  assert.deepEqual([byId(next, 'login').type, byId(next, 'login').roundness, byId(next, 'arrow').type], ['ellipse', null, 'arrow']);
  assert.equal(byId(next, 'arrow').startBinding.elementId, 'login');
  assert.deepEqual(next.elements.map(({ id }) => id), drawing.elements.map(({ id }) => id));
});

test('the diagram goes on the way it runs', () => {
  assert.deepEqual(flowInto(flow(), 'session'), [1, 0]);
  assert.equal(flowInto(flow(), 'login'), null);
});

const joined = () => run(emptyDrawing(), [{ op: 'add', elements: [
  { ...shape('frame', 'frame', -50, -50, 220, 200), name: 'Steps' },
  { ...shape('a', 'rectangle', 0, 0, 100, 60), frameId: 'frame' },
  shape('b', 'rectangle', 400, 0, 100, 60),
] }]);
const withArrow = (style = DEFAULT_STYLE) => {
  const drawing = joined();
  const board = boardOf(drawing, [], { tool: 'arrow', style });
  const next = run(drawing, finish(board, advance(board, begin(board, { point: [100, 30] }), { point: [400, 30] })).ops);
  return { drawing: run(next, [{ op: 'update', id: next.elements.at(-1).id, set: { frameId: 'frame' } }]), id: next.elements.at(-1).id };
};
const endsOf = (drawing, id) => [byId(drawing, id).startBinding?.elementId, byId(drawing, id).endBinding?.elementId];

test('an arrow stays on both shapes when its frame or one of them moves', () => {
  const { drawing, id } = withArrow();
  for (const moved of [['frame'], ['a', id], ['b', id], ['a', 'b', id]]) {
    const next = run(drawing, moveOps(drawing, moved, 0, 120));
    assert.deepEqual(endsOf(next, id), ['a', 'b'], moved.join());
    const run1 = pointsOf(byId(next, id));
    assert.ok(Math.abs(run1[0][1] - byId(next, 'a').y - 30) < 31 && Math.abs(run1.at(-1)[1] - byId(next, 'b').y - 30) < 31, 'its ends are where they stand');
  }
});

test('an arrow comes off its shapes only when it is pulled away on its own, and a right-angled one never does', () => {
  const drag = ({ drawing, id }, by) => {
    const board = boardOf(drawing, [id]);
    const [[x0, y0], [x1, y1]] = [pointsOf(byId(drawing, id))[0], pointsOf(byId(drawing, id)).at(-1)];
    const from = [x0 + (x1 - x0) * 0.3, y0 + (y1 - y0) * 0.3];
    const act = advance(board, begin(board, at(from)), at([from[0], from[1] + by]));
    return endsOf(run(drawing, finish(board, act).ops), id);
  };
  assert.deepEqual(drag(withArrow(), 8), ['a', 'b']);
  assert.deepEqual(drag(withArrow(), 40), [undefined, undefined]);
  assert.deepEqual(drag(withArrow({ ...DEFAULT_STYLE, elbowed: true }), 40), ['a', 'b']);
});

test('steps of the arrow keys leave an arrow to the shapes it is on', () => {
  const { drawing, id } = withArrow();
  assert.deepEqual(steppedOnly(drawing, [id]), []);
  assert.deepEqual(steppedOnly(drawing, ['a', id]), ['a']);
  assert.deepEqual(steppedOnly(drawing, ['a', 'b', id]), ['a', 'b', id]);
  assert.deepEqual(steppedOnly(drawing, ['frame', id]), ['frame', id]);
});

test('a shape with words is not dragged smaller than they need, and its far side stays', () => {
  const drawing = flow();
  const was = byId(drawing, 'login');
  const text = drawing.elements.find(({ containerId }) => containerId === 'login');
  const least = leastWidth(was, text, roughMeter);
  const selection = { box: { x: was.x, y: was.y, width: was.width, height: was.height }, angle: 0 };
  const box = draggedBox(selection, [-1, 0], [was.width + 50, 0], false, false, width => ({ width: least, height: 1 }));
  assert.deepEqual([box.width, box.x + box.width], [least, was.x + was.width]);
  const next = run(drawing, resizeOps(drawing, ['login'], selection.box, { ...selection.box, width: 1 }, roughMeter));
  assert.ok(byId(next, 'login').width >= least);
  assert.ok(byId(next, text.id).width <= byId(next, 'login').width);
});

test('what a gesture shows on the way is what it leaves, with arrows, words and frames brought along', () => {
  let plan = sketch().frame('area', 'Area', [900, 0, 600, 500]);
  for (let i = 0; i < 12; i++) {
    plan = plan.shape(`s${i}`, ['rectangle', 'ellipse', 'diamond'][i % 3], [(i % 4) * 260, Math.floor(i / 4) * 180, 160, 90], { text: `Step ${i}` });
    if (i) plan = plan.arrow(`a${i}`, `s${i - 1}`, `s${i}`, { text: i % 2 ? 'next' : undefined, elbowed: i % 3 === 0 });
  }
  const drawing = plan.drawing();
  const LOOK = ['x', 'y', 'width', 'height', 'angle', 'points', 'frameId', 'text'];
  const lookOf = element => JSON.stringify(LOOK.map(key => element[key]), (_, value) => (typeof value === 'number' ? Math.round(value * 100) / 100 : value));
  for (const selected of [['s5'], ['s0', 's1', 'a1'], ['a4'], ['area'], drawing.elements.map(({ id }) => id)]) {
    const board = boardOf(drawing, selected);
    const { box } = selectionOf(drawing.elements, board.selected);
    const acts = {
      move: { kind: 'move', start: [0, 0], dx: 90, dy: 35, guides: [], isCopy: false },
      size: { kind: 'size', side: [1, 1], start: [0, 0], from: { box, angle: 0 }, to: { ...box, width: box.width * 1.4, height: box.height * 1.2 }, guides: [] },
      turn: { kind: 'turn', from: { box, angle: 0 }, by: 0.5 },
    };
    for (const [name, act] of Object.entries(acts)) {
      const { elements, carried } = liveOf(board, act);
      const shown = new Map([...(carried?.elements.map(element => ({ ...element, x: element.x + carried.by[0], y: element.y + carried.by[1] })) ?? []), ...elements].map(element => [element.id, element]));
      const { ops } = finish(board, act);
      const after = applyOps(drawing, ops).drawing;
      assert.equal(shown.size > 0, ops.length > 0, `${name} ${selected}`);
      for (const element of after.elements) assert.equal(lookOf(shown.get(element.id) ?? byId(drawing, element.id)), lookOf(element), `${name} ${selected.length} ${element.id}`);
    }
  }
});

test('many shapes are carried as they are, and only the arrows out of them are made anew', () => {
  let plan = sketch();
  for (let i = 0; i < 60; i++) {
    plan = plan.shape(`s${i}`, 'rectangle', [(i % 10) * 260, Math.floor(i / 10) * 180, 160, 90], { text: `Step ${i}` });
    if (i) plan = plan.arrow(`a${i}`, `s${i - 1}`, `s${i}`, { text: i % 7 ? undefined : 'next', elbowed: i % 3 === 0 });
  }
  const free = plan.drawing();
  const inFrame = sketch(free).frame('area', 'Area', { around: ['s0', 's1', 's2', 's10', 's11', 's12', 's20', 's21', 's22', 's30', 's31', 's32', 's40', 's41', 's42', 's50', 's51', 's52', 's53', 's54', 's55'] }).drawing();
  const ids = Array.from({ length: 33 }, (_, i) => `s${i}`);
  const lookOf = element => JSON.stringify(['x', 'y', 'width', 'height', 'points', 'frameId', 'text'].map(key => element[key]), (_, value) => (typeof value === 'number' ? Math.round(value * 100) / 100 : value));
  for (const [drawing, selected] of [[free, ids], [free, [...ids, 'a5', 'a33', 'a50']], [inFrame, ['area']], [free, free.elements.map(({ id }) => id)]]) {
    const board = boardOf(drawing, selected);
    const act = { kind: 'move', start: [0, 0], dx: 40, dy: 25, guides: [], isCopy: false };
    const { elements, carried, hidden } = liveOf(board, act);
    assert.ok(carried.elements.length >= 40);
    assert.equal(liveOf(board, { ...act, dx: 50 }).carried.elements, carried.elements, 'the same list with every step');
    const shown = new Map([...carried.elements.map(element => ({ ...element, x: element.x + 40, y: element.y + 25 })), ...elements].map(element => [element.id, element]));
    assert.deepEqual([...hidden].sort(), [...shown.keys()].sort());
    for (const element of applyOps(drawing, finish(board, act).ops).drawing.elements) assert.equal(lookOf(shown.get(element.id) ?? byId(drawing, element.id)), lookOf(element), element.id);
  }
  const board = boardOf(inFrame, ids);
  const act = { kind: 'move', start: [0, 0], dx: 3200, dy: 25, guides: [], isCopy: false };
  const { carried, hidden } = liveOf(board, act);
  assert.ok(carried.elements.every(element => element.id !== 'area'));
  assert.equal(hidden.has('area'), false);
  assert.equal(liveOf(board, { ...act, dx: 170 }).carried.elements, carried.elements);
  const expected = movedElements(inFrame.elements, board.selected, act.dx, act.dy);
  assert.deepEqual(finish(board, act).ops, opsBetween(inFrame, expected));
  assert.equal(expected.find(element => element.id === 's0').frameId, null);
});

test('while the pointer rests, a large selection is shown as it lands', () => {
  const plan = sketch();
  for (let i = 0; i < 45; i++) {
    plan.shape(`s${i}`, 'rectangle', [(i % 9) * 260, Math.floor(i / 9) * 180, 160, 90], { text: `Step ${i} of it` });
    if (i % 9) plan.arrow(`a${i}`, `s${i - 1}`, `s${i}`, { elbowed: i % 3 === 0 });
  }
  const drawing = plan.drawing();
  const board = boardOf(drawing, drawing.elements.map(({ id }) => id));
  const { box } = selectionOf(drawing.elements, board.selected);
  for (const act of [{ kind: 'size', side: [1, 1], start: [0, 0], from: { box, angle: 0 }, to: { ...box, width: box.width / 2, height: box.height / 2 }, guides: [] }, { kind: 'turn', from: { box, angle: 0 }, by: 1 }]) {
    assert.ok(liveOf(board, act).carried);
    const { elements, carried } = liveOf(board, act, true);
    assert.equal(carried, undefined);
    const shown = new Map(elements.map(element => [element.id, element]));
    for (const element of applyOps(drawing, finish(board, act).ops).drawing.elements) for (const key of ['x', 'y', 'width', 'height', 'angle', 'fontSize', 'text']) assert.deepEqual((shown.get(element.id) ?? byId(drawing, element.id))[key], element[key], `${act.kind} ${element.id} ${key}`);
  }
});

test('a large selection uses one layer until release, when its labels and arrows settle', () => {
  const plan = sketch();
  for (let i = 0; i < 48; i++) {
    plan.shape(`s${i}`, 'ellipse', [i * 140, (i % 3) * 180, 120, 90], { text: `Label ${i}` });
    if (i) plan.arrow(`a${i}`, `s${i - 1}`, `s${i}`, { elbowed: i % 3 === 0 });
  }
  const drawing = plan.drawing();
  const board = boardOf(drawing, drawing.elements.filter(e => e.type !== 'text' && e.id !== 's47').map(e => e.id));
  let visits = 0;
  const watched = drawing.elements.map(element => ({ ...element, get id() { visits++; return element.id; } }));
  const observed = { ...board, drawing: { ...drawing, elements: watched } };
  const from = selectionOf(drawing.elements, board.selected);
  const to = { x: 80, y: 140, width: from.box.width * 0.6, height: from.box.height * 0.6 };
  const by = 0.5;
  const size = { kind: 'size', from, to, guides: [] };
  const turn = { kind: 'turn', from, by };
  for (const [act, next, settled] of [
    [size, { ...size, to: { ...to, x: -20 } }, resizedElements(drawing.elements, board.selected, from.box, to, roughMeter)],
    [turn, { ...turn, by: 2 }, turnedElements(drawing.elements, board.selected, by, middleOf(from.box), roughMeter)],
  ]) {
    const preview = liveOf(observed, act);
    assert.deepEqual(preview.elements, []);
    assert.ok(preview.carried.elements.some(element => element.type === 'text'));
    assert.equal(preview.hidden.has('s47'), false);
    const { scale = 1, angle = 0, by } = preview.carried;
    const center = middleOf(from.box);
    const shown = rotated(center, [0, 0], angle).map((v, i) => Math.round(v * scale + by[i]));
    assert.deepEqual(shown, middleOf(act.to ?? from.box).map(Math.round));
    visits = 0;
    assert.equal(liveOf(observed, next).carried.elements, preview.carried.elements);
    assert.equal(visits, 0);
    assert.deepEqual(finish(observed, act).ops, opsBetween(drawing, settled));
  }
});

test('coalesced samples keep the same stroke through filtering, rounding and thinning', () => {
  const geometry = ({ x, y, width, height, points, pressures, strokeOptions }) => ({ x, y, width, height, points, pressures, strokeOptions });
  for (const pen of [true, false]) {
    const board = boardOf(emptyDrawing(), [], { tool: 'pen' });
    const sample = i => ({ point: [i * 0.731, Math.sin(i / 8) * 27.328], pressure: pen && i % 3 !== 1 ? (i % 11) / 11 : undefined });
    let stroke = begin(board, sample(0));
    let single = stroke;
    for (let i = 1; i < 2700; i += 27) {
      const samples = Array.from({ length: 27 }, (_, j) => sample(i + j));
      stroke = advanceStroke(board, stroke, samples);
      for (const each of samples) single = advance(board, single, each);
      const expected = newStroke(single.points, single.pressures, board.style, pen ? 0.2 : 0.5);
      assert.deepEqual(geometry(liveOf(board, stroke).elements[0]), geometry(expected));
    }
    assert.deepEqual(finish(board, stroke).ops[0].elements[0].points, single.shape.points);
  }
});

test('a stroke that never lifts keeps its curves from the first to the last', () => {
  const board = boardOf(flow(), [], { tool: 'pen' });
  const along = i => [i * 1.5, Math.sin(i / 40) * 60 + (i % 700 < 20 ? (i % 700) * 4 : 0)];
  let act = begin(board, { point: along(0), pressure: 0.5 });
  for (let i = 1; i < 5_000; i++) act = advance(board, act, { point: along(i), pressure: 0.5 });
  const { points, pressures } = act;
  assert.ok(points.length <= 2_000);
  assert.equal(pressures.length, points.length);
  const awayFrom = ([x, y]) => {
    const i = points.findIndex(point => point[0] >= x);
    const [[ax, ay], [bx, by]] = [points[Math.max(0, i - 1)], points[i]];
    return Math.abs(ay + ((x - ax) / (bx - ax || 1)) * (by - ay) - y);
  };
  const part = from => Math.max(...Array.from({ length: 600 }, (_, i) => awayFrom(along(from + i * 2))));
  assert.ok(Math.max(part(0), part(1_800), part(3_700)) < 3, `${part(0)} ${part(1_800)} ${part(3_700)}`);
});

test('what a drag shows is what is selected then, whatever was dragged before', () => {
  let plan = sketch();
  for (let i = 0; i < 60; i++) plan = plan.shape(`s${i}`, 'rectangle', [(i % 10) * 200, Math.floor(i / 10) * 150, 100, 60]);
  const drawing = plan.frame('area', 'Area', { around: ['s0', 's1'] }).drawing();
  const act = { kind: 'move', start: [0, 0], dx: 30, dy: 20, guides: [], isCopy: false };
  const all = boardOf(drawing, drawing.elements.map(({ id }) => id));
  const frame = boardOf(drawing, ['area']);
  assert.equal(liveOf(all, act).carried.elements.length, 61);
  assert.deepEqual([...liveOf(frame, act).hidden].sort(), ['area', 's0', 's1']);
  assert.equal(liveOf(all, act).carried.elements.length, 61);
});

test('a copy shows its arrows as it leaves them, on nothing that was not copied', () => {
  const lookOf = ({ type, x, y, width, height, points }) => JSON.stringify([type, x, y, width, height, points].flat(), (_, value) => (typeof value === 'number' ? Math.round(value * 100) / 100 : value));
  let plan = sketch(flow());
  for (let i = 0; i < 50; i++) plan = plan.shape(`s${i}`, 'rectangle', [(i % 10) * 200, 300 + Math.floor(i / 10) * 150, 100, 60]);
  const many = plan.arrow('out', 's0', 'session').drawing();
  const routed = sketch().shape('a', 'rectangle', [0, 0, 160, 90]).shape('b', 'rectangle', [500, 300, 160, 90]).arrow('e', 'a', 'b', { elbowed: true, text: 'go' }).drawing();
  for (const [drawing, ids] of [[flow(), ['login', 'arrow']], [routed, ['a', 'e']], [routed, ['a', 'b', 'e']], [routed, ['e']], [many, ['login', 'arrow', 'out', ...Array.from({ length: 50 }, (_, i) => `s${i}`)]]]) {
    const board = boardOf(drawing, ids);
    const act = { kind: 'move', start: [0, 0], dx: 0, dy: 200, guides: [], isCopy: true };
    const { elements, carried, hidden } = liveOf(board, act);
    assert.equal(hidden.size, 0);
    const shown = [...elements, ...(carried?.elements.map(element => ({ ...element, x: element.x + carried.by[0], y: element.y + carried.by[1] })) ?? [])];
    const dropped = applyOps(drawing, finish(board, act).ops).drawing.elements.filter(({ id }) => !drawing.elements.some(element => element.id === id));
    assert.deepEqual(shown.map(lookOf).sort(), dropped.map(lookOf).sort());
  }
});

test('turning shows what it leaves, also for an arrow on a frame, which stays upright', () => {
  const drawing = sketch().shape('in', 'rectangle', [40, 40, 80, 50]).frame('area', 'Area', { around: ['in'] }).shape('out', 'ellipse', [320, 200, 120, 80]).shape('far', 'diamond', [500, 0, 120, 80]).arrow('held', 'area', 'out').arrow('free', 'out', 'far').drawing();
  const board = boardOf(drawing, ['area', 'in', 'out', 'far', 'held', 'free']);
  const from = selectionOf(drawing.elements, board.selected);
  const act = { kind: 'turn', start: [0, 0], from, by: Math.PI / 2 };
  const { elements } = applyOps(drawing, finish(board, act).ops).drawing;
  const live = new Map(liveOf(board, act).elements.map(element => [element.id, element]));
  for (const { id, x, y, points } of elements) {
    const shown = live.get(id) ?? drawing.elements.find(element => element.id === id);
    assert.deepEqual([shown.x, shown.y, shown.points].flat(2).map(Math.round), [x, y, points].flat(2).map(Math.round), id);
  }
});

test('a quick stroke of the eraser takes what lies on its way: turned shapes, lines, the name of a frame, and no more', () => {
  let seed = 3;
  const next = by => ((seed = (seed * 48271) % 2147483647) / 2147483647) * by;
  const kinds = ['rectangle', 'ellipse', 'diamond', 'frame'];
  const drawing = { ...emptyDrawing(), elements: Array.from({ length: 300 }, (_, i) => (i % 5 === 4 ? { ...newLinear('line', [[next(3000), next(3000)], [next(3000), next(3000)]]), id: `e${i}`, angle: i % 2 } : { ...shape(`e${i}`, kinds[i % 5], next(3000), next(3000), 20 + next(200), 20 + next(200)), angle: kinds[i % 5] === 'frame' ? 0 : i % 3 })) };
  for (let i = 0; i < 20; i++) {
    const [from, to] = [[next(3000), next(3000)], [next(3000), next(3000)]];
    const board = boardOf(drawing, [], { tool: 'eraser' });
    const { ids } = advance(board, begin(board, { point: from }), { point: to });
    const steps = Math.ceil(Math.hypot(to[0] - from[0], to[1] - from[1]) / 6);
    const taken = new Set();
    for (let at = 0; at <= steps; at++) {
      const point = [from[0] + ((to[0] - from[0]) * at) / steps, from[1] + ((to[1] - from[1]) * at) / steps];
      const hit = drawing.elements.findLast(element => !taken.has(element.id) && isHit(element, point, 6));
      if (hit) taken.add(hit.id);
    }
    assert.deepEqual([...ids].sort(), [...taken].sort());
  }
  const board = boardOf({ ...emptyDrawing(), elements: [shape('area', 'frame', 0, 0, 400, 300)] }, [], { tool: 'eraser' });
  assert.deepEqual([...advance(board, begin(board, { point: [10, -200] }), { point: [10, -14] }).ids], ['area'], 'its name alone');
});

test('what the eraser went over is kept when it goes over it again with Alt, a group whole', () => {
  const drawing = { ...emptyDrawing(), elements: [shape('a', 'rectangle', 0, 0, 60, 60), ...['b', 'c'].map((id, i) => ({ ...shape(id, 'rectangle', 100 + 100 * i, 0, 60, 60), groupIds: ['g'] }))] };
  const board = boardOf(drawing, [], { tool: 'eraser' });
  const all = advance(board, begin(board, { point: [-20, 0] }), { point: [270, 0] });
  assert.deepEqual([...all.ids].sort(), ['a', 'b', 'c']);
  const kept = advance(board, all, { point: [220, 0], altKey: true });
  assert.deepEqual([...kept.ids], ['a']);
});

test('Alt over the words off the line restores the arrow and its label', () => {
  const drawing = labeled(flow(), 'arrow', 'calls', 'calls');
  const board = boardOf(drawing, [], { tool: 'eraser' });
  const [x, y] = middleOf(byId(drawing, 'calls'));
  const erased = begin(board, { point: [x, y - 10] });
  assert.deepEqual([...erased.ids], ['arrow']);
  const back = advance(board, erased, { point: [x, y - 40], altKey: true });
  assert.deepEqual(finish(board, back).ops, []);
});

test('an eraser crossing a group skips locked members and does not revisit distant elements at each sample', () => {
  let visits = 0;
  const far = Array.from({ length: 400 }, (_, i) => ({
    ...shape('far' + i, 'rectangle', 3000 + i * 100, 0, 60, 60),
    get isDeleted() { visits++; return false; },
  }));
  const group = ['a', 'b', 'locked'].map((id, i) => ({ ...shape(id, 'rectangle', 100 + i * 200, 0, 60, 60), groupIds: ['pair'], locked: id === 'locked' }));
  const board = boardOf({ ...emptyDrawing(), elements: [...far, ...group] }, [], { tool: 'eraser' });
  let act = begin(board, { point: [130, 0] });
  assert.deepEqual([...act.ids], ['a', 'b']);
  visits = 0;
  act = advance(board, act, { point: [400, 0], altKey: true });
  assert.equal(act.ids.size, 0);
  act = advance(board, act, { point: [0, 0] });
  assert.deepEqual([...act.ids], ['a', 'b']);
  assert.equal(visits, 0);
});

const pressAt = (board, point, taps = 1, more = {}) => finish(board, begin(board, { point, ...more }), taps);

test('a press inside unfilled shapes picks the smallest around it, and a drag from there still draws the box', () => {
  const drawing = run(emptyDrawing(), addOps(emptyDrawing(), [shape('room', 'rectangle', 0, 0, 600, 400), shape('desk', 'rectangle', 100, 100, 200, 120), shape('post', 'ellipse', 700, 0, 80, 80)], roughMeter));
  const board = boardOf(drawing, []);
  assert.deepEqual([...pressAt(board, [200, 190]).selected], ['desk']);
  assert.deepEqual([...pressAt(board, [500, 300]).selected], ['room']);
  assert.deepEqual([...pressAt(board, [650, 300]).selected], [], 'beside them nothing is picked');
  const [from, to] = [[60, 60], [320, 240]];
  const box = finish(board, advance(board, begin(board, at(from)), at(to)));
  assert.deepEqual([...box.selected], ['desk']);
  assert.deepEqual(box.ops, [], 'the room stays where it is');
  const both = boardOf(drawing, ['post']);
  assert.deepEqual([...pressAt(both, [200, 190], 1, { shiftKey: true }).selected].sort(), ['desk', 'post']);
  const picked = boardOf(drawing, ['desk', 'post']);
  assert.deepEqual([...pressAt(picked, [200, 190], 1, { shiftKey: true }).selected], ['post'], 'pressed again it leaves them');
});

test('words begun near the middle of a large shape are its label, and far out in it they stand alone', () => {
  const drawing = run(emptyDrawing(), addOps(emptyDrawing(), [shape('room', 'rectangle', 0, 0, 800, 600)], roughMeter));
  const board = boardOf(drawing, []);
  assert.equal(pressAt(board, [430, 330], 2).editId, 'room');
  const far = pressAt(board, [60, 40], 2);
  assert.deepEqual([far.editId, far.textAt], [undefined, [60, 40]]);
  assert.equal(pressAt({ ...board, zoom: 0.25 }, [160, 160], 2).editId, 'room', 'near is what looks near');
});

test('the words of an arrow are dragged along it, back to its middle, and stay there when it moves', () => {
  let drawing = labeled(flow(), 'arrow', 'yes', 'yes');
  const middle = text => [text.x + text.width / 2, text.y + text.height / 2];
  const [x, y] = middle(byId(drawing, 'yes'));
  const slide = (from, to) => {
    const board = boardOf(drawing, []);
    const act = advance(board, begin(board, { point: from }), { point: to });
    return { act, live: liveOf(board, act), ops: finish(board, act).ops };
  };
  const { act, live, ops } = slide([x, y], [x - 60, y + 25]);
  assert.equal(act.kind, 'label');
  const shown = middle(live.elements.find(({ id }) => id === 'yes'));
  drawing = run(drawing, ops);
  const now = middle(byId(drawing, 'yes'));
  assert.deepEqual(now, shown);
  assert.ok(Math.abs(now[0] - (x - 60)) < 3 && Math.abs(now[1] - y) < 3, `${now}`);
  const { labelPosition } = byId(drawing, 'yes');
  drawing = run(drawing, moveOps(drawing, ['session'], 0, 200));
  assert.equal(byId(drawing, 'yes').labelPosition, labelPosition);
  const at2 = middle(byId(drawing, 'yes'));
  const line = byId(drawing, 'arrow');
  const board = boardOf(drawing, []);
  const back = advance(board, begin(board, { point: at2 }), { point: [line.x + line.width / 2, line.y + line.height / 2] });
  assert.equal(back.share, null);
  assert.equal(byId(run(drawing, finish(board, back).ops), 'yes').labelPosition, null);
});

test('a box drawn to the left takes all that it touches, and to the right only what is wholly in it', () => {
  const drawing = run(flow(), addOps(flow(), [shape('around', 'rectangle', -200, -200, 1200, 600), shape('tip', 'diamond', 0, 200, 100, 100)], roughMeter));
  const board = boardOf(drawing, []);
  const box = (from, to) => [...finish(board, advance(board, begin(board, at(from)), at(to))).selected].sort();
  assert.deepEqual(box([300, 120], [150, -30]), ['arrow', 'login'], 'they are touched');
  assert.deepEqual(box([150, -30], [300, 120]), [], 'neither is wholly in it');
  assert.deepEqual(box([20, 215], [-10, 190]), [], 'the corner beside a diamond is not the diamond, and what is around it all is not touched');
  assert.equal(liveOf(board, advance(board, begin(board, at([300, 120])), at([150, -30]))).isTouching, true);
});

test('what is resized tells its size, and what is turned where it stands', () => {
  const drawing = run(emptyDrawing(), addOps(emptyDrawing(), [shape('a', 'rectangle', 0, 0, 100, 60)], roughMeter));
  const board = boardOf(drawing, ['a']);
  const corner = handlesOf(drawing.elements, board.selected, 1, false).find(({ handle }) => handle.kind === 'size' && handle.side[0] === 1 && handle.side[1] === 1).at;
  const sized = advance(board, begin(board, at(corner)), at([corner[0] + 50, corner[1] + 20], { isFree: true }));
  assert.equal(liveOf(board, sized).note.text, '150 × 80');
  const top = handlesOf(drawing.elements, board.selected, 1, false).find(({ handle }) => handle.kind === 'turn').at;
  const turned = advance(board, begin(board, at(top)), at([50 - 500, 30], { isFree: true }));
  assert.equal(liveOf(board, turned).note.text, '270°');
});

test('the words of an arrow are in sight and slide while it is selected, and it bends beside them', () => {
  const drawing = labeled(flow(), 'arrow', 'calls', 'calls');
  const label = byId(drawing, 'calls');
  const board = boardOf(drawing, ['arrow'], { isCoarse: true });
  const [x, y] = middleOf(label);
  const bends = handlesOf(drawing.elements, board.selected, 1, true).filter(({ handle }) => handle.isNew);
  assert.equal(bends.length, 1);
  assert.ok(!isHit(label, bends[0].at, 4));
  const { points } = byId(drawing, 'arrow');
  const slid = run(drawing, finish(board, advance(board, advance(board, begin(board, at([x, y])), at([x - 10, y])), at([x - 25, y]))).ops);
  assert.deepEqual(byId(slid, 'arrow').points, points);
  assert.ok(byId(slid, 'calls').x < label.x - 15);
  const bent = run(drawing, finish(board, advance(board, begin(board, at(bends[0].at)), at([bends[0].at[0], bends[0].at[1] + 60]))).ops);
  assert.equal(byId(bent, 'arrow').points.length, 3);
});

test('a drag of a group leaves what is locked in it, and that is picked alone by a press on it', () => {
  const drawing = { ...emptyDrawing(), elements: [{ ...shape('free', 'rectangle', 0, 0, 60, 60), groupIds: ['g'] }, { ...shape('held', 'rectangle', 100, 0, 60, 60), groupIds: ['g'], locked: true }] };
  const board = boardOf(drawing, []);
  const pickAt = point => finish(board, begin(board, { point }), 1).selected;
  assert.deepEqual([[...pickAt([0, 30])], [...pickAt([100, 30])]], [['free'], ['held']]);
  const picked = boardOf(drawing, [...pickAt([0, 30])]);
  const moved = run(drawing, finish(picked, advance(picked, begin(picked, { point: [0, 30] }), at([60, 70]))).ops);
  assert.ok(byId(moved, 'free').x > 50);
  assert.equal(byId(moved, 'held').x, 100);
});

test('copies of a group with something locked in it are a group, without what is locked', () => {
  const inGroup = (id, x, more) => ({ ...shape(id, 'rectangle', x, 0, 60, 60), groupIds: ['g'], ...more });
  const drawing = { ...emptyDrawing(), elements: [inGroup('a', 0), inGroup('b', 100), inGroup('held', 200, { locked: true })] };
  const board = boardOf(drawing, []);
  const copies = copied(drawing.elements, finish(board, begin(board, { point: [0, 30] }), 1).selected, 0, 200);
  assert.equal(copies.length, 2);
  assert.equal(new Set(copies.map(({ groupIds }) => groupIds.join())).size, 1);
  assert.ok(copies[0].groupIds.length === 1 && copies[0].groupIds[0] !== 'g');
  assert.deepEqual(copied(drawing.elements, ['a'], 0, 200)[0].groupIds, [], 'one alone is in no group');
});

test('the color at a point is what shows there: words, line, fill, or what an empty shape lets through', () => {
  const words = labeled({ ...emptyDrawing(), elements: [
    shape('under', 'rectangle', 0, 0, 300, 200, { backgroundColor: '#a5d8ff', strokeColor: '#1971c2' }),
    shape('hollow', 'rectangle', 40, 40, 100, 100, { strokeColor: '#e03131' }),
    shape('named', 'rectangle', 180, 40, 100, 100, { backgroundColor: '#ffc9c9', strokeColor: '#2f9e44' }),
    { ...shape('note', 'stickynote', 400, 0, 100, 100), backgroundColor: '#ffec99' },
    shape('photo', 'image', 600, 0, 100, 100),
  ] }, 'named', 'Plan', 'plan');
  const drawing = run(words, [{ op: 'update', id: 'plan', set: { strokeColor: '#6741d9' } }]);
  const colorIn = point => colorAt(drawing.elements, point, 6);
  assert.deepEqual([[0, 100], [20, 20], [40, 90], [90, 90], middleOf(byId(drawing, 'plan')), [190, 50], [402, 50], [650, 50], [350, 100]].map(colorIn), ['#1971c2', '#a5d8ff', '#e03131', '#a5d8ff', '#6741d9', '#ffc9c9', '#ffec99', null, null]);
  const more = [
    { ...shape('named', 'rectangle', 0, 0, 100, 100, { backgroundColor: 'red', strokeColor: 'rgb(10, 20, 30)' }) },
    shape('frame', 'frame', 200, 0, 100, 100), { ...shape('cut', 'rectangle', 250, 20, 200, 60, { backgroundColor: '#a5d8ff', strokeColor: 'transparent' }), frameId: 'frame' },
  ];
  assert.deepEqual([[50, 50], [0, 50], [-5, 50], [270, 50], [400, 50]].map(point => colorAt(more, point, 6)), ['#ff0000', '#0a141e', '#0a141e', '#a5d8ff', null], 'in hex, the line just beside it, and nothing where the frame cuts');
});

test('a tap of the eraser that trembles takes what is on top and leaves what lies under it', () => {
  const filled = { backgroundColor: '#ffc9c9' };
  const drawing = { ...emptyDrawing(), elements: [shape('under', 'rectangle', 0, 0, 100, 60, filled), shape('top', 'rectangle', 0, 0, 100, 60, filled)] };
  const board = boardOf(drawing, [], { tool: 'eraser' });
  const tapped = advance(board, begin(board, { point: [50, 30] }), { point: [51, 30] });
  assert.deepEqual([...tapped.ids], ['top']);
  assert.deepEqual([...advance(board, tapped, { point: [70, 30] }).ids].sort(), ['top', 'under']);
});
