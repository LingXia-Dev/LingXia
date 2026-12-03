import { test } from 'node:test';
import assert from 'node:assert/strict';
import { h, prepare, commit, discard, dispatch, useCanvas, useLocal, reset } from '../src/internal.js';
import { hasLocalUpdates } from '../src/runtime/hooks.js';
import { record, OP } from '../src/runtime/canvas.js';
import { wireAck } from '../src/runtime/encode.js';
import { limits } from '../src/generated/contract.js';
import { decode } from './support/wire.mjs';

const render = view => { const out = decode(prepare(view, { env: {} })); commit(); return out; };
const byId = (nodes, id) => nodes.find(node => node.testId === id);
const layout = (width, height) => JSON.stringify({ width, height, minContentWidth: 0, maxContentWidth: 0 });

test('paint state reaches the stream only when a fill or stroke uses it, colours through one table', () => {
  const { ops, styles } = record(100, 50, ctx => {
    ctx.fillStyle = 'accent';
    ctx.strokeStyle = '#ff0000';
    ctx.lineWidth = 3;
    ctx.fillRect(0, 0, 10, 10);
    ctx.fillRect(10, 0, 10, 10);
    ctx.beginPath(); ctx.moveTo(0, 0); ctx.lineTo(5, 5); ctx.stroke();
    ctx.fillStyle = '#ff0000';
    ctx.fill('evenodd');
  });
  assert.deepEqual(styles, ['accent', '#ff0000']);
  assert.deepEqual(ops, [
    OP.FILL_STYLE, 0, OP.FILL_RECT, 0, 0, 10, 10, OP.FILL_RECT, 10, 0, 10, 10,
    OP.BEGIN_PATH, OP.MOVE, 0, 0, OP.LINE, 5, 5, OP.STROKE_STYLE, 1, OP.LINE_WIDTH, 3, OP.STROKE,
    OP.FILL_STYLE, 1, OP.FILL, 1,
  ]);
});

test('restore brings back the paint state, so the next fill sends its colour again', () => {
  const { ops } = record(10, 10, ctx => {
    ctx.save(); ctx.fillStyle = 'danger'; ctx.fillRect(0, 0, 1, 1); ctx.restore();
    ctx.fillRect(0, 0, 1, 1);
  });
  assert.deepEqual(ops, [OP.SAVE, OP.FILL_STYLE, 0, OP.FILL_RECT, 0, 0, 1, 1, OP.RESTORE, OP.FILL_RECT, 0, 0, 1, 1]);
});

test('an unmatched restore does nothing and open saves close at the end, so native always sees them balanced', () => {
  const { ops } = record(10, 10, ctx => { ctx.restore(); ctx.save(); ctx.save(); ctx.translate(2, 3); });
  assert.deepEqual(ops, [OP.SAVE, OP.SAVE, OP.TRANSFORM, 1, 0, 0, 1, 2, 3, OP.RESTORE, OP.RESTORE]);
  assert.throws(() => record(10, 10, ctx => { for (let i = 0; i < 65; i++) ctx.save(); }), /UI_CANVAS: save nests at most 64/);
  // A refused save is not counted: the drawing still closes with as many restores as saves.
  const refused = record(10, 10, ctx => {
    assert.throws(() => { for (let i = 0; i < 65; i++) ctx.save(); }, /UI_CANVAS: save nests at most 64/);
    for (let i = 0; i < 70; i++) ctx.restore();
    ctx.save();
  }).ops;
  assert.equal(refused.filter(op => op === OP.SAVE).length, 65);
  assert.equal(refused.filter(op => op === OP.RESTORE).length, 65);
});

test('a call with a non-finite or far-off number is dropped, as on the web; a mark with one is skipped', () => {
  const { ops } = record(10, 10, ctx => {
    ctx.moveTo(NaN, 1); ctx.lineTo(1, Infinity); ctx.lineTo(2e7, 0); ctx.rect(0, 0, 4, 4);
    ctx.points([1, 2, NaN, 4, 5, 6], 2);
  });
  assert.deepEqual(ops, [OP.RECT, 0, 0, 4, 4, OP.POINTS, 2, 2, 1, 2, 5, 6]);
});

test('batch marks take any list of numbers, typed arrays too, and carry one header for the whole set', () => {
  const { ops } = record(10, 10, ctx => { ctx.rects(new Float32Array([0, 0, 1, 2, 3, 3, 1, 1])); });
  assert.deepEqual(ops, [OP.RECTS, 2, 0, 0, 1, 2, 3, 3, 1, 1]);
  assert.throws(() => record(10, 10, ctx => ctx.rects([1, 2, 3])), /UI_CANVAS: rects takes a flat list of numbers, 4 per mark/);
  assert.throws(() => record(10, 10, ctx => ctx.points([1, 2], 0)), /UI_CANVAS: points takes a radius above 0/);
});

test('an odd dash list repeats, a solid one clears, and more than 16 lengths are refused', () => {
  const { ops } = record(10, 10, ctx => {
    ctx.setLineDash([4, 2, 1]); ctx.lineDashOffset = 1; ctx.strokeRect(0, 0, 5, 5);
    ctx.setLineDash([]); ctx.strokeRect(0, 0, 5, 5);
  });
  assert.deepEqual(ops, [OP.LINE_DASH, 1, 6, 4, 2, 1, 4, 2, 1, OP.STROKE_RECT, 0, 0, 5, 5,
    OP.LINE_DASH, 1, 0, OP.STROKE_RECT, 0, 0, 5, 5]);
  assert.throws(() => record(10, 10, ctx => ctx.setLineDash(new Array(17).fill(1))), /UI_CANVAS: setLineDash takes up to 16/);
});

test('roundRect radii follow the CSS shorthand and an arc remembers its direction', () => {
  const { ops } = record(10, 10, ctx => { ctx.roundRect(0, 0, 8, 8, [1, 2]); ctx.arc(5, 5, 3, 0, Math.PI, true); });
  assert.deepEqual(ops, [OP.ROUND_RECT, 0, 0, 8, 8, 1, 2, 1, 2, OP.ARC, 5, 5, 3, 0, Math.PI, 1]);
  assert.throws(() => record(10, 10, ctx => ctx.arc(0, 0, -1, 0, 1)), /UI_CANVAS: arc takes a radius of 0 or more/);
});

test('a colour that is neither a theme role, a hex colour nor currentColor is refused', () => {
  assert.throws(() => record(10, 10, ctx => { ctx.fillStyle = 'rgb(1, 2, 3)'; }), /UI_CANVAS: fillStyle takes a theme colour/);
  assert.throws(() => record(10, 10, ctx => { ctx.strokeStyle = '#123'; }), /UI_CANVAS: strokeStyle/);
});

test('a drawing past its own limits fails with UI_CANVAS', () => {
  const marks = new Array((limits.canvasMarks + 1) * 2).fill(1);
  assert.throws(() => record(10, 10, ctx => ctx.points(marks, 1)), /UI_CANVAS: a drawing adds at most/);
  assert.throws(() => record(10, 10, ctx => { for (let i = 0; i <= limits.canvasOps; i++) ctx.beginPath(); }), /UI_CANVAS: a drawing records at most \d+ commands/);
  const colours = Array.from({ length: 600 }, (_, i) => `#${i.toString(16).padStart(6, '0')}`);
  assert.throws(() => record(10, 10, ctx => { for (const colour of colours) { ctx.fillStyle = colour; ctx.fillRect(0, 0, 1, 1); } }),
    /UI_CANVAS: a drawing names at most/);
});

test('<canvas> needs a useCanvas handle and an aria-label', () => {
  reset();
  assert.throws(() => render(() => { const canvas = useCanvas('c'); return h('page', {}, h('canvas', { canvas })); }), /UI_CANVAS: aria-label is required/);
  discard(); reset();
  assert.throws(() => render(() => h('page', {}, h('canvas', { canvas: {}, 'aria-label': 'Chart' }))), /UI_CANVAS: canvas takes the handle useCanvas/);
  discard();
});

test('a render-time drawing fits the laid-out size, and a handler drawing replaces it', () => {
  reset();
  let fromHandler = false;
  const view = () => {
    const canvas = useCanvas('pad');
    if (!fromHandler) canvas.draw(ctx => ctx.fillRect(0, 0, ctx.width, ctx.height));
    return h('page', {}, h('canvas', { canvas, 'aria-label': 'Pad', 'data-testid': 'pad' }),
      h('button', { 'data-testid': 'ink', onClick: () => { fromHandler = true; canvas.draw(ctx => ctx.points([1, 1], 2)); } }, 'Ink'));
  };
  let nodes = render(view);
  assert.deepEqual(byId(nodes, 'pad').props.canvasDrawing.ops, [OP.FILL_RECT, 0, 0, 0, 0], 'no size before the first layout');
  dispatch(byId(nodes, 'pad').props.onLayout, layout(320, 200));
  assert.equal(hasLocalUpdates(), true, 'a new size re-runs the drawing');
  nodes = render(view);
  assert.deepEqual(byId(nodes, 'pad').props.canvasDrawing.ops, [OP.FILL_RECT, 0, 0, 320, 200]);
  dispatch(byId(nodes, 'pad').props.onLayout, layout(320, 200));
  assert.equal(hasLocalUpdates(), false, 'the same size draws nothing again');
  dispatch(byId(nodes, 'ink').props.onClick);
  nodes = render(view);
  assert.deepEqual(byId(nodes, 'pad').props.canvasDrawing.ops, [OP.POINTS, 2, 1, 1, 1]);
});

test('drawing the same picture again changes nothing', () => {
  reset();
  let canvasRef;
  const view = () => {
    const canvas = canvasRef = useCanvas('same');
    return h('page', {}, h('canvas', { canvas, 'aria-label': 'Same' }));
  };
  render(view);
  canvasRef.draw(ctx => ctx.fillRect(0, 0, 1, 1));
  assert.equal(hasLocalUpdates(), true);
  render(view);
  canvasRef.draw(ctx => ctx.fillRect(0, 0, 1, 1));
  assert.equal(hasLocalUpdates(), false);
});

test('an unchanged drawing in a recalled subtree goes as a wire reuse, not its numbers again', () => {
  reset();
  const Chart = ({ canvas }) => h('canvas', { canvas, 'aria-label': 'Scatter', 'data-testid': 'chart' });
  let bump;
  const view = () => {
    const canvas = useCanvas('scatter');
    const count = useLocal('count', 0);
    bump = () => count.set(n => n + 1);
    canvas.draw(ctx => ctx.points(Array.from({ length: 2000 }, (_, i) => i % 97), 1));
    return h('page', {}, h(Chart, { canvas }), h('text', {}, String(count.value)));
  };
  const first = prepare(view, { env: {} }); commit();
  assert.equal(first[first.length - 6], -3);
  wireAck(first[first.length - 5]);
  bump();
  const second = prepare(view, { env: {} }); commit();
  assert.ok(second.includes(-2), 'the chart goes as a reuse reference');
  assert.ok(second.length < 200, `the second buffer carries no marks (${second.length} values)`);
});

test('the canvases of one frame share a budget', () => {
  reset();
  const big = Array.from({ length: 2 * 65000 }, (_, i) => i % 50);
  const many = Math.floor(limits.canvasWork / (big.length + 3)) + 1;
  const Each = ({ i }) => {
    const canvas = useCanvas(`c${i}`);
    canvas.draw(ctx => ctx.points(big, 1));
    return h('canvas', { canvas, 'aria-label': `Canvas ${i}` });
  };
  assert.throws(() => render(() => h('page', {}, ...Array.from({ length: many }, (_, i) => h(Each, { i, key: `c${i}` })))),
    /UI_CANVAS: canvas drawing budget of the frame exceeded/);
  discard();
});
