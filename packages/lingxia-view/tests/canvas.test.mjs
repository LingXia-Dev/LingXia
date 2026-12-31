import { test } from 'node:test';
import assert from 'node:assert/strict';
import { h, prepare, commit, discard, dispatch, useCanvas, useLocal, reset, takeCanvas } from '../src/internal.js';
import { hasLocalUpdates } from '../src/runtime/hooks.js';
import { record as recordStream, OP, canvasFrame, canvasPicture, Path2D, ImageData } from '../src/runtime/canvas.js';
import { limits } from '../src/generated/contract.js';
import { decode } from './support/wire.mjs';
import { wrapBitmap } from '../src/runtime/image-bitmap.js';

const render = view => { const out = decode(prepare(view, { env: {} })); commit(); return out; };
const byId = (nodes, id) => nodes.find(node => node.testId === id);
// The stream crosses as a Float64Array; plain arrays compare more readably.
const record = (...args) => { const drawing = recordStream(...args); assert.ok(drawing.ops instanceof Float64Array); return { ...drawing, ops: [...drawing.ops] }; };
const layout = (width, height) => JSON.stringify({ width, height, minContentWidth: 0, maxContentWidth: 0 });

test('paint state reaches the stream only when a fill or stroke uses it; theme colors through one table, fixed ones inline', () => {
  const { ops, styles } = record(ctx => {
    ctx.fillStyle = 'accent';
    ctx.strokeStyle = '#ff0000';
    ctx.lineWidth = 3;
    ctx.fillRect(0, 0, 10, 10);
    ctx.fillRect(10, 0, 10, 10);
    ctx.beginPath(); ctx.moveTo(0, 0); ctx.lineTo(5, 5); ctx.stroke();
    ctx.fillStyle = '#ff0000';
    ctx.fill('evenodd');
  });
  assert.deepEqual(styles, ['accent']);
  assert.deepEqual(ops, [
    OP.FILL_STYLE, 0, OP.FILL_RECT, 0, 0, 10, 10, OP.FILL_RECT, 10, 0, 10, 10,
    OP.BEGIN_PATH, OP.MOVE, 0, 0, OP.LINE, 5, 5, OP.STROKE_RGBA, 0xff0000ff, OP.LINE_WIDTH, 3, OP.STROKE,
    OP.FILL_RGBA, 0xff0000ff, OP.FILL, 1,
  ]);
});

test('restore brings back the paint state, so the next fill sends its color again', () => {
  const { ops } = record(ctx => {
    ctx.save(); ctx.fillStyle = 'danger'; ctx.fillRect(0, 0, 1, 1); ctx.restore();
    ctx.fillRect(0, 0, 1, 1);
  });
  assert.deepEqual(ops, [OP.SAVE, OP.FILL_STYLE, 0, OP.FILL_RECT, 0, 0, 1, 1, OP.RESTORE, OP.FILL_RECT, 0, 0, 1, 1]);
});

test('an unmatched restore does nothing and open saves close at the end, so native always sees them balanced', () => {
  const { ops } = record(ctx => { ctx.restore(); ctx.save(); ctx.save(); ctx.translate(2, 3); });
  assert.deepEqual(ops, [OP.SAVE, OP.SAVE, OP.TRANSFORM, 1, 0, 0, 1, 2, 3, OP.RESTORE, OP.RESTORE]);
  assert.throws(() => record(ctx => { for (let i = 0; i < 65; i++) ctx.save(); }), /VIEW_CANVAS: save nests at most 64/);
  // A refused save is not counted: the drawing still closes with as many restores as saves.
  const refused = record(ctx => {
    assert.throws(() => { for (let i = 0; i < 65; i++) ctx.save(); }, /VIEW_CANVAS: save nests at most 64/);
    for (let i = 0; i < 70; i++) ctx.restore();
    ctx.save();
  }).ops;
  assert.equal(refused.filter(op => op === OP.SAVE).length, 65);
  assert.equal(refused.filter(op => op === OP.RESTORE).length, 65);
});

test('a call with a non-finite or far-off number is dropped, as on the web; a mark with one is skipped', () => {
  const { ops } = record(ctx => {
    ctx.moveTo(NaN, 1); ctx.lineTo(1, Infinity); ctx.lineTo(2e7, 0); ctx.rect(0, 0, 4, 4);
    ctx.points([1, 2, NaN, 4, 5, 6], 2);
  });
  assert.deepEqual(ops, [OP.RECT, 0, 0, 4, 4, OP.POINTS, 2, 2, 1, 2, 5, 6]);
});

test('a canvas that leaves takes its waiting drawings with it, and paints again when it comes back', () => {
  reset();
  let shown, other, kept;
  const view = () => {
    shown = useLocal(true); kept = useCanvas(); other = useCanvas();
    return h('view', {},
      shown.value ? h('canvas', { ref: kept, 'data-testid': 'pad', 'aria-label': 'Pad', paint: ctx => ctx.fillRect(0, 0, 1, 1) }) : null,
      h('canvas', { ref: other, 'data-testid': 'other', 'aria-label': 'Other' }));
  };
  let nodes = render(view);
  const pad = byId(nodes, 'pad').props.canvasDrawing;
  dispatch(byId(nodes, 'pad').props.onLayout, layout(30, 30));
  dispatch(byId(nodes, 'other').props.onLayout, layout(30, 30));
  other.draw(ctx => ctx.fillRect(0, 0, 2, 2));
  shown.set(false);
  render(view);
  assert.deepEqual(takeCanvas().map(([, , ops]) => [...ops]), [[OP.FILL_RECT, 0, 0, 2, 2]], 'only the canvas still shown draws');
  shown.set(true);
  nodes = render(view);
  assert.equal(byId(nodes, 'pad').props.canvasDrawing, pad);
  assert.deepEqual(takeCanvas().map(([at, , ops]) => [at, [...ops]]), [[pad, [OP.FILL_RECT, 0, 0, 1, 1]]], 'native dropped its picture');
  // One native took before it left is gone there as well.
  shown.set(false); render(view);
  shown.set(true); render(view);
  assert.equal(takeCanvas().length, 1);
  reset();
});

test('batch marks take any list of numbers, typed arrays too, and carry one header for the whole set', () => {
  const { ops } = record(ctx => { ctx.rects(new Float32Array([0, 0, 1, 2, 3, 3, 1, 1])); });
  assert.deepEqual(ops, [OP.RECTS, 2, 0, 0, 1, 2, 3, 3, 1, 1]);
  assert.throws(() => record(ctx => ctx.rects([1, 2, 3])), /VIEW_CANVAS: rects takes a flat list of numbers, 4 per mark/);
  assert.throws(() => record(ctx => ctx.points([1, 2], 0)), /VIEW_CANVAS: points takes a radius above 0/);
});

test('an odd dash list repeats, a solid one clears, and more than 16 lengths are refused', () => {
  const { ops } = record(ctx => {
    ctx.setLineDash([4, 2, 1]); ctx.lineDashOffset = 1; ctx.strokeRect(0, 0, 5, 5);
    ctx.setLineDash([]); ctx.strokeRect(0, 0, 5, 5);
  });
  assert.deepEqual(ops, [OP.LINE_DASH, 1, 6, 4, 2, 1, 4, 2, 1, OP.STROKE_RECT, 0, 0, 5, 5,
    OP.LINE_DASH, 1, 0, OP.STROKE_RECT, 0, 0, 5, 5]);
  assert.throws(() => record(ctx => ctx.setLineDash(new Array(17).fill(1))), /VIEW_CANVAS: setLineDash takes up to 16/);
});

test('roundRect radii follow the CSS shorthand and an arc remembers its direction', () => {
  const { ops } = record(ctx => { ctx.roundRect(0, 0, 8, 8, [1, 2]); ctx.arc(5, 5, 3, 0, Math.PI, true); });
  assert.deepEqual(ops, [OP.ROUND_RECT, 0, 0, 8, 8, 1, 2, 1, 2, OP.ARC, 5, 5, 3, 0, Math.PI, 1]);
  assert.throws(() => record(ctx => ctx.arc(0, 0, -1, 0, 1)), { name: 'IndexSizeError', code: 'VIEW_CANVAS' });
  record(ctx => ctx.arc(0, 0, -1, NaN, 1));
  record(ctx => {
    assert.throws(() => ctx.roundRect(0, 0, 1, 1, -1), RangeError);
    assert.throws(() => ctx.roundRect(0, 0, 1, 1, [1, 2, 3, 4, 5]), RangeError);
    assert.throws(() => ctx.roundRect(0, 0, 1, 1, ['1']), TypeError);
    ctx.roundRect(NaN, 0, 1, 1, -1);
    ctx.roundRect(0, 0, 1, 1, [NaN]);
    assert.throws(() => ctx.fill('both'), { name: 'TypeError', code: 'VIEW_CANVAS' });
    assert.throws(() => ctx.setLineDash(5), TypeError);
  });
});

test('every CSS color is taken; one the canvas cannot take is ignored, keeps the previous value and is said once', t => {
  const failures = [];
  globalThis.__lingxiaCanvasFailed = message => failures.push(message);
  t.after(() => { delete globalThis.__lingxiaCanvasFailed; });
  reset();
  const { ops, styles } = record(ctx => {
    for (const [value, shown] of [['#f00', '#ff0000'], ['rgb(0 0 255 / 50%)', 'rgba(0, 0, 255, 0.5)'], ['#00000003', 'rgba(0, 0, 0, 0.01)'], ['hsl(120 100% 25%)', '#008000'],
      ['rebeccapurple', '#663399'], ['Canvas', 'canvas'], ['accent/40', 'accent/40'], ['light-dark(#fff, #000)', 'light-dark(#ffffff,#000000)'],
      ['color-mix(in oklab, accent 40%, surface)', 'color-mix(in oklab, accent 40%, surface 60%)']]) {
      ctx.fillStyle = value;
      assert.equal(ctx.fillStyle, shown, value);
      ctx.fillRect(0, 0, 1, 1);
    }
    ctx.strokeStyle = 'accent';
    for (const bad of ['not a color', 'rgb(from red r g b)', 42, 'not a color']) ctx.strokeStyle = bad;
    assert.equal(ctx.strokeStyle, 'accent', 'an ignored value keeps the previous one');
  });
  assert.deepEqual(styles, ['canvas', 'accent/40', 'light-dark(#ffffff,#000000)', 'color-mix(in oklab, accent 40%, surface 60%)']);
  assert.deepEqual(ops.slice(0, 12), [OP.FILL_RGBA, 0xff0000ff, OP.FILL_RECT, 0, 0, 1, 1, OP.FILL_RGBA, 0x0000ff80, OP.FILL_RECT, 0, 0]);
  assert.equal(failures.length, 3, 'once per distinct value');
  assert.match(failures[0], /VIEW_CANVAS: strokeStyle = "not a color" was ignored \(invalid\); the previous value stays/);
  assert.match(failures[1], /\(valid CSS, not supported\)/);
  assert.match(failures[2], /strokeStyle = 42 was ignored \(invalid\)/);
});

test('a drawing past its own limits fails with VIEW_CANVAS', () => {
  const marks = new Array((limits.canvasMarks + 1) * 2).fill(1);
  assert.throws(() => record(ctx => ctx.points(marks, 1)), /VIEW_CANVAS: a drawing adds at most/);
  assert.throws(() => record(ctx => { for (let i = 0; i <= limits.canvasOps; i++) ctx.beginPath(); }), /VIEW_CANVAS: a drawing records at most \d+ commands/);
  const colors = Array.from({ length: 600 }, (_, i) => `app.color-${i}`);
  assert.throws(() => record(ctx => { for (const color of colors) { ctx.fillStyle = color; ctx.fillRect(0, 0, 1, 1); } }),
    /VIEW_CANVAS: a drawing names at most/);
});

test('<canvas> needs an aria-label, and ref takes a useCanvas handle on one canvas', () => {
  reset();
  assert.throws(() => render(() => h('page', {}, h('canvas', {}))), /VIEW_CANVAS: aria-label is required/);
  discard(); reset();
  assert.throws(() => render(() => h('page', {}, h('canvas', { ref: {}, 'aria-label': 'Chart' }))), /VIEW_CANVAS: ref takes the handle useCanvas\(\) returns/);
  discard(); reset();
  assert.throws(() => render(() => h('page', {}, h('canvas', { canvas: {}, 'aria-label': 'Chart' }))), /VIEW_PROP: canvas is not a property of <canvas>/);
  discard(); reset();
  assert.throws(() => render(() => { const pad = useCanvas(); return h('page', {}, h('canvas', { ref: pad, 'aria-label': 'A' }), h('canvas', { ref: pad, 'aria-label': 'B' })); }),
    /VIEW_CANVAS: a useCanvas handle attaches to one <canvas>/);
  discard();
});

test('paint records the picture once laid out, again on a new size, and an identical render sends nothing', () => {
  reset();
  const sizes = [];
  let renders = 0;
  const view = () => {
    renders++;
    return h('page', {}, h('canvas', { 'aria-label': 'Pad', 'data-testid': 'pad', paint: (ctx, size) => { sizes.push(size); ctx.fillRect(0, 0, size.width, size.height); } }));
  };
  let nodes = render(view);
  const id = byId(nodes, 'pad').props.canvasDrawing;
  assert.ok(Number.isInteger(id) && id > 0, 'the wire carries the canvas id');
  assert.deepEqual(sizes, [], 'never called before the canvas has a size');
  dispatch(byId(nodes, 'pad').props.onLayout, layout(320, 200));
  assert.equal(hasLocalUpdates(), false, 'a new size repaints without a render');
  assert.deepEqual(takeCanvas().map(([at, append, ops]) => [at, append, [...ops]]), [[id, 0, [OP.FILL_RECT, 0, 0, 320, 200]]]);
  assert.deepEqual(sizes, [{ width: 320, height: 200 }]);
  nodes = render(view);
  assert.equal(byId(nodes, 'pad').props.canvasDrawing, id, 'the same canvas across renders');
  assert.deepEqual(takeCanvas(), [], 'the same picture sends nothing');
  assert.equal(sizes.length, 2, 'paint runs on each render');
  dispatch(byId(nodes, 'pad').props.onLayout, layout(320, 200));
  assert.equal(sizes.length, 2, 'the same size paints nothing');
  assert.equal(renders, 2);
});

test('a handle draws and appends from handlers only, and after its canvas left does nothing, said once', t => {
  const warnings = [];
  globalThis.__lingxiaWarn = message => warnings.push(message);
  t.after(() => { delete globalThis.__lingxiaWarn; });
  reset();
  let pad, shown = true, renders = 0;
  const view = () => {
    renders++;
    pad = useCanvas();
    return h('page', {}, shown ? h('canvas', { ref: pad, 'aria-label': 'Live', 'data-testid': 'live' }) : null);
  };
  const nodes = render(view); takeCanvas();
  pad.draw((ctx, size) => ctx.fillRect(0, 0, size.width, 1));
  assert.deepEqual(takeCanvas(), [], 'a drawing waits for the first layout');
  dispatch(byId(nodes, 'live').props.onLayout, layout(30, 10));
  assert.deepEqual(takeCanvas().map(([, , ops]) => [...ops]), [[OP.FILL_RECT, 0, 0, 30, 1]]);
  pad.draw(ctx => ctx.points([1, 1], 2));
  pad.draw(ctx => ctx.points([2, 2], 2));
  assert.equal(hasLocalUpdates(), false, 'no render follows a drawing');
  const taken = takeCanvas();
  assert.deepEqual(taken.map(([, , ops]) => [...ops]), [[OP.POINTS, 2, 1, 2, 2]], 'a replacement supersedes the drawing still waiting');
  pad.draw(ctx => ctx.points([2, 2], 2));
  assert.deepEqual(takeCanvas(), [], 'the same picture sends nothing');
  assert.throws(() => render(() => { useCanvas().draw(() => {}); return h('page', {}); }), /VIEW_CANVAS: draw runs in a handler; in render, pass the picture as the <canvas> paint prop/);
  discard();
  shown = false; render(view);
  pad.draw(ctx => ctx.fillRect(0, 0, 1, 1));
  pad.append(ctx => ctx.fillRect(0, 0, 1, 1));
  assert.deepEqual(takeCanvas(), []);
  assert.equal(warnings.length, 1);
  assert.match(warnings[0], /VIEW_CANVAS: draw on a canvas did nothing: its <canvas> is not on the page/);
  assert.equal(renders, 2, 'drawing never rendered the page');
});

test('a canvas id is never reused', () => {
  reset();
  let shown = true;
  const view = () => h('page', {}, shown ? h('canvas', { 'aria-label': 'Gone', 'data-testid': 'gone', key: 'a' }) : null);
  const first = byId(render(view), 'gone').props.canvasDrawing;
  shown = false; render(view);
  shown = true;
  assert.ok(byId(render(view), 'gone').props.canvasDrawing > first);
});

test('the canvases of one frame share a budget: a drawing past it waits for the next frame', () => {
  reset();
  const big = Array.from({ length: 2 * 65000 }, (_, i) => i % 50);
  const many = Math.floor(limits.canvasWork / (big.length + 3)) + 1;
  const pads = [];
  const nodes = render(() => h('page', {}, ...Array.from({ length: many }, (_, i) => {
    const pad = pads[i] = useCanvas();
    return h('canvas', { ref: pad, 'aria-label': `Canvas ${i}`, 'data-testid': `c${i}` });
  })));
  pads.forEach((_, i) => dispatch(byId(nodes, `c${i}`).props.onLayout, layout(10, 10)));
  pads.forEach(pad => pad.draw(ctx => ctx.points(big, 1)));
  const first = takeCanvas();
  assert.equal(first.length, many - 1, 'what fits the budget');
  assert.ok(first.reduce((sum, entry) => sum + entry[2].length, 0) <= limits.canvasWork);
  const rest = takeCanvas();
  assert.deepEqual(rest.map(([id]) => id), [byId(nodes, `c${many - 1}`).props.canvasDrawing], 'the last waits, in order');
  assert.deepEqual(takeCanvas(), []);
});

test('append sends only its own calls, from the default state, and a draw replaces everything appended', () => {
  reset();
  let pad;
  const nodes = render(() => { pad = useCanvas(); return h('page', {}, h('canvas', { ref: pad, 'aria-label': 'Ink', 'data-testid': 'ink' })); });
  dispatch(byId(nodes, 'ink').props.onLayout, layout(10, 10));
  pad.draw(ctx => { ctx.strokeStyle = 'accent'; ctx.lineWidth = 4; ctx.beginPath(); ctx.moveTo(0, 0); ctx.lineTo(1, 1); ctx.stroke(); });
  pad.append(ctx => { ctx.beginPath(); ctx.moveTo(1, 1); ctx.lineTo(2, 2); ctx.stroke(); });
  let taken = takeCanvas();
  assert.deepEqual(taken.map(entry => entry[1]), [0, 1]);
  assert.deepEqual([...taken[1][2]], [OP.BEGIN_PATH, OP.MOVE, 1, 1, OP.LINE, 2, 2, OP.STROKE], 'nothing of the first drawing, and its state is not carried');
  pad.append(ctx => ctx.fillRect(0, 0, 1, 1));
  pad.draw(ctx => ctx.fillRect(0, 0, 2, 2));
  taken = takeCanvas();
  assert.deepEqual(taken.map(entry => [entry[1], [...entry[2]]]), [[0, [OP.FILL_RECT, 0, 0, 2, 2]]], 'a draw supersedes the appends still waiting');
  pad.append(() => {});
  assert.deepEqual(takeCanvas(), [], 'an empty append sends nothing');
});

test('limits bound one append, not what it extends; a draw past a limit keeps the picture and is reported once', t => {
  const native = heard(t);
  reset();
  let pad, n = 0;
  const view = () => { pad = useCanvas(); return h('page', {}, h('text', {}, `n ${n}`), h('canvas', { ref: pad, 'aria-label': 'Full', 'data-testid': 'full', paint: ctx => ctx.points([0, 0], 1) })); };
  const nodes = render(view);
  dispatch(byId(nodes, 'full').props.onLayout, layout(10, 10));
  takeCanvas();
  assert.throws(() => render(() => { useCanvas().append(() => {}); return h('page', {}); }), /VIEW_CANVAS: append runs in a handler/);
  discard();
  const every = new Array(limits.canvasMarks * 2 - 2).fill(1);
  pad.append(ctx => ctx.points(every, 1));
  pad.append(ctx => ctx.points([1, 1], 1));
  assert.equal(takeCanvas().length, 2, 'native flattens what the appends add up to');
  // One recording past a limit is not sent, and never throws into the handler.
  const past = new Array(limits.canvasMarks * 2 + 2).fill(1);
  pad.draw(ctx => ctx.points(past, 1));
  pad.draw(ctx => ctx.points(past, 1));
  pad.append(ctx => ctx.points(past, 1));
  assert.deepEqual(takeCanvas(), []);
  assert.deepEqual(native.failures, [
    'VIEW_CANVAS: draw of a canvas was not shown, the previous picture stays: VIEW_CANVAS: a drawing adds at most 65536 marks',
    'VIEW_CANVAS: append of a canvas was not shown, the previous picture stays: VIEW_CANVAS: a drawing adds at most 65536 marks',
  ]);
  // An author error still throws.
  assert.throws(() => pad.draw(ctx => ctx.arc(0, 0, -1, 0, 1)), { name: 'IndexSizeError' });
  n++; render(view);
  assert.deepEqual(takeCanvas().map(([, append, ops]) => [append, [...ops]]), [[0, [OP.POINTS, 1, 1, 0, 0]]], 'the render repaints from paint');
});

test('ellipse and arcTo record as the context takes them, and negative radii throw', () => {
  const { ops } = record(ctx => {
    ctx.beginPath();
    ctx.ellipse(50, 50, 20, 10, Math.PI / 4, 0, Math.PI, true);
    ctx.arcTo(0, 0, 10, 0, 5);
    ctx.ellipse(1, 1, NaN, 1, 0, 0, 1);
    ctx.arcTo(0, 0, 1, Infinity, 1);
  });
  assert.deepEqual(ops, [OP.BEGIN_PATH, OP.ELLIPSE, 50, 50, 20, 10, Math.PI / 4, 0, Math.PI, 1, OP.ARC_TO, 0, 0, 10, 0, 5], 'a non-finite argument drops the call');
  assert.throws(() => record(ctx => ctx.ellipse(0, 0, -1, 1, 0, 0, 1)), { name: 'IndexSizeError', code: 'VIEW_CANVAS' });
  assert.throws(() => record(ctx => ctx.arcTo(0, 0, 1, 1, -1)), { name: 'IndexSizeError', code: 'VIEW_CANVAS' });
  record(ctx => { ctx.ellipse(0, 0, -1, 1, 0, Infinity, 1); ctx.arcTo(NaN, 0, 1, 1, -1); });
});

test('transform multiplies, resetTransform and setTransform replace, and save keeps the matrix', () => {
  const { ops } = record(ctx => {
    ctx.translate(10, 0);
    ctx.transform(2, 0, 0, 2, 0, 0);
    ctx.save();
    ctx.resetTransform();
    ctx.restore();
    ctx.setTransform(1, 0, 0, 1, NaN, 0);
  });
  assert.deepEqual(ops, [
    OP.TRANSFORM, 1, 0, 0, 1, 10, 0, OP.TRANSFORM, 2, 0, 0, 2, 0, 0,
    OP.SAVE, OP.SET_TRANSFORM, 1, 0, 0, 1, 0, 0, OP.RESTORE,
  ]);
  assert.throws(() => record(ctx => { ctx.scale(100, 100); ctx.scale(1000, 1); }), /VIEW_CANVAS: a transform scales past 10000/);
});

test('miterLimit starts at 10, ignores a value that is not above 0, and reaches the stream with a stroke', () => {
  const { ops } = record(ctx => {
    assert.equal(ctx.miterLimit, 10);
    ctx.miterLimit = 0; ctx.miterLimit = -1; ctx.miterLimit = NaN;
    assert.equal(ctx.miterLimit, 10);
    ctx.miterLimit = 3;
    assert.equal(ctx.miterLimit, 3);
    ctx.fillRect(0, 0, 1, 1);
    ctx.strokeRect(0, 0, 1, 1);
  });
  assert.deepEqual(ops, [OP.FILL_RECT, 0, 0, 1, 1, OP.MITER_LIMIT, 3, OP.STROKE_RECT, 0, 0, 1, 1]);
});

test('clearRect records without paint state and drops a non-finite call', () => {
  const { ops, styles } = record(ctx => {
    ctx.fillStyle = 'accent'; ctx.globalAlpha = 0.5;
    ctx.clearRect(1, 1, 2, 2);
    ctx.clearRect(NaN, 0, 1, 1);
  });
  assert.deepEqual(ops, [OP.CLEAR_RECT, 1, 1, 2, 2]);
  assert.deepEqual(styles, []);
});

test('a gradient goes ahead of the fill that uses it, its stops sorted, and again once a stop is added', () => {
  let shown;
  const { ops, styles } = record(ctx => {
    const g = ctx.createLinearGradient(0, 0, 100, 0);
    g.addColorStop(1, 'accent');
    g.addColorStop(0, '#ff0000');
    g.addColorStop(0, '#00ff00');
    ctx.fillStyle = g;
    shown = ctx.fillStyle;
    ctx.fillRect(0, 0, 1, 1);
    ctx.fillRect(1, 1, 1, 1);
    g.addColorStop(0.5, 'accent');
    ctx.fillRect(2, 2, 1, 1);
    ctx.strokeStyle = ctx.createConicGradient(1, 50, 50);
    ctx.strokeRect(0, 0, 1, 1);
  });
  assert.equal(typeof shown.addColorStop, 'function', 'fillStyle reads back the gradient');
  assert.deepEqual(styles, ['accent']);
  const red = [1, 0xff0000ff], green = [1, 0x00ff00ff], accent = [0, 0];
  assert.deepEqual(ops, [
    OP.GRADIENT, 0, 0, 0, 100, 0, 3, 0, ...red, 0, ...green, 1, ...accent, OP.FILL_GRADIENT, 0, OP.FILL_RECT, 0, 0, 1, 1,
    OP.FILL_RECT, 1, 1, 1, 1,
    OP.GRADIENT, 0, 0, 0, 100, 0, 4, 0, ...red, 0, ...green, 0.5, ...accent, 1, ...accent, OP.FILL_GRADIENT, 1, OP.FILL_RECT, 2, 2, 1, 1,
    OP.GRADIENT, 2, 1, 50, 50, 0, OP.STROKE_GRADIENT, 2, OP.STROKE_RECT, 0, 0, 1, 1,
  ]);
});

test('gradients refuse what the standard refuses', () => {
  record(ctx => {
    assert.throws(() => ctx.createLinearGradient(0, 0, NaN, 0), TypeError);
    assert.throws(() => ctx.createRadialGradient(0, 0, -1, 0, 0, 1), { name: 'IndexSizeError', code: 'VIEW_CANVAS' });
    const g = ctx.createRadialGradient(0, 0, 0, 0, 0, 5);
    assert.throws(() => g.addColorStop(1.5, 'accent'), { name: 'IndexSizeError', code: 'VIEW_CANVAS' });
    assert.throws(() => g.addColorStop(Infinity, 'accent'), { name: 'TypeError', code: 'VIEW_CANVAS' });
    assert.throws(() => g.addColorStop(0, 'not a color'), { name: 'SyntaxError', code: 'VIEW_CANVAS' });
    assert.throws(() => g.addColorStop(0, 'color(--brand 1 0 0)'), { name: 'SyntaxError' });
    g.addColorStop(0, 'rgb(255 0 0)'); g.addColorStop(0, 'currentColor');
    for (let i = 2; i < 64; i++) g.addColorStop(i / 64, 'accent');
    assert.throws(() => g.addColorStop(1, 'accent'), /VIEW_CANVAS: a gradient takes at most 64 color stops/);
  });
});

test('text sends its font, alignment and baseline once, its strings through one table', () => {
  const { ops, texts } = record(ctx => {
    assert.equal(ctx.font, '10px sans-serif');
    ctx.font = 'italic bold 16px/2 "Inter", sans-serif';
    assert.equal(ctx.font, 'italic bold 16px "Inter", sans-serif');
    ctx.textAlign = 'center'; ctx.textAlign = 'middle';
    ctx.textBaseline = 'top';
    ctx.fillText('Hi\tthere', 10, 20);
    ctx.fillText('Hi\tthere', 10, 40, 50);
    ctx.fillText('', 0, 0);
    ctx.fillText('x', 0, 0, 0);
    ctx.fillText('x', NaN, 0);
    ctx.direction = 'rtl';
    ctx.strokeText(42, 0, 0);
  });
  assert.deepEqual(texts, ['Inter\nsans', 'Hi there', '42']);
  assert.deepEqual(ops, [
    OP.FONT, 16, 0, 700, 1, 0, 0, OP.TEXT_ALIGN, 4, OP.TEXT_BASELINE, 0, OP.FILL_TEXT, 1, 10, 20, 0,
    OP.FILL_TEXT, 1, 10, 40, 1, 50,
    OP.DIRECTION, 1, OP.STROKE_TEXT, 2, 0, 0, 0,
  ]);
});

test('font takes the CSS shorthand; one it cannot take is ignored and keeps the font', t => {
  const failures = [];
  globalThis.__lingxiaCanvasFailed = message => failures.push(message);
  t.after(() => { delete globalThis.__lingxiaCanvasFailed; });
  reset();
  const { ops, texts } = record(ctx => {
    for (const bad of ['12px', 'bold serif', 'caption', 20000 + 'px serif', 'small-caps small-caps 12px serif']) ctx.font = bad;
    assert.equal(ctx.font, '10px sans-serif');
    ctx.font = '12pt serif';
    assert.equal(ctx.font, '16px serif');
    ctx.font = 'bolder 1.5em/3 "Noto Sans SC", Inter, system-ui, monospace';
    assert.equal(ctx.font, 'bold 1.5em "Noto Sans SC", Inter, system-ui, monospace', 'em stays: the element resolves it');
    ctx.fillText('a', 0, 0);
    ctx.font = 'oblique 10deg large ui-monospace';
    ctx.fillText('b', 0, 0);
  });
  assert.deepEqual(texts, ['Noto Sans SC\nInter\nui-sans', 'a', 'ui-mono', 'b'], 'system-ui and ui-monospace are the platform faces');
  assert.deepEqual(ops, [OP.FONT, 1.5, 1, 700, 0, 0, 0, OP.FILL_TEXT, 1, 0, 0, 0, OP.FONT, 1.2, 2, 400, 2, 10, 2, OP.FILL_TEXT, 3, 0, 0, 0]);
  assert.equal(failures.length, 5);
  assert.match(failures.find(m => m.includes('caption')), /\(valid CSS, not supported\)/);
  assert.match(failures.find(m => m.includes('"12px"')), /\(invalid\)/);
});

test('a drawing with a relative font size is sent again on each paint, so native re-resolves it', () => {
  reset();
  const view = () => h('page', {}, h('canvas', { 'aria-label': 'Em', 'data-testid': 'em', paint: ctx => { ctx.font = '2em serif'; ctx.fillText('A', 0, 10); } }));
  const nodes = render(view);
  dispatch(byId(nodes, 'em').props.onLayout, layout(10, 10));
  assert.equal(takeCanvas().length, 1);
  render(view);
  assert.equal(takeCanvas().length, 1, 'the same recording, sent again');
});

test('drawImage takes its three forms, a source string, and sends smoothing and alpha with it', () => {
  const { ops, texts } = record(ctx => {
    ctx.drawImage('public/a.png', 1, 2);
    ctx.globalAlpha = 0.5;
    ctx.imageSmoothingEnabled = 0;
    assert.equal(ctx.imageSmoothingEnabled, false);
    ctx.drawImage('public/a.png', 1, 2, 3, 4);
    ctx.drawImage('public/b.png', 0, 0, 5, 5, 1, 2, 3, 4);
    ctx.drawImage('public/b.png', 0, NaN);
  });
  assert.deepEqual(texts, ['public/a.png', 'public/b.png']);
  assert.deepEqual(ops, [
    OP.DRAW_IMAGE, 0, 0, 1, 2,
    OP.ALPHA, 0.5, OP.SMOOTHING, 0, OP.DRAW_IMAGE, 0, 1, 1, 2, 3, 4,
    OP.DRAW_IMAGE, 1, 2, 0, 0, 5, 5, 1, 2, 3, 4,
  ]);
  record(ctx => {
    assert.throws(() => ctx.drawImage('a.png', 1, 2, 3), TypeError);
    assert.throws(() => ctx.drawImage({}, 1, 2), TypeError);
    assert.throws(() => ctx.drawImage('', 1, 2), /VIEW_CANVAS: drawImage takes a source/);
  });
});

test('getTransform and getLineDash read back what was set, and setTransform takes a matrix too', () => {
  const { ops } = record(ctx => {
    assert.equal(ctx.getTransform().isIdentity, true);
    ctx.translate(5, 0);
    ctx.scale(2, 3);
    const m = ctx.getTransform();
    assert.deepEqual([m.a, m.b, m.c, m.d, m.e, m.f], [2, 0, 0, 3, 5, 0]);
    assert.equal(m.m41, 5);
    ctx.setTransform({ a: 1, d: 1, m41: 4 });
    assert.deepEqual([...Object.values(ctx.getTransform())].slice(0, 6), [1, 0, 0, 1, 4, 0]);
    ctx.setTransform(m);
    assert.equal(ctx.getTransform().d, 3);
    ctx.setTransform();
    assert.equal(ctx.getTransform().isIdentity, true);
    assert.throws(() => ctx.setTransform({ a: 1, m11: 2 }), TypeError);
    ctx.setLineDash([1, 2, 3]);
    const dash = ctx.getLineDash();
    assert.deepEqual(dash, [1, 2, 3, 1, 2, 3]);
    dash.push(9);
    assert.deepEqual(ctx.getLineDash(), [1, 2, 3, 1, 2, 3], 'a copy');
    ctx.setLineDash([]);
    assert.deepEqual(ctx.getLineDash(), []);
  });
  assert.deepEqual(ops.slice(0, 14), [OP.TRANSFORM, 1, 0, 0, 1, 5, 0, OP.TRANSFORM, 2, 0, 0, 3, 0, 0]);
});

test('every settable property reads back its default and what it was set to', () => {
  record(ctx => {
    const defaults = {
      fillStyle: 'currentColor', strokeStyle: 'currentColor', globalAlpha: 1, lineWidth: 1, lineCap: 'butt', lineJoin: 'miter',
      miterLimit: 10, lineDashOffset: 0, font: '10px sans-serif', textAlign: 'start', textBaseline: 'alphabetic',
      direction: 'inherit', imageSmoothingEnabled: true,
    };
    for (const [key, value] of Object.entries(defaults)) assert.equal(ctx[key], value, key);
    const set = {
      fillStyle: 'accent', strokeStyle: '#ff0000', globalAlpha: 0.5, lineWidth: 3, lineCap: 'round', lineJoin: 'bevel',
      miterLimit: 4, lineDashOffset: 2, font: 'bold 12px serif', textAlign: 'center', textBaseline: 'top',
      direction: 'rtl', imageSmoothingEnabled: false,
    };
    for (const [key, value] of Object.entries(set)) { ctx[key] = value; assert.equal(ctx[key], value, key); }
  });
});


// Frames: native hears which canvases animate, then asks for the frames of those it shows.
function heard(t) {
  const out = { ids: [], failures: [] };
  globalThis.__lingxiaCanvasAnimating = ids => out.ids.push(ids);
  globalThis.__lingxiaCanvasFailed = message => out.failures.push(message);
  t.after(() => { delete globalThis.__lingxiaCanvasAnimating; delete globalThis.__lingxiaCanvasFailed; });
  return out;
}
const ops = () => takeCanvas().map(([, , stream]) => [...stream]);

test('paintFrame runs on the canvas clock: 0 first, timeMs only by delivered frames, deltaMs clamped to 100 ms', t => {
  const native = heard(t);
  reset();
  const frames = [];
  let on = true;
  const view = () => h('page', {}, h('canvas', { 'aria-label': 'Spin', 'data-testid': 'spin',
    paintFrame: on ? (ctx, frame) => { frames.push(frame); ctx.fillRect(0, 0, frame.timeMs, 1); } : undefined }));
  const nodes = render(view);
  const id = byId(nodes, 'spin').props.canvasDrawing;
  assert.equal(native.ids.at(-1), String(id), 'native hears the animated canvas');
  assert.equal(canvasFrame(1000, [id]), 0, 'never called before the canvas has a size; asked again next frame');
  assert.deepEqual(frames, []);
  dispatch(byId(nodes, 'spin').props.onLayout, layout(40, 20));
  assert.equal(canvasFrame(5000, [id]), 0, 'the next frame is due');
  canvasFrame(5016, [id]);
  canvasFrame(5033, [id + 1]);
  canvasFrame(9000, [id]);
  assert.deepEqual(frames, [
    { width: 40, height: 20, timeMs: 0, deltaMs: 0 },
    { width: 40, height: 20, timeMs: 16, deltaMs: 16 },
    { width: 40, height: 20, timeMs: 116, deltaMs: 100 },
  ], 'a canvas native does not show gets no frame; a long gap counts 100 ms');
  assert.deepEqual(ops().at(-1), [OP.FILL_RECT, 0, 0, 116, 1]);
  on = false; render(view);
  assert.equal(native.ids.at(-1), '', 'removing paintFrame stops it');
  assert.equal(canvasFrame(9016, [id]), -1);
  assert.deepEqual(takeCanvas(), [], 'the last frame stays');
  on = true; render(view);
  canvasFrame(9500, [id]);
  assert.equal(frames.at(-1).timeMs, 0, 'a new paintFrame starts its clock again');
});

test('frameRate caps the frames and says when the next is due; a still page gets only the first frame', t => {
  heard(t);
  reset();
  const times = [];
  const nodes = render(() => h('page', {}, h('canvas', { 'aria-label': 'Slow', 'data-testid': 'slow', frameRate: 30, paintFrame: (ctx, frame) => times.push(frame.timeMs) })));
  const id = byId(nodes, 'slow').props.canvasDrawing;
  dispatch(byId(nodes, 'slow').props.onLayout, layout(10, 10));
  assert.equal(canvasFrame(0, [id], true), -1, 'the first frame runs even when still, and nothing more is due');
  assert.equal(canvasFrame(16, [id], true), -1);
  assert.deepEqual(times, [0]);
  const due = canvasFrame(16.7, [id]);
  assert.ok(due > 16.7 && due <= 33.4, `due at ${due}`);
  canvasFrame(33.4, [id]);
  canvasFrame(50, [id]);
  canvasFrame(66.8, [id]);
  assert.deepEqual(times.map(Math.round), [0, 33, 67]);
});

test('with paint and paintFrame, paint shows until a frame runs and again once paintFrame stops', t => {
  heard(t);
  reset();
  let on = true, n = 0;
  const view = () => h('page', {}, h('text', {}, `n ${n}`), h('canvas', { 'aria-label': 'Both', 'data-testid': 'both',
    paint: ctx => ctx.fillRect(0, 0, 1, 1), paintFrame: on ? (ctx, frame) => ctx.fillRect(0, 0, 2, frame.timeMs + 1) : undefined }));
  const nodes = render(view);
  const id = byId(nodes, 'both').props.canvasDrawing;
  dispatch(byId(nodes, 'both').props.onLayout, layout(10, 10));
  assert.deepEqual(ops(), [[OP.FILL_RECT, 0, 0, 1, 1]], 'paint before any frame');
  canvasFrame(0, [id]);
  assert.deepEqual(ops(), [[OP.FILL_RECT, 0, 0, 2, 1]]);
  n++; render(view);
  assert.deepEqual(takeCanvas(), [], 'a render does not put paint over the running frames');
  on = false; render(view);
  assert.deepEqual(ops(), [[OP.FILL_RECT, 0, 0, 1, 1]], 'paint shows once no frame runs');
});

test('an paintFrame that throws stops, shows paint and is reported, until a render passes a new one', t => {
  const native = heard(t);
  reset();
  let boom = false, fresh = false, n = 0;
  const failing = (ctx, frame) => { if (boom) throw Error('bad'); ctx.fillRect(0, 0, frame.width, 1); };
  const steady = (ctx, frame) => ctx.fillRect(0, 0, frame.width, 2);
  const other = (ctx, frame) => ctx.fillRect(0, 0, frame.width, 3);
  const view = () => h('page', {}, h('text', {}, `n ${n}`),
    h('canvas', { 'aria-label': 'A', 'data-testid': 'a', paint: ctx => ctx.fillRect(0, 0, 1, 1), paintFrame: fresh ? other : failing }),
    h('canvas', { 'aria-label': 'B', 'data-testid': 'b', paintFrame: steady }));
  const nodes = render(view);
  const a = byId(nodes, 'a').props.canvasDrawing, b = byId(nodes, 'b').props.canvasDrawing;
  dispatch(byId(nodes, 'a').props.onLayout, layout(10, 10));
  dispatch(byId(nodes, 'b').props.onLayout, layout(10, 10));
  canvasFrame(0, [a, b]);
  takeCanvas();
  boom = true;
  canvasFrame(8, [a, b]);
  assert.equal(native.failures.length, 1);
  assert.match(native.failures[0], /^VIEW_CANVAS: paintFrame of a canvas threw and stopped until a render passes a new one: bad/);
  assert.deepEqual(ops(), [[OP.FILL_RECT, 0, 0, 1, 1]], 'paint shows for the stopped canvas; the other runs on, unchanged');
  assert.equal(native.ids.at(-1), String(b), 'only the failed canvas stops');
  n++; render(view);
  canvasFrame(16, [a, b]);
  assert.equal(native.failures.length, 1, 'the same paintFrame stays stopped across renders');
  fresh = true; n++; render(view);
  assert.equal(native.ids.at(-1), `${a},${b}`, 'a new paintFrame runs again');
  takeCanvas();
  canvasFrame(33, [a, b]);
  assert.deepEqual(ops()[0], [OP.FILL_RECT, 0, 0, 10, 3]);
});

test('a frame past a recording limit is skipped, keeps the picture and the clock, and is reported once', t => {
  const native = heard(t);
  reset();
  let big = false;
  const every = new Array(limits.canvasMarks * 2 + 2).fill(1);
  const times = [];
  const nodes = render(() => h('page', {}, h('canvas', { 'aria-label': 'Big', 'data-testid': 'big',
    paintFrame: (ctx, frame) => { times.push(frame.timeMs); ctx.points(big ? every : [1, 1], 1); } })));
  const id = byId(nodes, 'big').props.canvasDrawing;
  dispatch(byId(nodes, 'big').props.onLayout, layout(10, 10));
  canvasFrame(0, [id]);
  takeCanvas();
  big = true;
  assert.equal(canvasFrame(16, [id]), 0, 'the next frame tries again');
  canvasFrame(33, [id]);
  assert.deepEqual(takeCanvas(), [], 'the picture stays');
  assert.equal(native.failures.length, 1, 'reported once');
  assert.match(native.failures[0], /^VIEW_CANVAS: paintFrame of a canvas was not shown, the previous picture stays: VIEW_CANVAS: a drawing adds at most/);
  assert.equal(native.ids.at(-1), String(id), 'it keeps animating');
  big = false;
  canvasFrame(50, [id]);
  assert.deepEqual(times, [0, 16, 33, 50], 'skipped frames do not advance the clock past the gap');
});

test('globalCompositeOperation takes every keyword, reaches the stream with a draw, and reports one it cannot draw', t => {
  const failures = [];
  globalThis.__lingxiaCanvasFailed = message => failures.push(message);
  t.after(() => { delete globalThis.__lingxiaCanvasFailed; });
  reset();
  const { ops } = record(ctx => {
    assert.equal(ctx.globalCompositeOperation, 'source-over');
    for (const mode of ['destination-out', 'lighter', 'multiply', 'screen', 'luminosity', 'copy']) {
      ctx.globalCompositeOperation = mode;
      assert.equal(ctx.globalCompositeOperation, mode);
    }
    ctx.globalCompositeOperation = 'multiply';
    ctx.globalCompositeOperation = 'clear';
    ctx.globalCompositeOperation = 'Multiply';
    assert.equal(ctx.globalCompositeOperation, 'multiply', 'an ignored value keeps the previous one');
    ctx.fillRect(0, 0, 1, 1);
    ctx.drawImage('a.png', 0, 0);
  });
  assert.deepEqual(ops, [OP.COMPOSITE, 11, OP.FILL_RECT, 0, 0, 1, 1, OP.DRAW_IMAGE, 0, 0, 0, 0]);
  assert.match(failures[0], /globalCompositeOperation = "clear" was ignored \(valid CSS, not supported\)/);
  assert.match(failures[1], /globalCompositeOperation = "Multiply" was ignored \(invalid\)/);
});

test('a Path2D is sent once per version and named at each fill, stroke and clip', () => {
  const { ops } = record(ctx => {
    const p = new Path2D();
    p.rect(0, 0, 4, 4);
    ctx.fill(p); ctx.stroke(p); ctx.clip(p, 'evenodd');
    p.lineTo(9, 9);
    ctx.fill(p, 'evenodd');
  });
  assert.deepEqual(ops, [
    OP.PATH, 5, OP.RECT, 0, 0, 4, 4, OP.FILL_PATH, 0, 0, OP.STROKE_PATH, 0, OP.CLIP_PATH, 0, 1,
    OP.PATH, 8, OP.RECT, 0, 0, 4, 4, OP.LINE, 9, 9, OP.FILL_PATH, 1, 1,
  ]);
  record(ctx => {
    assert.throws(() => ctx.stroke({}), { name: 'TypeError', code: 'VIEW_CANVAS' });
    assert.throws(() => ctx.fill(new Path2D(), 'both'), TypeError);
  });
});

test('Path2D takes SVG path data up to its first error, copies, and adds a path under a transform', () => {
  const { ops } = record(ctx => {
    const svg = new Path2D('M1 2 l3 0 H8 v2 C 1 1 2 2 3 3 s4 4 5 5 Q1 1 2 2 t3 3 z M0 0 L 5 x 9 9');
    ctx.fill(svg);
    const copy = new Path2D(svg);
    const sum = new Path2D();
    sum.addPath(copy, { a: 2, d: 2, e: 10 });
    ctx.fill(sum);
  });
  const path = [OP.MOVE, 1, 2, OP.LINE, 4, 2, OP.LINE, 8, 2, OP.LINE, 8, 4, OP.CUBIC, 1, 1, 2, 2, 3, 3,
    // `s` mirrors the previous control point, `t` the previous quadratic one.
    OP.CUBIC, 4, 4, 7, 7, 8, 8, OP.QUAD, 1, 1, 2, 2, OP.QUAD, 3, 3, 5, 5, OP.CLOSE, OP.MOVE, 0, 0];
  assert.deepEqual(ops, [OP.PATH, path.length, ...path, OP.FILL_PATH, 0, 0,
    OP.PATH, path.length + 14, OP.SET_TRANSFORM, 2, 0, 0, 2, 10, 0, ...path, OP.SET_TRANSFORM, 1, 0, 0, 1, 0, 0, OP.FILL_PATH, 1, 0]);
});

test('isPointInPath and isPointInStroke answer in JS, for the current path and a Path2D, as the standard defines them', () => {
  record(ctx => {
    const square = new Path2D('M10 10 h20 v20 h-20 Z');
    assert.equal(ctx.isPointInPath(square, 15, 15), true);
    assert.equal(ctx.isPointInPath(square, 10, 20), true, 'the edge is inside');
    assert.equal(ctx.isPointInPath(square, 5, 5), false);
    const ring = new Path2D(); ring.rect(0, 0, 10, 10); ring.rect(2, 2, 6, 6);
    assert.equal(ctx.isPointInPath(ring, 5, 5), true, 'nonzero fills the hole of a same-direction ring');
    assert.equal(ctx.isPointInPath(ring, 5, 5, 'evenodd'), false);
    assert.throws(() => ctx.isPointInPath(ring, 5, 5, 'odd'), TypeError);
    assert.equal(ctx.isPointInPath(NaN, 5), false);
    ctx.lineWidth = 4;
    assert.equal(ctx.isPointInStroke(square, 8, 20), true, 'half the width outside the edge');
    assert.equal(ctx.isPointInStroke(square, 7.5, 20), false);
    assert.equal(ctx.isPointInStroke(square, 20, 20), false);
    // The transform moves the path, not the point; a scaled stroke widens with it.
    ctx.scale(2, 2);
    assert.equal(ctx.isPointInPath(square, 15, 15), false);
    assert.equal(ctx.isPointInPath(square, 30, 30), true);
    assert.equal(ctx.isPointInStroke(square, 16.5, 40), true);
    ctx.resetTransform();
    // The current path keeps where it was built: a later transform does not move it.
    ctx.beginPath(); ctx.translate(100, 0); ctx.moveTo(0, 0); ctx.lineTo(20, 0);
    ctx.resetTransform();
    assert.equal(ctx.isPointInStroke(110, 1), true);
    assert.equal(ctx.isPointInStroke(10, 1), false);
    // Caps: butt stops at the end, square reaches half the width past it, round as a disc.
    assert.equal(ctx.isPointInStroke(121, 0), false);
    ctx.lineCap = 'square';
    assert.equal(ctx.isPointInStroke(121, 0), true);
    // Dashes leave gaps.
    ctx.lineCap = 'butt'; ctx.setLineDash([5, 5]);
    assert.equal(ctx.isPointInStroke(102, 0), true);
    assert.equal(ctx.isPointInStroke(107, 0), false);
    ctx.setLineDash([]);
    // A miter join reaches its tip within the limit; a bevel cuts it off.
    const corner = new Path2D('M0 0 L20 0 L20 20');
    ctx.lineWidth = 4;
    assert.equal(ctx.isPointInStroke(corner, 21.8, -1.8), true);
    ctx.lineJoin = 'bevel';
    assert.equal(ctx.isPointInStroke(corner, 21.8, -1.8), false);
  });
});

test('lines strokes one polyline in one command, dropping a non-finite pair', () => {
  const { ops } = record(ctx => { ctx.lineWidth = 2; ctx.lines([0, 0, 5, NaN, 10, 10, 20, 0]); ctx.lines([1, 1]); });
  assert.deepEqual(ops, [OP.LINE_WIDTH, 2, OP.LINES, 3, 0, 0, 10, 10, 20, 0]);
  assert.throws(() => record(ctx => ctx.lines([1, 2, 3])), /VIEW_CANVAS: lines takes a flat list of numbers, 2 per mark/);
});

test('reset closes the saves, clears the canvas and returns every setting to its default', () => {
  const { ops } = record(ctx => {
    ctx.save(); ctx.fillStyle = 'accent'; ctx.translate(5, 5); ctx.globalCompositeOperation = 'xor'; ctx.letterSpacing = '3px';
    ctx.fillRect(0, 0, 1, 1);
    ctx.reset();
    assert.equal(ctx.fillStyle, 'currentColor');
    assert.equal(ctx.globalCompositeOperation, 'source-over');
    assert.equal(ctx.letterSpacing, '0px');
    assert.equal(ctx.getTransform().isIdentity, true);
    ctx.fillRect(0, 0, 1, 1);
    ctx.restore();
  });
  // The restore after reset is unmatched and does nothing.
  assert.deepEqual(ops.slice(ops.indexOf(OP.RESET) - 1), [OP.RESTORE, OP.RESET, OP.FILL_RECT, 0, 0, 1, 1]);
});

test('text settings read back as set, ignore what they do not take, and reach the stream with text', () => {
  const { ops } = record(ctx => {
    const defaults = { letterSpacing: '0px', wordSpacing: '0px', fontKerning: 'auto', fontStretch: 'normal', fontVariantCaps: 'normal', textRendering: 'auto', imageSmoothingQuality: 'low' };
    for (const [key, value] of Object.entries(defaults)) assert.equal(ctx[key], value, key);
    const set = { letterSpacing: '0.1em', wordSpacing: '3pt', fontKerning: 'none', fontStretch: 'condensed', fontVariantCaps: 'all-small-caps', textRendering: 'geometricPrecision', imageSmoothingQuality: 'high' };
    for (const [key, value] of Object.entries(set)) { ctx[key] = value; assert.equal(ctx[key], value, key); ctx[key] = 'bogus'; assert.equal(ctx[key], value, `${key} keeps its value`); }
    ctx.letterSpacing = '10%'; assert.equal(ctx.letterSpacing, '0.1em');
    ctx.fillText('a', 0, 0);
    ctx.drawImage('a.png', 0, 0);
    // The font shorthand sets the stretch and caps it names.
    ctx.font = 'small-caps expanded 12px serif';
    assert.deepEqual([ctx.fontStretch, ctx.fontVariantCaps], ['expanded', 'small-caps']);
    ctx.font = '12px serif';
    assert.deepEqual([ctx.fontStretch, ctx.fontVariantCaps], ['normal', 'normal']);
  });
  assert.deepEqual(ops.slice(0, 8), [OP.TEXT_STYLE, 0.1, 1, 4, 0, 2, 75, 2]);
  assert.deepEqual(ops.slice(-7), [OP.SMOOTHING, 3, OP.DRAW_IMAGE, 1, 0, 0, 0], 'high quality smoothing');
});

test('measureText asks native with the font and the canvas, and places its box by alignment and baseline', t => {
  const asked = [];
  // Raw: width, ink left and right, ink above and below the baseline, ascent, descent, size.
  globalThis.__lingxiaCanvasMeasure = (spec, text) => { asked.push([spec, text]); return JSON.stringify([40, 1, 39, 7, 2, 9, 3, 12]); };
  t.after(() => { delete globalThis.__lingxiaCanvasMeasure; });
  record(ctx => {
    ctx.font = 'bold 1.5em Inter, serif';
    let m = ctx.measureText('Hi\tthere');
    assert.deepEqual(asked[0], ['0|1.5|1|700|0|0|0|0|0|0|0|100|0|0|Inter\nserif', 'Hi there']);
    assert.deepEqual([m.width, m.actualBoundingBoxLeft, m.actualBoundingBoxRight, m.actualBoundingBoxAscent, m.actualBoundingBoxDescent],
      [40, -1, 39, 7, 2]);
    assert.deepEqual([m.fontBoundingBoxAscent, m.fontBoundingBoxDescent, m.emHeightAscent, m.emHeightDescent], [9, 3, 9, 3]);
    assert.deepEqual([m.alphabeticBaseline, m.hangingBaseline, m.ideographicBaseline], [0, 7.2, -3]);
    ctx.textAlign = 'center'; ctx.textBaseline = 'middle';
    m = ctx.measureText('Hi');
    assert.deepEqual([m.actualBoundingBoxLeft, m.actualBoundingBoxRight], [19, 19]);
    assert.deepEqual([m.fontBoundingBoxAscent, m.fontBoundingBoxDescent, m.alphabeticBaseline], [6, 6, -3]);
    ctx.textAlign = 'end'; ctx.direction = 'rtl';
    m = ctx.measureText('Hi');
    assert.deepEqual([m.actualBoundingBoxLeft, m.actualBoundingBoxRight], [-1, 39], 'end in right-to-left is the left edge');
  });
});

test('native asks for a repaint after a font loads: paint runs and its drawing is sent even if unchanged', async () => {
  const { canvasRepaint } = await import('../src/runtime/canvas.js');
  reset();
  let paints = 0;
  const view = () => h('page', {}, h('canvas', { 'aria-label': 'Font', 'data-testid': 'font', paint: ctx => { paints++; ctx.fillText('A', 0, 10); } }));
  const nodes = render(view);
  dispatch(byId(nodes, 'font').props.onLayout, layout(10, 10));
  takeCanvas();
  canvasRepaint(null);
  assert.equal(paints, 2);
  assert.equal(takeCanvas().length, 1);
  canvasRepaint([999]);
  assert.equal(paints, 2, 'only the canvases named');
});

test('a shadow reaches the stream with the draw it applies to; its blur and offsets ignore what they do not take', () => {
  const { ops, styles } = record(ctx => {
    assert.equal(ctx.shadowColor, 'rgba(0, 0, 0, 0)');
    ctx.shadowColor = '#ff000080';
    ctx.shadowBlur = 4; ctx.shadowBlur = -1; ctx.shadowBlur = NaN;
    ctx.shadowOffsetX = 2; ctx.shadowOffsetY = 3; ctx.shadowOffsetX = Infinity;
    assert.deepEqual([ctx.shadowColor, ctx.shadowBlur, ctx.shadowOffsetX, ctx.shadowOffsetY], ['rgba(255, 0, 0, 0.5)', 4, 2, 3]);
    ctx.fillRect(0, 0, 4, 4);
    ctx.fillRect(4, 0, 4, 4);
    ctx.shadowColor = 'accent';
    ctx.strokeRect(0, 0, 4, 4);
  });
  assert.deepEqual(styles, ['accent']);
  assert.deepEqual(ops, [
    OP.SHADOW_RGBA, 0xff000080, OP.SHADOW, 4, 2, 3, OP.FILL_RECT, 0, 0, 4, 4, OP.FILL_RECT, 4, 0, 4, 4,
    OP.SHADOW_STYLE, 0, OP.STROKE_RECT, 0, 0, 4, 4,
  ]);
  record(ctx => {
    const gradient = ctx.createLinearGradient(0, 0, 1, 0);
    ctx.shadowColor = gradient;
    assert.equal(ctx.shadowColor, 'rgba(0, 0, 0, 0)', 'a shadow takes a color only');
  });
});

test('filter takes blur, opacity and drop-shadow, reads back as set, and ignores the rest, said once', t => {
  const native = heard(t);
  reset();
  const { ops } = record(ctx => {
    assert.equal(ctx.filter, 'none');
    ctx.filter = 'blur(2px) drop-shadow(1px 2px 4px #00ff00) opacity(50%)';
    assert.equal(ctx.filter, 'blur(2px) drop-shadow(1px 2px 4px #00ff00) opacity(50%)');
    for (const bad of ['grayscale(1)', 'blur(-1px)', 'blur(1em)', 'blur(2px', 'grayscale(1)', 'drop-shadow(2px red 2px)']) ctx.filter = bad;
    assert.equal(ctx.filter, 'blur(2px) drop-shadow(1px 2px 4px #00ff00) opacity(50%)', 'an ignored value keeps the previous one');
    ctx.fillRect(0, 0, 1, 1);
    ctx.filter = 'blur(0.5in) drop-shadow(0 0)';
    ctx.fillRect(0, 0, 1, 1);
    ctx.filter = 'none';
    ctx.fillRect(0, 0, 1, 1);
  });
  assert.deepEqual(ops, [
    OP.FILTER, 3, 0, 2, 2, 1, 2, 4, 1, 0x00ff00ff, 1, 0.5, OP.FILL_RECT, 0, 0, 1, 1,
    OP.FILTER, 2, 0, 48, 2, 0, 0, 0, 0, 0, OP.FILL_RECT, 0, 0, 1, 1,
    OP.FILTER, 0, OP.FILL_RECT, 0, 0, 1, 1,
  ]);
  assert.equal(native.failures.length, 5, 'once per distinct value');
  assert.match(native.failures[0], /filter = "grayscale\(1\)" was ignored \(valid CSS, not supported\)/);
  assert.match(native.failures[1], /filter = "blur\(-1px\)" was ignored \(invalid\)/);
  assert.match(native.failures[2], /filter = "blur\(1em\)" was ignored \(valid CSS, not supported\)/);
  assert.match(native.failures[3], /filter = "blur\(2px" was ignored \(invalid\)/);
  assert.match(native.failures[4], /drop-shadow\(2px red 2px\)" was ignored \(invalid\)/, 'the color splits the lengths');
});

test('a filter function ends at its closing parenthesis, and drop-shadow takes its color first or last', () => {
  const { ops } = record(ctx => {
    ctx.filter = 'blur(2px)opacity(.5)';
    assert.equal(ctx.filter, 'blur(2px)opacity(.5)');
    ctx.fillRect(0, 0, 1, 1);
    ctx.filter = 'drop-shadow(#00ff00 1px 2px)';
    ctx.fillRect(0, 0, 1, 1);
  });
  assert.deepEqual(ops, [
    OP.FILTER, 2, 0, 2, 1, 0.5, OP.FILL_RECT, 0, 0, 1, 1,
    OP.FILTER, 1, 2, 1, 2, 0, 1, 0x00ff00ff, OP.FILL_RECT, 0, 0, 1, 1,
  ]);
});

// Fake natives: each hold is a token; released tokens are listed.
function holding(t) {
  const holds = [], released = [];
  globalThis.__lingxiaBitmapHold = (id, pinned) => { holds.push([id, pinned]); return holds.length; };
  globalThis.__lingxiaBitmapHoldAgain = token => { holds.push([`again ${token}`, false]); return holds.length; };
  globalThis.__lingxiaBitmapRelease = token => released.push(token);
  t.after(() => { delete globalThis.__lingxiaBitmapHold; delete globalThis.__lingxiaBitmapHoldAgain; delete globalThis.__lingxiaBitmapRelease; });
  return { holds, released };
}

test('a bitmap draws by a hold taken at the call, once a stream; a recording that never crosses releases it', t => {
  const { holds, released } = holding(t);
  const a = wrapBitmap(7, 4, 2), b = wrapBitmap(8, 4, 2);
  const drawing = record(ctx => {
    ctx.drawImage(a, 1, 2);
    ctx.drawImage(b, 0, 0, 8, 4);
    ctx.drawImage(a, 3, 4);
    ctx.drawImage(b, NaN, 0);
  });
  assert.deepEqual(holds, [[7, false], [8, false]], 'one hold a bitmap a stream, none for a call that draws nothing');
  assert.deepEqual([...drawing.held], [1, 2]);
  assert.deepEqual([...drawing.ops], [OP.DRAW_BITMAP, 0, 0, 1, 2, OP.DRAW_BITMAP, 1, 1, 0, 0, 8, 4, OP.DRAW_BITMAP, 0, 0, 3, 4]);
  a.close();
  assert.throws(() => record(ctx => ctx.drawImage(a, 0, 0)), { name: 'InvalidStateError' });
  assert.throws(() => record(ctx => ctx.drawImage({}, NaN, 0)), TypeError);
  assert.deepEqual(released, []);
  assert.throws(() => record(ctx => { ctx.drawImage(b, 0, 0); throw Error('boom'); }), /boom/);
  assert.deepEqual(released, [3], 'a recording that threw releases what it held');
});

test('a bitmap pattern is held pinned at createPattern and every stream that fills with it takes its own hold from it', t => {
  const { holds, released } = holding(t);
  const b = wrapBitmap(8, 4, 2);
  let tiles;
  const first = record(ctx => { tiles = ctx.createPattern(b, 'repeat'); ctx.fillStyle = tiles; ctx.fillRect(0, 0, 1, 1); });
  const second = record(ctx => { ctx.fillStyle = tiles; ctx.fillRect(0, 0, 1, 1); });
  assert.deepEqual(holds, [[8, true], ['again 1', false], ['again 1', false]]);
  for (const [drawing, own] of [[first, 2], [second, 3]]) {
    assert.deepEqual([...drawing.ops.slice(0, 9)], [OP.BITMAP_PATTERN, 0, 0, 1, 0, 0, 1, 0, 0]);
    assert.deepEqual([...drawing.held], [own], 'the pattern may be collected before the host reads the stream');
    assert.deepEqual(drawing.owned, [own]);
  }
  assert.throws(() => record(ctx => ctx.createPattern(b, 'diagonal')), { name: 'SyntaxError' });
  assert.deepEqual(released, [4], 'a pattern refused releases its hold');
});

test('a drawing superseded while it waits releases its holds; the one taken carries them to native', t => {
  const { released } = holding(t);
  reset();
  let pad;
  const nodes = render(() => { pad = useCanvas(); return h('page', {}, h('canvas', { ref: pad, 'aria-label': 'Live', 'data-testid': 'live' })); });
  dispatch(byId(nodes, 'live').props.onLayout, layout(30, 10));
  takeCanvas();
  const bitmap = wrapBitmap(9, 2, 2);
  pad.draw(ctx => ctx.drawImage(bitmap, 0, 0));
  pad.draw(ctx => ctx.drawImage(bitmap, 1, 0));
  assert.deepEqual(released, [1]);
  const [entry] = takeCanvas();
  assert.deepEqual([...entry[6]], [2]);
  discard();
});

test('createPattern names its image once, goes ahead of the fill that uses it, and again once transformed', () => {
  const { ops, texts } = record(ctx => {
    const tiles = ctx.createPattern('public/tile.png', 'repeat-x');
    ctx.fillStyle = tiles;
    assert.equal(ctx.fillStyle, tiles);
    ctx.fillRect(0, 0, 8, 8);
    ctx.fillRect(8, 0, 8, 8);
    tiles.setTransform({ e: 2, f: 3 });
    ctx.strokeStyle = tiles;
    ctx.strokeRect(0, 0, 8, 8);
    assert.throws(() => ctx.createPattern('public/tile.png', 'repeat-z'), { name: 'SyntaxError' });
    assert.throws(() => ctx.createPattern({}, 'repeat'), TypeError);
    assert.equal(ctx.createPattern('public/a.png', null) !== null, true, 'a source string makes a pattern at once');
  });
  assert.deepEqual(texts, ['public/tile.png']);
  assert.deepEqual(ops, [
    OP.PATTERN, 0, 1, 1, 0, 0, 1, 0, 0, OP.FILL_PATTERN, 0, OP.FILL_RECT, 0, 0, 8, 8, OP.FILL_RECT, 8, 0, 8, 8,
    OP.PATTERN, 0, 1, 1, 0, 0, 1, 2, 3, OP.STROKE_PATTERN, 1, OP.STROKE_RECT, 0, 0, 8, 8,
  ]);
});

test('ImageData is the standard object, and putImageData sends the dirty rectangle of its pixels where they land', () => {
  const image = new ImageData(3, 2);
  assert.deepEqual([image.width, image.height, image.data.length, image.colorSpace], [3, 2, 24, 'srgb']);
  assert.ok(Object.isFrozen(image));
  for (let i = 0; i < 6; i++) image.data.set([i, 0, 0, 255], i * 4);
  assert.equal(new ImageData(new Uint8ClampedArray(16), 2).height, 2);
  assert.throws(() => new ImageData(new Uint8ClampedArray(12), 2), { name: 'IndexSizeError' });
  assert.throws(() => new ImageData(0, 2), { name: 'IndexSizeError' });
  // Past the pixel budget, as past memory: a RangeError, not a refused drawing.
  assert.throws(() => new ImageData(4096, 4097), { name: 'RangeError', message: /holds at most/ });
  assert.throws(() => record(ctx => ctx.createImageData(4096, 4097)), { name: 'RangeError' });
  const drawing = record(ctx => {
    const blank = ctx.createImageData(image);
    assert.deepEqual([blank.width, blank.height, blank.data.every(v => v === 0)], [3, 2, true]);
    ctx.translate(50, 50);
    ctx.putImageData(image, 10.7, 20);
    // Dirty rectangle (1, 1, -5, 4): normalized to (-4, 1, 5, 4), then cropped to column 0 of row 1.
    ctx.putImageData(image, 0, 0, 1, 1, -5, 4);
    ctx.putImageData(image, 0, 0, 5, 5, 1, 1);
    assert.throws(() => ctx.putImageData({}, 0, 0), TypeError);
  });
  assert.deepEqual(drawing.ops, [OP.TRANSFORM, 1, 0, 0, 1, 50, 50, OP.PUT_IMAGE, 0, 10, 20, 3, 2, OP.PUT_IMAGE, 1, 0, 1, 1, 1]);
  assert.deepEqual([...drawing.pixels[1]], [3, 0, 0, 255]);
  assert.equal(drawing.pixels[0].length, 24);
});

test('toImage asks native for the picture and settles by its answer; options are checked first', async t => {
  reset();
  const asked = [];
  globalThis.__lingxiaCanvasToImage = (...args) => asked.push(args);
  t.after(() => { delete globalThis.__lingxiaCanvasToImage; });
  let pad;
  const nodes = render(() => { pad = useCanvas(); return h('page', {}, h('canvas', { ref: pad, 'aria-label': 'Shot', 'data-testid': 'shot' })); });
  dispatch(byId(nodes, 'shot').props.onLayout, layout(10, 10));
  const id = byId(nodes, 'shot').props.canvasDrawing;
  const png = pad.toImage();
  const jpeg = pad.toImage({ type: 'jpeg', scale: 2, quality: 0.5 });
  assert.deepEqual(asked.map(([, ...rest]) => rest), [[id, 0, 0, 0.92], [id, 2, 1, 0.5]]);
  canvasPicture(asked[0][0], 'lx://temp/canvas/a.png', null);
  canvasPicture(asked[1][0], null, 'VIEW_CANVAS: toImage: the image "x.png" failed to load');
  assert.equal(await png, 'lx://temp/canvas/a.png');
  await assert.rejects(jpeg, { code: 'VIEW_CANVAS', message: /failed to load/ });
  assert.throws(() => pad.toImage({ type: 'webp' }), TypeError);
  assert.throws(() => pad.toImage({ scale: 5 }), RangeError);
  assert.throws(() => pad.toImage({ scale: 0 }), RangeError);
  assert.throws(() => pad.toImage({ quality: 2 }), RangeError);
  assert.throws(() => render(() => { useCanvas().toImage(); return h('page', {}); }), /VIEW_CANVAS: toImage runs in a handler/);
  discard();
  const pending = pad.toImage();
  reset();
  await assert.rejects(pending, /reset before the picture was ready/);
});

test('toImage waits for its canvas\'s queued drawings, and a hidden page refuses it', async t => {
  reset();
  const asked = [];
  let hidden = false;
  globalThis.__lingxiaCanvasToImage = (...args) => (hidden ? false : (asked.push(args), true));
  t.after(() => { delete globalThis.__lingxiaCanvasToImage; });
  let pad, other;
  const nodes = render(() => {
    pad = useCanvas(); other = useCanvas();
    return h('page', {}, h('canvas', { ref: pad, 'aria-label': 'Pad', 'data-testid': 'pad' }), h('canvas', { ref: other, 'aria-label': 'Other', 'data-testid': 'other' }));
  });
  dispatch(byId(nodes, 'pad').props.onLayout, layout(10, 10));
  dispatch(byId(nodes, 'other').props.onLayout, layout(10, 10));
  takeCanvas();
  pad.draw(ctx => ctx.fillRect(0, 0, 4, 4));
  const shot = pad.toImage();
  other.toImage();
  assert.equal(asked.length, 1, 'only the canvas with nothing queued is asked at once');
  takeCanvas();
  assert.equal(asked.length, 2, 'asked once its drawing is taken');
  canvasPicture(asked[1][0], 'lx://temp/a', null);
  assert.equal(await shot, 'lx://temp/a');
  hidden = true;
  await assert.rejects(pad.toImage(), { code: 'VIEW_CANVAS', message: /page is hidden/ });
});
