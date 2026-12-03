import { test } from 'node:test';
import assert from 'node:assert/strict';
import { h, prepare, commit, discard, dispatch, useCanvas, useLocal, reset, takeCanvas } from '../src/internal.js';
import { hasLocalUpdates } from '../src/runtime/hooks.js';
import { record as recordStream, OP } from '../src/runtime/canvas.js';
import { limits } from '../src/generated/contract.js';
import { decode } from './support/wire.mjs';

const render = view => { const out = decode(prepare(view, { env: {} })); commit(); return out; };
const byId = (nodes, id) => nodes.find(node => node.testId === id);
// The stream crosses as a Float64Array; plain arrays compare more readably.
const record = (...args) => { const drawing = recordStream(...args); assert.ok(drawing.ops instanceof Float64Array); return { ...drawing, ops: [...drawing.ops] }; };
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

test('a render-time drawing fits the laid-out size and goes beside the frame; the element names only its canvas', () => {
  reset();
  const view = () => {
    const canvas = useCanvas('pad');
    canvas.draw(ctx => ctx.fillRect(0, 0, ctx.width, ctx.height));
    return h('page', {}, h('canvas', { canvas, 'aria-label': 'Pad', 'data-testid': 'pad' }));
  };
  let nodes = render(view);
  const id = byId(nodes, 'pad').props.canvasDrawing;
  assert.ok(Number.isInteger(id) && id > 0, 'the wire carries the canvas id');
  let taken = takeCanvas();
  assert.deepEqual(taken.map(([at, append, ops]) => [at, append, [...ops]]), [[id, 0, [OP.FILL_RECT, 0, 0, 0, 0]]], 'no size before the first layout');
  dispatch(byId(nodes, 'pad').props.onLayout, layout(320, 200));
  assert.equal(hasLocalUpdates(), true, 'a new size re-runs the drawing');
  nodes = render(view);
  assert.equal(byId(nodes, 'pad').props.canvasDrawing, id);
  taken = takeCanvas();
  assert.deepEqual([...taken[0][2]], [OP.FILL_RECT, 0, 0, 320, 200]);
  dispatch(byId(nodes, 'pad').props.onLayout, layout(320, 200));
  assert.equal(hasLocalUpdates(), false, 'the same size draws nothing again');
});

test('a drawing outside render queues for native and renders nothing', () => {
  reset();
  let canvasRef, renders = 0;
  const view = () => {
    renders++;
    const canvas = canvasRef = useCanvas('live');
    return h('page', {}, h('canvas', { canvas, 'aria-label': 'Live' }));
  };
  render(view); takeCanvas();
  canvasRef.draw(ctx => ctx.points([1, 1], 2));
  assert.equal(hasLocalUpdates(), false, 'no render follows a drawing');
  canvasRef.draw(ctx => ctx.points([2, 2], 2));
  const taken = takeCanvas();
  assert.equal(taken.length, 1, 'a replacement supersedes the drawing still waiting');
  assert.deepEqual([...taken[0][2]], [OP.POINTS, 2, 1, 2, 2]);
  assert.equal(renders, 1);
  assert.deepEqual(takeCanvas(), []);
});

test('drawing the same picture again sends nothing', () => {
  reset();
  let canvasRef;
  const view = () => {
    const canvas = canvasRef = useCanvas('same');
    return h('page', {}, h('canvas', { canvas, 'aria-label': 'Same' }));
  };
  render(view);
  canvasRef.draw(ctx => ctx.fillRect(0, 0, 1, 1));
  assert.equal(takeCanvas().length, 1);
  canvasRef.draw(ctx => ctx.fillRect(0, 0, 1, 1));
  assert.deepEqual(takeCanvas(), []);
});

test('a canvas that is no longer mounted refuses a drawing, and its id is never reused', () => {
  reset();
  let canvasRef, shown = true;
  const Pad = () => { canvasRef = useCanvas('gone'); return h('canvas', { canvas: canvasRef, 'aria-label': 'Gone', 'data-testid': 'gone' }); };
  const view = () => h('page', {}, shown ? h(Pad, {}) : null);
  const first = byId(render(view), 'gone').props.canvasDrawing;
  const stale = canvasRef;
  shown = false; render(view);
  assert.throws(() => stale.draw(ctx => ctx.fillRect(0, 0, 1, 1)), /UI_CANVAS: canvas "gone" is no longer mounted; draw reaches only a shown canvas/);
  shown = true;
  assert.ok(byId(render(view), 'gone').props.canvasDrawing > first);
  takeCanvas();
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
    /UI_CANVAS: the canvases of one frame send at most/);
  discard();
  takeCanvas();
});

test('append sends only its own calls, from the default state, and a draw replaces everything appended', () => {
  reset();
  let pad;
  const view = () => { pad = useCanvas('ink'); return h('page', {}, h('canvas', { canvas: pad, 'aria-label': 'Ink' })); };
  render(view); takeCanvas();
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

test('append runs outside render, and the limits bound everything appended since the last draw', () => {
  reset();
  let pad;
  const view = () => { pad = useCanvas('full'); return h('page', {}, h('canvas', { canvas: pad, 'aria-label': 'Full' })); };
  render(view); takeCanvas();
  assert.throws(() => render(() => { const c = useCanvas('x'); c.append(ctx => ctx.fillRect(0, 0, 1, 1)); return h('page', {}, h('canvas', { canvas: c, 'aria-label': 'X' })); }),
    /UI_CANVAS: append runs in a handler/);
  discard();
  render(view);
  const every = new Array(limits.canvasMarks * 2).fill(1);
  pad.append(ctx => ctx.points(every, 1));
  takeCanvas();
  assert.throws(() => pad.append(ctx => ctx.points([1, 1], 1)), /UI_CANVAS: canvas "full" holds at most 65536 marks across its appends; redraw it with draw/);
  pad.draw(ctx => ctx.points([1, 1], 1));
  pad.append(ctx => ctx.points([2, 2], 1));
  assert.equal(takeCanvas().length, 2, 'a draw starts the count over');
});

test('ellipse and arcTo record as the context takes them, and negative radii throw', () => {
  const { ops } = record(100, 100, ctx => {
    ctx.beginPath();
    ctx.ellipse(50, 50, 20, 10, Math.PI / 4, 0, Math.PI, true);
    ctx.arcTo(0, 0, 10, 0, 5);
    ctx.ellipse(1, 1, NaN, 1, 0, 0, 1);
    ctx.arcTo(0, 0, 1, Infinity, 1);
  });
  assert.deepEqual(ops, [OP.BEGIN_PATH, OP.ELLIPSE, 50, 50, 20, 10, Math.PI / 4, 0, Math.PI, 1, OP.ARC_TO, 0, 0, 10, 0, 5], 'a non-finite argument drops the call');
  assert.throws(() => record(1, 1, ctx => ctx.ellipse(0, 0, -1, 1, 0, 0, 1)), /UI_CANVAS: ellipse takes radii of 0 or more/);
  assert.throws(() => record(1, 1, ctx => ctx.arcTo(0, 0, 1, 1, -1)), /UI_CANVAS: arcTo takes a radius of 0 or more/);
});

test('transform multiplies, resetTransform and setTransform replace, and save keeps the matrix', () => {
  const { ops } = record(100, 100, ctx => {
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
  assert.throws(() => record(1, 1, ctx => { ctx.scale(100, 100); ctx.scale(1000, 1); }), /UI_CANVAS: a transform scales past 10000/);
});

test('miterLimit starts at 10, ignores a value that is not above 0, and reaches the stream with a stroke', () => {
  const { ops } = record(10, 10, ctx => {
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
  const { ops, styles } = record(10, 10, ctx => {
    ctx.fillStyle = 'accent'; ctx.globalAlpha = 0.5;
    ctx.clearRect(1, 1, 2, 2);
    ctx.clearRect(NaN, 0, 1, 1);
  });
  assert.deepEqual(ops, [OP.CLEAR_RECT, 1, 1, 2, 2]);
  assert.deepEqual(styles, []);
});

test('a gradient goes ahead of the fill that uses it, its stops sorted, and again once a stop is added', () => {
  let shown;
  const { ops, styles } = record(100, 100, ctx => {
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
  assert.deepEqual(styles, ['#ff0000', '#00ff00', 'accent']);
  assert.deepEqual(ops, [
    OP.GRADIENT, 0, 0, 0, 100, 0, 3, 0, 0, 0, 1, 1, 2, OP.FILL_GRADIENT, 0, OP.FILL_RECT, 0, 0, 1, 1,
    OP.FILL_RECT, 1, 1, 1, 1,
    OP.GRADIENT, 0, 0, 0, 100, 0, 4, 0, 0, 0, 1, 0.5, 2, 1, 2, OP.FILL_GRADIENT, 1, OP.FILL_RECT, 2, 2, 1, 1,
    OP.GRADIENT, 2, 1, 50, 50, 0, OP.STROKE_GRADIENT, 2, OP.STROKE_RECT, 0, 0, 1, 1,
  ]);
});

test('gradients refuse what the standard refuses', () => {
  record(10, 10, ctx => {
    assert.throws(() => ctx.createLinearGradient(0, 0, NaN, 0), TypeError);
    assert.throws(() => ctx.createRadialGradient(0, 0, -1, 0, 0, 1), RangeError);
    const g = ctx.createRadialGradient(0, 0, 0, 0, 0, 5);
    assert.throws(() => g.addColorStop(1.5, 'accent'), RangeError);
    assert.throws(() => g.addColorStop(Infinity, 'accent'), TypeError);
    assert.throws(() => g.addColorStop(0, 'not a colour'), SyntaxError);
    for (let i = 0; i < 64; i++) g.addColorStop(i / 64, 'accent');
    assert.throws(() => g.addColorStop(1, 'accent'), /UI_CANVAS: a gradient takes at most 64 colour stops/);
  });
});

test('text sends its font, alignment and baseline once, its strings through one table', () => {
  const { ops, texts } = record(100, 100, ctx => {
    assert.equal(ctx.font, '10px sans-serif');
    ctx.font = 'italic bold 16px/2 "Inter", sans-serif';
    assert.equal(ctx.font, 'italic bold 16px Inter, sans-serif');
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
  assert.deepEqual(texts, ['Inter,sans', 'Hi there', '42']);
  assert.deepEqual(ops, [
    OP.FONT, 16, 700, 1, 0, OP.TEXT_ALIGN, 4, OP.TEXT_BASELINE, 0, OP.FILL_TEXT, 1, 10, 20, 0,
    OP.FILL_TEXT, 1, 10, 40, 1, 50,
    OP.DIRECTION, 1, OP.STROKE_TEXT, 2, 0, 0, 0,
  ]);
});

test('a font outside the supported shorthand throws and keeps the font', () => {
  record(10, 10, ctx => {
    for (const bad of ['16pt serif', 'small-caps 12px serif', '12px', 'bold serif', 20000 + 'px serif'])
      assert.throws(() => { ctx.font = bad; }, /UI_CANVAS: font takes/, bad);
    assert.equal(ctx.font, '10px sans-serif');
    ctx.font = '300 12px monospace';
    assert.equal(ctx.font, '300 12px monospace');
  });
});

test('drawImage takes its three forms, a source string, and sends smoothing and alpha with it', () => {
  const { ops, texts } = record(100, 100, ctx => {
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
  record(1, 1, ctx => {
    assert.throws(() => ctx.drawImage('a.png', 1, 2, 3), TypeError);
    assert.throws(() => ctx.drawImage({}, 1, 2), TypeError);
    assert.throws(() => ctx.drawImage('', 1, 2), /UI_CANVAS: drawImage takes a source/);
  });
});

test('getTransform and getLineDash read back what was set, and setTransform takes a matrix too', () => {
  const { ops } = record(10, 10, ctx => {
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
  record(10, 10, ctx => {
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
