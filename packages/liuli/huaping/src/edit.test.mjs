import { describe, it } from 'node:test';
import assert from 'node:assert/strict';
import { clipOf, clipText, parseClip, pasteOps } from './edit/clipboard.ts';
import { addOps, alignOps, copied, deleteOps, distributeOps, flipOps, frameAround, groupOps, lockOps, moveOps, orderOps, pickedWith, pointsMoved, replaceOps, resizeOps, shapesAroundOps, styleOps, textOps, turnOps, ungroupOps, wordsAndShape, wordsInOps, wordsOutOps } from './edit/edit.ts';
import { DEFAULT_STYLE, newImage, newLinear, newStroke, newText } from './edit/create.ts';
import { bindTarget, bindTo } from './geometry/binding.ts';
import { boundsOf, boxOf, contains, grown, overlaps, union } from './geometry/box.ts';
import { isHit } from './geometry/outline.ts';
import { elbowRoute } from './geometry/route.ts';
import { roughMeter as meter, wrapText } from './geometry/text.ts';
import * as schema from './schema/index.ts';
import { applyOps, emptyDrawing, sketch } from './schema/index.ts';
import { applyPersons } from './source/late.ts';
import { LIMITS, overLimit } from './source/limits.ts';
import { arrowBetween, byId, flow, labeled, run, shape } from './testing/make.mjs';

const withShapes = (...shapes) => run(emptyDrawing(), addOps(emptyDrawing(), shapes, meter));
const ends = arrow => [arrow.points[0], arrow.points.at(-1)].map(([x, y]) => [x + arrow.x, y + arrow.y]);
const near = (a, b, by = 0.5) => assert.ok(Math.abs(a - b) <= by, `${a} is not ${b}`);

describe('moving', () => {
  it('takes the label along and pulls attached arrows, which stop short of the shape', () => {
    const before = flow();
    const [[x1, y1], [x2]] = ends(byId(before, 'arrow'));
    near(x1, 186); near(y1, 40); near(x2, 394);
    const after = run(before, moveOps(before, ['session'], 0, 300));
    near(byId(after, 'session-text').y, byId(before, 'session-text').y + 300);
    const [, tip] = ends(byId(after, 'arrow'));
    assert.ok(!contains(boundsOf(byId(after, 'session')), { x: tip[0], y: tip[1], width: 0, height: 0 }));
    assert.ok(contains(grown(boundsOf(byId(after, 'session')), 12), { x: tip[0], y: tip[1], width: 0, height: 0 }));
  });

  it('carries an arrow whole with both its shapes, and lets go of a shape left behind', () => {
    const drawing = flow();
    const both = run(drawing, moveOps(drawing, ['login', 'session', 'arrow'], 50, 20));
    assert.deepEqual(byId(both, 'arrow').points, byId(drawing, 'arrow').points);
    assert.ok(byId(both, 'arrow').startBinding && byId(both, 'arrow').endBinding);
    const alone = run(drawing, moveOps(drawing, ['arrow'], 0, 200));
    assert.equal(byId(alone, 'arrow').startBinding, null);
    assert.deepEqual(byId(alone, 'login').boundElements, [{ id: 'login-text', type: 'text' }]);
  });

  it('puts an element in the frame it lands in, and a moved frame takes what is in it', () => {
    let drawing = withShapes(shape('box', 'rectangle', 0, 0, 50, 50), shape('frame', 'frame', 200, 0, 300, 300));
    drawing = run(drawing, moveOps(drawing, ['box'], 300, 100));
    assert.equal(byId(drawing, 'box').frameId, 'frame');
    drawing = run(drawing, moveOps(drawing, ['frame'], 10, 10));
    assert.equal(byId(drawing, 'box').x, 310);
    drawing = run(drawing, moveOps(drawing, ['box'], -300, 0));
    assert.equal(byId(drawing, 'box').frameId, null);
  });

  it('a new frame takes in what stands in it', () => {
    let drawing = withShapes(shape('in', 'rectangle', 20, 20, 50, 50), shape('out', 'rectangle', 280, 20, 50, 50));
    drawing = run(drawing, addOps(drawing, [shape('frame', 'frame', 0, 0, 300, 300)], meter));
    assert.deepEqual(['in', 'out'].map(id => byId(drawing, id).frameId), ['frame', null]);
  });
});

describe('labels', () => {
  it('wrap in the shape, and make it taller when they must', () => {
    let drawing = labeled(withShapes(shape('box', 'rectangle', 0, 0, 120, 40)), 'box', 'a label that needs several lines', 'text');
    const [box, text] = [byId(drawing, 'box'), byId(drawing, 'text')];
    assert.ok(text.text.includes('\n'));
    assert.equal(text.originalText, 'a label that needs several lines');
    assert.ok(box.height > 40);
    assert.ok(contains(boundsOf(box), boundsOf(text)));
    drawing = run(drawing, textOps(drawing, 'box', ' ', meter, () => assert.fail('it has one')));
    assert.equal(byId(drawing, 'text'), undefined);
    assert.deepEqual(byId(drawing, 'box').boundElements, []);
  });

  it('shrink on a note before the note grows', () => {
    const drawing = labeled(withShapes(shape('note', 'stickynote', 0, 0, 180, 180)), 'note', 'words '.repeat(12).trim(), 'text');
    assert.ok(byId(drawing, 'text').fontSize < 20);
    assert.equal(byId(drawing, 'note').height, 180);
    assert.equal(byId(drawing, 'text').baseFontSize, 20);
  });

  it('wrap between words, at wide letters, and inside a word only when it is alone too long', () => {
    const wide = line => line.length;
    assert.equal(wrapText('one two three', 7, wide), 'one two\nthree');
    assert.equal(wrapText('well-known fact', 8, wide), 'well-\nknown\nfact');
    assert.equal(wrapText('画板内容。很好', 5, wide), '画板内容。\n很好');
    assert.equal(wrapText('abcdefgh', 3, wide), 'abc\ndef\ngh');
    assert.equal(wrapText('a\n\nb', 3, wide), 'a\n\nb');
  });
});

describe('changing shape', () => {
  it('resizes from a corner, fonts with it, and keeps line points inside the box', () => {
    const line = { ...shape('pen', 'rectangle', 0, 0, 100, 50), type: 'freedraw', points: [[0, 0], [100, 50], [40, 10]], pressures: [], simulatePressure: true };
    const drawing = withShapes(line, { ...newText('Hi', { x: 0, y: 60 }), id: 'text' });
    const from = { x: 0, y: 0, width: 100, height: 100 };
    const after = run(drawing, resizeOps(drawing, new Set(['pen', 'text']), from, { ...from, width: 200, height: 200 }, meter));
    assert.deepEqual(boxOf(byId(after, 'pen')), { x: 0, y: 0, width: 200, height: 100 });
    assert.equal(byId(after, 'text').fontSize, 40);
  });

  it('several scaled by one factor keep the proportions of a picture, a turned shape and words, and end at the size asked for', () => {
    const drawing = withShapes(
      { ...newImage('file', { x: 0, y: 0, width: 200, height: 100 }), id: 'picture' },
      { ...shape('box', 'rectangle', 300, 0, 100, 80), angle: Math.PI / 4 },
      { ...newText('Heading', { x: 0, y: 200 }), id: 'title' },
    );
    const box = drawing => union(drawing.elements.map(boundsOf));
    const from = box(drawing);
    for (const [name, value] of [['width', 800], ['height', 170]]) {
      const by = value / from[name];
      const after = run(drawing, resizeOps(drawing, ['picture', 'box', 'title'], from, { ...from, width: from.width * by, height: from.height * by }));
      near(box(after)[name], value, 1e-6);
      for (const before of drawing.elements) {
        const next = byId(after, before.id);
        near(next.width, before.width * by, 1e-6);
        near(next.height, before.height * by, 1e-6);
        if (before.type === 'text') near(next.fontSize, before.fontSize * by, 0.05);
      }
    }
  });

  it('turns a group about its middle, a loose arrow in it too', () => {
    const arrow = { ...newLinear('arrow', [[0, 50], [40, 50]]), id: 'arrow' };
    const drawing = withShapes(shape('a', 'rectangle', 0, 0, 100, 100), shape('b', 'rectangle', 100, 0, 100, 100), arrow);
    const after = run(drawing, turnOps(drawing, ['a', 'b', 'arrow'], Math.PI / 2, [100, 50], meter));
    near(byId(after, 'a').x, 50); near(byId(after, 'a').y, -50); near(byId(after, 'b').y, 50);
    near(byId(after, 'a').angle, Math.PI / 2, 1e-9);
    const { x, y, width, height } = boundsOf(byId(after, 'arrow'));
    near(x + width / 2, 100); near(y + height / 2, -30); near(width, 0); near(height, 40);
  });

  it('styles what a style applies to', () => {
    const drawing = flow();
    const after = run(drawing, styleOps(drawing, new Set(['login', 'arrow']), { strokeColor: '#e03131', fontSize: 28, endArrowhead: 'triangle' }, meter));
    assert.deepEqual([byId(after, 'login').strokeColor, byId(after, 'login-text').strokeColor, byId(after, 'login-text').fontSize], ['#e03131', '#e03131', 28]);
    assert.equal(byId(after, 'login').endArrowhead, undefined);
    assert.equal(byId(after, 'arrow').endArrowhead, 'triangle');
    assert.equal(byId(after, 'session').strokeColor, '#1e1e1e');
  });

  it('attaches an arrow end where it is let go, and frees it elsewhere', () => {
    const drawing = flow();
    const free = run(drawing, replaceOps(drawing, pointsMoved(byId(drawing, 'arrow'), [{ index: 1, to: [300, 400], target: null }]), meter));
    assert.equal(byId(free, 'arrow').endBinding, null);
    near(ends(byId(free, 'arrow'))[1][1], 400);
    assert.ok(!byId(free, 'session').boundElements.some(({ id }) => id === 'arrow'));
    const again = run(free, replaceOps(free, pointsMoved(byId(free, 'arrow'), [{ index: 1, to: [480, 45], target: byId(free, 'session') }]), meter));
    near(ends(byId(again, 'arrow'))[1][0], 394);
  });

  it('runs an elbow arrow in right angles, clear of both shapes', () => {
    let drawing = withShapes(shape('a', 'rectangle', 0, 0, 100, 100), shape('b', 'rectangle', 300, 250, 100, 100));
    drawing = arrowBetween(drawing, 'arrow', 'a', 'b', { elbowed: true });
    const { points, x, y } = byId(drawing, 'arrow');
    points.slice(1).forEach(([px, py], i) => assert.ok(Math.abs(px - points[i][0]) < 0.01 || Math.abs(py - points[i][1]) < 0.01));
    for (const [px, py] of points) for (const id of ['a', 'b']) assert.ok(!contains(boundsOf(byId(drawing, id)), { x: px + x, y: py + y, width: 0, height: 0 }));
  });
});

describe('right-angled arrows', () => {
  const isSquare = ({ points }) => points.length > 2 && points.slice(1).every(([x, y], i) => Math.abs(x - points[i][0]) < 0.01 || Math.abs(y - points[i][1]) < 0.01);
  const loose = () => withShapes({ ...newLinear('arrow', [[0, 0], [200, 100]], { ...DEFAULT_STYLE, elbowed: true }), id: 'arrow' });

  it('have corners when attached to nothing, and end where the arrow ended when it was turned', () => {
    assert.ok(isSquare(byId(loose(), 'arrow')));
    let drawing = withShapes({ ...newLinear('arrow', [[0, 0], [200, 0]], DEFAULT_STYLE), id: 'arrow', angle: Math.PI / 4 });
    drawing = run(drawing, styleOps(drawing, new Set(['arrow']), { elbowed: true }, meter));
    const arrow = byId(drawing, 'arrow');
    assert.ok(isSquare(arrow));
    assert.equal(arrow.angle, 0);
    near(ends(arrow)[0][0], 100 - 100 * Math.SQRT1_2);
    near(ends(arrow)[1][1], 100 * Math.SQRT1_2);
  });

  it('keep a stretch put by hand through a change of color, and when a shape moves', () => {
    let drawing = withShapes(shape('a', 'rectangle', 0, 0, 100, 100), shape('b', 'rectangle', 300, 250, 100, 100));
    drawing = arrowBetween(drawing, 'arrow', 'a', 'b', { elbowed: true });
    const [[x1, y1], [x2, y2]] = ends(byId(drawing, 'arrow'));
    const points = [[0, 0], [140, 0], [140, y2 - y1 + 60], [x2 - x1, y2 - y1 + 60], [x2 - x1, y2 - y1]];
    drawing = run(drawing, [{ op: 'update', id: 'arrow', set: { points, fixedSegments: [{ index: 2, start: [140, 0], end: [140, 9] }] } }]);
    const colored = run(drawing, styleOps(drawing, new Set(['arrow', 'a']), { strokeColor: '#e03131' }, meter));
    assert.deepEqual(byId(colored, 'arrow').points, points);
    const moved = byId(run(colored, moveOps(colored, ['b'], 0, 90)), 'arrow');
    assert.ok(isSquare(moved));
    const { x, y } = byId(drawing, 'arrow');
    assert.deepEqual([moved.x, moved.y], [x, y]);
    assert.equal(moved.points[moved.fixedSegments[0].index][0], 140);
    assert.deepEqual(moved.fixedSegments[0].end, moved.points[moved.fixedSegments[0].index]);
    near(ends(moved)[1][1], ends(byId(drawing, 'arrow'))[1][1] + 90);
  });

  it('are held by the spot on the edge where they end', () => {
    let drawing = withShapes(shape('a', 'rectangle', 0, 0, 100, 100), shape('b', 'rectangle', 300, 250, 100, 100));
    drawing = arrowBetween(drawing, 'arrow', 'a', 'b', { elbowed: true });
    const { endBinding, ...arrow } = byId(drawing, 'arrow');
    const b = byId(drawing, 'b');
    near(b.x + b.width * endBinding.fixedPoint[0], ends(arrow)[1][0]);
    near(b.y + b.height * endBinding.fixedPoint[1], ends(arrow)[1][1]);
  });

  it('end level with where they were let go, near the middle in it, and off the corners', () => {
    const b = shape('b', 'rectangle', 300, 0, 100, 200);
    for (const [y, share] of [[60, 0.3], [150, 0.75], [90, 0.5], [4, 0.1], [198, 0.9]]) near(bindTo(b, [260, y], 'orbit', true).fixedPoint[1], share, 0.01);
  });

  it('take the shortest way around their shapes, the same from either end', () => {
    const sides = { left: [0, 40], right: [100, 40], top: [50, 0], bottom: [50, 80] };
    const end = (x, y, side) => ({ at: [x + sides[side][0], y + sides[side][1]], side, box: { x, y, width: 100, height: 80 } });
    const long = points => points.slice(1).reduce((sum, [x, y], i) => sum + Math.abs(x - points[i][0]) + Math.abs(y - points[i][1]), 0);
    // Out of one side, around by the nearer end, and into the other, 24 clear of both.
    const known = [['right', 'left', 300, 200, 400], ['right', 'right', 300, 0, 24 + 64 * 2 + 300 + 24], ['left', 'right', 300, 0, 24 * 4 + 64 * 2 + 400], ['top', 'top', 300, 100, 24 * 2 + 300 + 100]];
    for (const [out, into, x, y, length] of known) assert.equal(long(elbowRoute(end(0, 0, out), end(x, y, into))), length, `${out} to ${into}`);
    for (const out of Object.keys(sides)) for (const into of Object.keys(sides)) for (const [x, y] of [[300, 0], [300, 240], [-260, 170], [20, -300]]) {
      const [there, back] = [elbowRoute(end(0, 0, out), end(x, y, into)), elbowRoute(end(x, y, into), end(0, 0, out))];
      assert.deepEqual([long(there), there.length], [long(back), back.length], `${out} to ${into} at ${x}, ${y}`);
    }
  });
});

describe('a right-angled arrow between shapes nearly level', () => {
  const pair = (dy, style = { elbowed: true }) => arrowBetween(withShapes(shape('a', 'rectangle', 0, 0, 180, 80), shape('b', 'ellipse', 300, dy, 180, 80)), 'go', 'a', 'b', style);

  it('runs straight, and turns where the shapes are further apart', () => {
    for (const dy of [0, 4, 10, -7]) {
      const { points } = byId(pair(dy), 'go');
      assert.equal(points.length, 2, `${dy} apart`);
      near(points[1][1], 0, 0.01);
    }
    assert.equal(byId(pair(14), 'go').points.length, 4);
  });

  it('is held where it ends, so nothing moves it later', () => {
    const drawing = pair(9);
    const go = byId(drawing, 'go');
    for (const [binding, id] of [[go.startBinding, 'a'], [go.endBinding, 'b']]) {
      const { y, height } = byId(drawing, id);
      near(y + height * binding.fixedPoint[1], go.y, 0.1);
    }
    const again = run(drawing, moveOps(drawing, ['a', 'b'], 40, 0));
    near(byId(again, 'go').points[1][0], go.points[1][0], 0.01);
    assert.equal(byId(again, 'go').points[1][1], 0);
  });

  it('leaves an end where the person put it', () => {
    const drawing = pair(6);
    const start = { ...byId(drawing, 'go').startBinding, fixedPoint: [1.0333, 0.2] };
    const moved = run(drawing, addOps(drawing, [{ ...byId(drawing, 'go'), id: 'own', startBinding: start, points: [[0, 0], [108, 0]] }]));
    near(ends(byId(moved, 'own'))[0][1], 16);
  });
});

describe('what an edit leaves alone', () => {
  it('the words standing in a frame that is styled', () => {
    const text = { ...newText('free', { x: 20, y: 20 }, DEFAULT_STYLE), id: 'text' };
    let drawing = withShapes(shape('frame', 'frame', 0, 0, 300, 300), text);
    drawing = run(drawing, [{ op: 'update', id: 'text', set: { frameId: 'frame', locked: true } }]);
    drawing = run(drawing, styleOps(drawing, new Set(['frame']), { opacity: 40, fontSize: 40 }, meter));
    assert.deepEqual([byId(drawing, 'frame').opacity, byId(drawing, 'text').opacity, byId(drawing, 'text').fontSize], [40, 100, byId(run(emptyDrawing(), [{ op: 'add', elements: [text] }]), 'text').fontSize]);
  });

  it('a closed line stays closed, and a flat one level', () => {
    let drawing = withShapes({ ...newLinear('line', [[0, 0], [50, 0], [50, 50], [0, 0]], DEFAULT_STYLE), id: 'loop' }, { ...newLinear('line', [[0, 80], [100, 80]], DEFAULT_STYLE), id: 'flat' });
    const loop = pointsMoved(byId(drawing, 'loop'), [{ index: 0, to: [-10, -10], target: null }]);
    assert.deepEqual(loop.points[0], loop.points.at(-1));
    const ids = new Set(['loop', 'flat']);
    drawing = run(drawing, resizeOps(drawing, ids, { x: 0, y: 0, width: 100, height: 80 }, { x: 0, y: 0, width: 200, height: 160 }, meter));
    assert.equal(byId(drawing, 'flat').y, 160);
  });

  it('shapes that cannot hold words get none', () => {
    const drawing = withShapes({ ...newLinear('line', [[0, 0], [50, 0]], DEFAULT_STYLE), id: 'line' }, shape('frame', 'frame', 100, 0, 300, 300));
    const make = container => newText('', { x: 0, y: 0 }, DEFAULT_STYLE, container);
    assert.deepEqual(textOps(drawing, 'line', 'words', meter, make), []);
    const named = run(drawing, textOps(drawing, 'frame', ' Plan ', meter, make));
    assert.equal(named.elements.length, 2);
    assert.equal(byId(named, 'frame').name, 'Plan');
  });

  it('a stroke made larger does not fill the file with digits', () => {
    const drawing = withShapes({ ...newStroke([[0, 0], [1, 1.5], [7, 3]], [], DEFAULT_STYLE), id: 'pen' });
    const next = run(drawing, resizeOps(drawing, new Set(['pen']), { x: 0, y: 0, width: 7, height: 3 }, { x: 0, y: 0, width: 10, height: 10 }, meter));
    for (const value of byId(next, 'pen').points.flat()) assert.ok(String(value).length <= 5, String(value));
  });
});

describe('two sides of an attachment', () => {
  it('agree after two batches that each attached an arrow, and after one is taken back', () => {
    const start = withShapes(shape('a', 'rectangle', 0, 0, 100, 100), shape('b', 'rectangle', 300, 0, 100, 100), shape('c', 'rectangle', 300, 300, 100, 100));
    const link = (id, to) => {
      const line = { ...newLinear('arrow', [[50, 50], [350, 50]], DEFAULT_STYLE), id, startBinding: bindTo(byId(start, 'a'), [50, 50]), endBinding: bindTo(byId(start, to), [350, 50]) };
      return addOps(start, [line], meter);
    };
    const first = applyOps(start, link('one', 'b'));
    const both = applyOps(first.drawing, link('two', 'c'), { lenient: true });
    assert.deepEqual(byId(both.drawing, 'a').boundElements.map(({ id }) => id).sort(), ['one', 'two']);
    const undone = run(both.drawing, first.inverse, { lenient: true });
    assert.deepEqual(byId(undone, 'a').boundElements, [{ id: 'two', type: 'arrow' }]);
    assert.deepEqual(byId(undone, 'b').boundElements, []);
  });

  it('come back with a shape that was only deleted', () => {
    const start = flow();
    const gone = applyOps(start, [{ op: 'delete', ids: ['session', 'session-text'] }]);
    assert.equal(byId(gone.drawing, 'arrow').endBinding, null);
    const back = run(gone.drawing, gone.inverse, { lenient: true });
    assert.equal(byId(back, 'arrow').endBinding.elementId, 'session');
    assert.deepEqual(byId(back, 'session').boundElements.map(({ id }) => id).sort(), ['arrow', 'session-text']);
  });
});

describe('structure', () => {
  it('groups nest, are picked whole, and come apart one at a time', () => {
    let drawing = withShapes(shape('a', 'rectangle', 0, 0, 10, 10), shape('b', 'rectangle', 20, 0, 10, 10), shape('c', 'rectangle', 40, 0, 10, 10));
    drawing = run(drawing, groupOps(drawing, new Set(['a', 'b']), meter));
    drawing = run(drawing, groupOps(drawing, new Set(['a', 'b', 'c']), meter));
    const outer = byId(drawing, 'c').groupIds[0];
    assert.deepEqual(pickedWith(drawing.elements, 'a'), ['a', 'b', 'c']);
    assert.deepEqual(pickedWith(drawing.elements, 'a', outer), ['a', 'b']);
    drawing = run(drawing, ungroupOps(drawing, new Set(['a', 'b', 'c']), meter));
    assert.deepEqual(pickedWith(drawing.elements, 'a'), ['a', 'b']);
    assert.deepEqual(byId(drawing, 'c').groupIds, []);
  });

  it('deletes a label with its shape and frees arrows and frame members', () => {
    const drawing = flow();
    const after = run(drawing, deleteOps(drawing, ['login']));
    assert.deepEqual(after.elements.map(({ id }) => id).sort(), ['arrow', 'session', 'session-text']);
    assert.equal(byId(after, 'arrow').startBinding, null);
    assert.ok(byId(after, 'arrow').endBinding);
  });

  it('copies keep the bonds among themselves only', () => {
    const drawing = flow();
    const all = copied(drawing.elements, ['login', 'session', 'arrow'], 10, 10);
    assert.equal(all.length, 5);
    const arrow = all.find(({ type }) => type === 'arrow');
    assert.ok(all.some(({ id }) => id === arrow.startBinding.elementId));
    assert.ok(all.every(({ id }) => !byId(drawing, id)));
    const one = copied(drawing.elements, ['arrow'], 0, 0)[0];
    assert.deepEqual([one.startBinding, one.endBinding], [null, null]);
    run(drawing, addOps(drawing, all, meter));
  });

  it('copies are a group of their own where all of it that can be picked is copied, and stay in none where only a part is', () => {
    const inGroups = (id, groupIds, more = {}) => ({ ...shape(id, 'rectangle', 0, 0, 50, 50), groupIds, ...more });
    const drawing = withShapes(inGroups('a', ['in', 'out']), inGroups('b', ['in', 'out']), inGroups('c', ['out']), inGroups('fixed', ['in'], { locked: true }));
    const [a, b] = copied(drawing.elements, ['a', 'b'], 0, 0);
    assert.equal(a.groupIds.length, 1);
    assert.deepEqual(a.groupIds, b.groupIds);
    assert.notEqual(a.groupIds[0], 'in');
    assert.deepEqual(copied(drawing.elements, ['a', 'b', 'c'], 0, 0).map(({ groupIds }) => groupIds.length), [2, 2, 1]);
    assert.deepEqual(copied(drawing.elements, ['a'], 0, 0)[0].groupIds, []);
  });

  it('moves up past the next thing it touches, not one far away', () => {
    const drawing = withShapes(shape('a', 'rectangle', 0, 0, 50, 50), shape('far', 'rectangle', 900, 0, 50, 50), shape('b', 'rectangle', 20, 20, 50, 50), shape('c', 'rectangle', 30, 30, 50, 50));
    const order = move => run(drawing, orderOps(drawing, ['a'], move)).elements.map(({ id }) => id).join(' ');
    assert.equal(order('forward'), 'far b a c');
    assert.equal(order('front'), 'far b c a');
    assert.deepEqual(orderOps(drawing, ['a'], 'back'), []);
    assert.equal(run(drawing, orderOps(drawing, ['c'], 'backward')).elements.map(({ id }) => id).join(' '), 'a far c b');
  });
});

describe('finding', () => {
  it('hits an empty shape on its edge, a filled or labeled one anywhere, and follows its turn', () => {
    const empty = shape('a', 'rectangle', 0, 0, 200, 100);
    assert.equal(isHit(empty, [100, 50], 5), false);
    assert.equal(isHit(empty, [100, 2], 5), true);
    assert.equal(isHit(empty, [100, 50], 5, true), true);
    assert.equal(isHit({ ...empty, backgroundColor: '#ffc9c9' }, [100, 50], 5), true);
    const turned = { ...empty, backgroundColor: '#ffc9c9', angle: Math.PI / 2 };
    assert.equal(isHit(turned, [100, 140], 1), true);
    assert.equal(isHit(turned, [10, 50], 1), false);
    const round = { ...empty, type: 'ellipse', backgroundColor: '#ffc9c9' };
    assert.equal(isHit(round, [4, 4], 1), false);
    const lowerHalf = { ...round, arc: { start: 0, sweep: Math.PI } };
    assert.deepEqual([[165, 85], [35, 85], [100, 20]].map(point => isHit(lowerHalf, point, 1)), [true, true, false]);
  });

  it('offers an arrow the topmost shape, and a frame only by its edge', () => {
    const elements = [shape('frame', 'frame', 0, 0, 500, 500), shape('low', 'rectangle', 100, 100, 200, 200), shape('high', 'ellipse', 150, 150, 100, 100)];
    const at = point => bindTarget(elements, point, 10, () => false)?.id;
    assert.equal(at([200, 200]), 'high');
    assert.equal(at([110, 110]), 'low');
    assert.equal(at([400, 400]), undefined);
    assert.equal(at([3, 400]), 'frame');
  });
});

describe('lining up', () => {
  const three = () => withShapes(shape('a', 'rectangle', 0, 0, 100, 40), shape('b', 'rectangle', 130, 70, 60, 80), shape('c', 'rectangle', 400, 200, 100, 100));
  const boxesOf = (drawing, ...ids) => ids.map(id => { const { x, y } = byId(drawing, id); return [x, y]; });

  it('puts shapes on one edge or one middle', () => {
    const drawing = three();
    const to = place => boxesOf(run(drawing, alignOps(drawing, ['a', 'b', 'c'], place)), 'a', 'b', 'c');
    assert.deepEqual(to('left'), [[0, 0], [0, 70], [0, 200]]);
    assert.deepEqual(to('right'), [[400, 0], [440, 70], [400, 200]]);
    assert.deepEqual(to('middle'), [[0, 130], [130, 110], [400, 100]]);
  });

  it('leaves the same space between, whatever the sizes', () => {
    const drawing = three();
    const [[, a], [b], [c]] = boxesOf(run(drawing, distributeOps(drawing, ['c', 'a', 'b'], 'x')), 'a', 'b', 'c');
    assert.deepEqual([a, b, c], [0, 220, 400]);
    assert.deepEqual(distributeOps(drawing, ['a', 'b'], 'x'), [], 'two have nothing between them');
  });

  it('moves a group as one, and an attached arrow follows its shapes', () => {
    let drawing = three();
    drawing = run(drawing, groupOps(drawing, ['a', 'b']));
    const after = run(drawing, alignOps(drawing, ['a', 'b', 'c'], 'top'));
    assert.deepEqual(boxesOf(after, 'a', 'b', 'c'), [[0, 0], [130, 70], [400, 0]]);
    const joined = flow();
    const low = run(joined, moveOps(joined, ['session'], 0, 200));
    const even = run(low, alignOps(low, ['login', 'arrow', 'session'], 'top'));
    const [[, y1], [, y2]] = ends(byId(even, 'arrow'));
    near(y1, y2);
  });

  it('takes along what is in a frame, the labels, and an arrow that ends on one of them', () => {
    let drawing = withShapes(shape('in', 'rectangle', 20, 340, 80, 40), shape('b', 'rectangle', 500, 0, 100, 60));
    drawing = run(drawing, addOps(drawing, [shape('f', 'frame', 0, 300, 300, 200)]));
    drawing = arrowBetween(labeled(drawing, 'in', 'In', 'in-text'), 'go', 'in', 'b');
    const words = byId(drawing, 'in-text');
    const after = run(drawing, alignOps(drawing, ['f', 'b'], 'top'));
    assert.deepEqual(boxesOf(after, 'f', 'in', 'b'), [[0, 0], [20, 40], [500, 0]]);
    assert.deepEqual(boxesOf(run(drawing, alignOps(drawing, ['f', 'in', 'b'], 'top')), 'f', 'in', 'b'), [[0, 0], [20, 0], [500, 0]], 'one picked along with its frame goes to its own place');
    near(byId(after, 'in-text').y, words.y - 300);
    const [from] = ends(byId(after, 'go'));
    assert.ok(contains(grown(boundsOf(byId(after, 'in')), 12), { x: from[0], y: from[1], width: 0, height: 0 }));
  });

  it('takes no longer than a moment for thousands of shapes', () => {
    const drawing = withShapes(...Array.from({ length: 4000 }, (_, i) => shape(`s${i}`, 'rectangle', (i % 80) * 130, Math.floor(i / 80) * 90, 100, 60)));
    const ids = drawing.elements.map(({ id }) => id);
    for (const work of [() => alignOps(drawing, ids, 'left'), () => distributeOps(drawing, ids, 'x')]) {
      const start = process.cpuUsage();
      assert.ok(work().length);
      // Far over what it takes, and far under what a pass for every shape would.
      assert.ok(process.cpuUsage(start).user < 1_500_000);
    }
  });
});

describe('mirroring', () => {
  const settledIn = drawing => drawing.elements.map(({ id, x, y, width, height, angle, points }) => [id, ...[x, y, width, height, angle].map(value => Math.round(value * 100) / 100 || 0), points?.map(point => point.map(value => Math.round(value * 100) / 100 || 0))]);

  it('trades places, turns what is turned the other way, and is taken back by doing it again', () => {
    const drawing = withShapes({ ...shape('a', 'rectangle', 0, 0, 100, 40), angle: 0.5 }, shape('b', 'rectangle', 200, 60, 60, 80), { ...newLinear('line', [[0, 200], [40, 260], [120, 200]], DEFAULT_STYLE), id: 'l' }, { ...shape('pie', 'ellipse', 300, 0, 80, 80), arc: { start: 0, sweep: 1 } });
    const ids = ['a', 'b', 'l', 'pie'];
    const once = run(drawing, flipOps(drawing, ids, 'x'));
    near(byId(once, 'a').angle, 2 * Math.PI - 0.5);
    assert.ok(byId(once, 'a').x > byId(once, 'b').x && byId(once, 'b').y === 60, 'only left and right trade');
    assert.deepEqual(ends(byId(once, 'l')).map(([, y]) => y), [200, 200]);
    assert.ok(ends(byId(once, 'l'))[0][0] > ends(byId(once, 'l'))[1][0], 'the line runs the other way');
    const { start, sweep } = byId(once, 'pie').arc;
    near(sweep, 1); near(Math.cos(start), Math.cos(Math.PI - 1), 0.001);
    assert.deepEqual(settledIn(run(once, flipOps(once, ids, 'x'))), settledIn(drawing));
  });

  it('mirrors a picture itself, across the axis asked for', () => {
    const drawing = schema.sketch().image('p', { id: 'f', mimeType: 'image/png', dataUrl: 'data:image/png;base64,AA==', width: 10, height: 10 }, [0, 0, 40, 40]).drawing();
    assert.deepEqual(byId(run(drawing, flipOps(drawing, ['p'], 'x')), 'p').scale, [-1, 1]);
    assert.deepEqual(byId(run(drawing, flipOps(drawing, ['p'], 'y')), 'p').scale, [1, -1]);
  });

  it('keeps an arrow on its shapes with its head at the same one, selected or not', () => {
    const drawing = flow();
    for (const ids of [['login', 'session', 'arrow'], ['login', 'session']]) {
      const after = run(drawing, flipOps(drawing, ids, 'x'));
      assert.deepEqual([byId(after, 'login').x, byId(after, 'session').x], [400, 0]);
      const arrow = byId(after, 'arrow');
      assert.deepEqual([arrow.startBinding.elementId, arrow.endBinding.elementId, arrow.endArrowhead], ['login', 'session', 'arrow']);
      const [[x1], [x2]] = ends(arrow);
      near(x1, 394); near(x2, 186);
    }
  });

  it('an arrow that is flipped with one of its shapes keeps its place on the other', () => {
    const made = sketch().shape('far', 'rectangle', [-600, 0, 100, 60]).shape('login', 'rectangle', [0, 0, 100, 60]).shape('session', 'rectangle', [600, 0, 100, 60]).arrow('arrow', 'login', 'session').drawing();
    const drawing = { ...made, elements: made.elements.map(element => (element.type === 'arrow' ? { ...element, startBinding: { ...element.startBinding, fixedPoint: [0.9, 0.4] }, endBinding: { ...element.endBinding, fixedPoint: [0.1, 0.4] } } : element)) };
    const { startBinding, endBinding } = byId(run(drawing, flipOps(drawing, ['far', 'login', 'arrow'], 'x')), 'arrow');
    near(startBinding.fixedPoint[0], 0.1);
    near(endBinding.fixedPoint[0], 0.1);
  });

  it('of an arrow alone, whose shapes hold it, points it the other way', () => {
    const drawing = flow();
    const { startArrowhead, endArrowhead, points } = byId(run(drawing, flipOps(drawing, ['arrow'], 'x')), 'arrow');
    assert.deepEqual([startArrowhead, endArrowhead, points], ['arrow', null, byId(drawing, 'arrow').points]);
  });
});

describe('copy and paste', () => {
  it('takes labels and pictures along, and pastes them as new around a point', () => {
    const files = { pic: { id: 'pic', mimeType: 'image/png', dataURL: 'data:image/png;base64,AA==', created: 1 }, other: { id: 'other', mimeType: 'image/png', dataURL: 'data:image/png;base64,AA==', created: 1 } };
    const image = { ...shape('img', 'rectangle', 0, 200, 40, 40), type: 'image', fileId: 'pic', status: 'saved', scale: [1, 1], crop: null };
    const drawing = run(flow(), [{ op: 'add-files', files }, { op: 'add', elements: [image] }]);
    const clip = parseClip(clipText(clipOf(drawing, ['login', 'arrow', 'session', 'img'])));
    assert.deepEqual(Object.keys(clip.files), ['pic']);
    const { ops, ids } = pasteOps(emptyDrawing(), clip, [1000, 1000]);
    const pasted = run(emptyDrawing(), ops);
    assert.equal(pasted.elements.length, 6);
    assert.equal(ids.length, 4, 'labels go with their shapes');
    assert.ok(pasted.elements.every(({ id }) => !byId(drawing, id)));
    const arrow = pasted.elements.find(({ type }) => type === 'arrow');
    assert.ok(ids.includes(arrow.startBinding.elementId) && ids.includes(arrow.endBinding.elementId));
    const [left, right] = [Math.min(...pasted.elements.map(({ x }) => x)), Math.max(...pasted.elements.map(({ x, width }) => x + width))];
    near((left + right) / 2, 1000);
  });

  it('a picture that has the id of another one here keeps its own bytes', () => {
    const pictured = (id, bytes) => sketch().image(id, { id: 'logo', mimeType: 'image/png', width: 80, height: 60, dataUrl: `data:image/png;base64,${bytes}` }, [0, 0, 80, 60]).drawing();
    const [here, there] = [pictured('a', 'AAAA'), pictured('b', 'BBBB')];
    const shown = (drawing, id) => drawing.files[byId(drawing, id).fileId].dataURL.slice(-4);
    const { ops, ids: [first] } = pasteOps(here, clipOf(there, ['b']), [200, 100]);
    const once = run(here, ops);
    assert.deepEqual([shown(once, 'a'), shown(once, first)], ['AAAA', 'BBBB']);
    const again = pasteOps(once, clipOf(once, [first]), [400, 100]);
    assert.ok(!again.ops.some(({ op }) => op === 'add-files'), 'and is there once');
    assert.equal(shown(run(once, again.ops), again.ids[0]), 'BBBB');
  });

  it('a part of a drawing lets go of what stays behind', () => {
    const { elements } = clipOf(flow(), ['login', 'arrow']);
    const pasted = run(emptyDrawing(), pasteOps(emptyDrawing(), { elements, files: {} }, [0, 0]).ops);
    assert.equal(pasted.elements.find(({ type }) => type === 'arrow').endBinding, null);
  });

  it('reads no drawing into other text', () => {
    for (const text of ['Login', '{', '{"type":"excalidraw/clipboard"}', '{"elements":[]}', '[1]']) assert.equal(parseClip(text), null, text);
  });
});

describe('the helpers an app calls', () => {
  it('write a font by its role, and refuse one that is none', () => {
    const drawing = flow();
    assert.equal(byId(run(drawing, styleOps(drawing, ['login'], { fontFamily: 'code' })), 'login-text').fontFamily, 8);
    for (const fontFamily of ['serif', 5, 'toString']) assert.throws(() => styleOps(drawing, ['login'], { fontFamily }), /"fontFamily" must be one of hand, sans, code/);
  });

  it('take any list of ids, write a label without being told how, and refuse a look that is none', () => {
    let drawing = withShapes(shape('a', 'rectangle', 0, 0, 160, 80));
    drawing = run(drawing, textOps(drawing, 'a', 'Done'));
    assert.equal(drawing.elements.find(({ containerId }) => containerId === 'a').originalText, 'Done');
    drawing = run(drawing, styleOps(drawing, ['a'], { rounded: false, link: 'https://example.com' }));
    assert.deepEqual([byId(drawing, 'a').roundness, byId(drawing, 'a').link], [null, 'https://example.com']);
    assert.throws(() => styleOps(drawing, ['a'], { color: 'red' }), /cannot set "color".*strokeColor/);
  });

  it('sketch() refuses an id used twice', () => {
    const plan = sketch().shape('a', 'rectangle', [0, 0, 10, 10]);
    assert.throws(() => plan.shape('a', 'ellipse', [0, 0, 10, 10]), /"a" is there already/);
  });
});

describe('a frame made another size', () => {
  const framed = () => {
    const drawing = withShapes(shape('in', 'rectangle', 20, 20, 60, 40), shape('edge', 'rectangle', 300, 200, 60, 40), shape('out', 'rectangle', 450, 20, 60, 40));
    return run(drawing, addOps(drawing, [shape('frame', 'frame', 0, 0, 400, 300)], meter));
  };
  const sized = (drawing, width, height) => run(drawing, resizeOps(drawing, ['frame'], { x: 0, y: 0, width: 400, height: 300 }, { x: 0, y: 0, width, height }, meter));
  const held = drawing => ['in', 'edge', 'out'].filter(id => byId(drawing, id).frameId === 'frame');

  it('holds what stands in it now, and moves none of it', () => {
    const drawing = framed();
    assert.deepEqual(held(drawing), ['in', 'edge']);
    const small = sized(drawing, 200, 150);
    assert.deepEqual(held(small), ['in']);
    const large = sized(drawing, 600, 300);
    assert.deepEqual(held(large), ['in', 'edge', 'out']);
    for (const id of ['in', 'edge', 'out']) assert.deepEqual([byId(large, id).x, byId(large, id).width], [byId(drawing, id).x, 60]);
  });
});

describe('deleting', () => {
  it('leaves a locked element of what was picked, and takes the rest', () => {
    let drawing = flow();
    drawing = run(drawing, groupOps(drawing, ['login', 'session'], meter));
    drawing = run(drawing, [{ op: 'update', id: 'session', set: { locked: true } }]);
    const after = run(drawing, deleteOps(drawing, pickedWith(drawing.elements, 'login')));
    assert.deepEqual([byId(after, 'login'), byId(after, 'login-text')], [undefined, undefined]);
    assert.ok(byId(after, 'session') && byId(after, 'session-text'));
    assert.equal(byId(after, 'arrow')?.startBinding ?? null, null);
  });
});

describe('the edits an app calls', () => {
  it('arranges a row and moves a layer to the back in one step', () => {
    const drawing = sketch().shape('a', 'rectangle', [0, 0, 40, 40]).shape('b', 'ellipse', [70, 50, 40, 40]).shape('c', 'diamond', [200, 20, 40, 40]).drawing();
    const ids = new Set(['a', 'b', 'c']);
    const plan = sketch(drawing).align(ids, 'top').distribute(ids, 'x').flip(ids, 'x').order('c', 'back');
    const after = run(drawing, plan.ops());
    assert.deepEqual(after.elements.map(({ id, x, y }) => [id, x, y]), [['c', 0, 0], ['a', 200, 0], ['b', 100, 0]]);
  });

  it('keeps labels with their shapes through grouping, locking, resizing and turning', () => {
    const ids = ['login', 'session'];
    const plan = sketch(flow()).group(ids).lock(ids);
    const at = id => byId(plan.drawing(), id);
    assert.ok(at('login').groupIds.length);
    assert.deepEqual(at('login').groupIds, at('session-text').groupIds);
    assert.equal(at('login-text').locked, true);
    plan.unlock(ids).ungroup(ids).resize('login', { width: 360 });
    assert.deepEqual([at('login-text').locked, at('session').groupIds, at('login').x, at('login').width], [false, [], 0, 360]);
    plan.turn('login', Math.PI, [0, 0]);
    assert.equal(Math.round(at('login').x), -360);
    assert.equal(at('login-text').angle, at('login').angle);
  });
});

it('a frame added together with shapes takes in those that stand wholly inside it', () => {
  const inside = shape('in', 'rectangle', 20, 20, 40, 40);
  const outside = shape('out', 'rectangle', 500, 20, 40, 40);
  const drawing = run(emptyDrawing(), addOps(emptyDrawing(), [inside, outside, shape('frame', 'frame', 0, 0, 200, 200)], meter));
  assert.deepEqual(['in', 'out'].map(id => byId(drawing, id).frameId), ['frame', null]);
});

it('a frame pasted over something holds only what was copied with it', () => {
  const drawing = withShapes(shape('frame', 'frame', 0, 0, 300, 300), shape('in', 'rectangle', 50, 50, 60, 60), shape('there', 'rectangle', 1_050, 1_050, 60, 60));
  const { ops, ids } = pasteOps(drawing, clipOf(drawing, ['frame']), [1_150, 1_150]);
  const next = run(drawing, ops);
  const [frame] = next.elements.filter(({ id, type }) => ids.includes(id) && type === 'frame');
  assert.deepEqual(next.elements.filter(({ frameId }) => frameId === frame.id).map(({ x }) => x), [1_050]);
  assert.equal(byId(next, 'there').frameId, null);
});

it('a frame put around elements holds them and their words', () => {
  const drawing = flow();
  const frame = frameAround(drawing, ['login', 'session'], DEFAULT_STYLE);
  const next = run(drawing, addOps(drawing, [frame], meter));
  const held = next.elements.filter(({ frameId }) => frameId === frame.id).map(({ id }) => id);
  assert.ok(['login', 'session', 'arrow'].every(id => held.includes(id)));
  assert.ok(next.elements.filter(({ containerId }) => containerId === 'login').every(({ frameId }) => frameId === frame.id));
});

it('a bad edit names the call and leaves the drawing alone', () => {
  const plan = sketch(flow());
  for (const [name, args] of [
    ['align', ['middlee']], ['distribute', ['left']], ['flip', ['z']], ['order', ['top']],
    ['resize', [{ width: 0 }]], ['resize', [{ x: NaN }]], ['turn', [Infinity]], ['turn', [1, [0, NaN]]],
  ]) assert.throws(() => plan[name]('login', ...args), error => error instanceof schema.SketchError && error.message.includes(name));
  assert.deepEqual(plan.ops(), []);
});

it('an added element does not take the place of one that has its id', () => {
  const before = withShapes(shape('vault', 'rectangle', 0, 0, 200, 100));
  const { drawing, problems } = applyOps(before, addOps(before, [shape('vault', 'ellipse', 500, 500, 50, 50)], meter));
  assert.equal(drawing, before);
  assert.deepEqual(problems.map(({ code, elementId }) => [code, elementId]), [['BAD_ELEMENT', 'vault']]);
});

it('a frame that is turned with other things stays where it is, with all that is in it', () => {
  const before = sketch(withShapes(shape('in', 'rectangle', 0, 0, 90, 90), shape('out', 'rectangle', 400, 0, 90, 90))).frame('area', 'Area', { around: ['in'] }).drawing();
  const after = run(before, turnOps(before, ['area', 'out'], 1, [200, 0], meter));
  assert.deepEqual(['in', 'area'].map(id => [byId(after, id).x, byId(after, id).angle, byId(after, id).frameId]), ['in', 'area'].map(id => [byId(before, id).x, 0, byId(before, id).frameId]));
  assert.equal(byId(after, 'out').angle, 1);
});

it('what is deleted takes no room, and no frame goes around it', () => {
  const gone = Array.from({ length: LIMITS.elements }, (_, i) => ({ ...shape(`gone${i}`, 'rectangle', 5000, 5000, 9, 9), isDeleted: true, frameId: 'inner' }));
  const { drawing } = schema.parseDrawing({ type: 'excalidraw', version: 2, elements: [...gone, shape('inner', 'frame', 0, 0, 90, 90)] });
  const next = applyOps(drawing, addOps(drawing, [shape('new', 'rectangle', 200, 0, 90, 90)], meter));
  assert.equal(overLimit(next.drawing, drawing, next.touched), null);
  const { x, width } = byId(sketch(drawing).frame('area', 'Area', { around: 'inner' }).drawing(), 'area');
  assert.ok(x > -100 && width < 300);
});

describe('one edit', () => {
  /** Numbers in a fixed order for a seed. */
  const dice = seed => max => {
    seed = (seed * 1664525 + 1013904223) >>> 0;
    return Math.floor((seed / 2 ** 32) * max);
  };
  /** A file as another app writes it: words measured with its fonts, arrows ended where it ends them, and labels that name no frame. */
  const foreign = roll => {
    const plan = sketch();
    for (let i = 0; i < 7; i++) plan.shape(`s${i}`, ['rectangle', 'ellipse', 'diamond', 'stickynote'][roll(4)], [roll(900), roll(600), 80 + roll(120), 60 + roll(80)], { ...(roll(3) ? { text: `Words ${i}` } : {}), ...(roll(2) ? { backgroundColor: '#a5d8ff' } : {}) });
    for (let i = 0; i < 4; i++) plan.arrow(`a${i}`, `s${i}`, `s${i + 1 + roll(2)}`, { elbowed: roll(2) > 0, ...(roll(2) ? { text: `To ${i}` } : {}) });
    plan.text('loose', 'Loose words', [roll(900), roll(600)]);
    plan.frame('f0', 'First', { around: ['s0', 's1'] });
    plan.frame('f1', 'Second', [roll(800), roll(500), 260, 200]);
    const file = JSON.parse(schema.serializeDrawing(plan.drawing()));
    for (const element of file.elements) {
      if (element.type === 'text' && element.containerId) Object.assign(element, { frameId: null, x: element.x + roll(9) - 4, y: element.y + roll(9) - 4, width: element.width + roll(20) });
      if (element.type === 'arrow' && !element.elbowed) Object.assign(element, { x: element.x + roll(7) - 3, y: element.y + roll(7) - 3 });
      if (element.type !== 'text' && element.type !== 'arrow' && !roll(4)) element.groupIds = ['g'];
    }
    return schema.parseDrawing(file).drawing;
  };
  const box = drawing => id => boxOf(byId(drawing, id));
  const edits = {
    move: (drawing, id, roll) => moveOps(drawing, [id], roll(200) - 100, roll(200) - 100),
    resize: (drawing, id, roll) => { const from = box(drawing)(id); return resizeOps(drawing, [id], from, { ...from, width: from.width + roll(160), height: from.height + roll(120) }, meter); },
    turn: (drawing, id) => turnOps(drawing, [id], 0.4, [0, 0], meter),
    flip: (drawing, id) => flipOps(drawing, [id], 'x', meter),
    color: (drawing, id) => styleOps(drawing, [id], { strokeColor: '#e03131', fontSize: 28 }, meter),
    lock: (drawing, id) => lockOps(drawing, [id], true),
    write: (drawing, id) => textOps(drawing, id, 'Quite some other words than before', meter),
    order: (drawing, id, roll) => orderOps(drawing, [id], ['front', 'back', 'forward', 'backward'][roll(4)]),
    delete: (drawing, id) => deleteOps(drawing, [id]),
  };

  it('of one element leaves every other as the file has it, but for its label, its arrows and what is in its frame', () => {
    for (let seed = 1; seed <= 600; seed++) {
      const roll = dice(seed);
      const before = foreign(roll);
      const all = before.elements.filter(element => !(element.type === 'text' && element.containerId));
      const { id, type } = all[roll(all.length)];
      const names = Object.keys(edits);
      const name = names[roll(names.length)];
      const after = applyPersons(before, edits[name](before, id, roll), 5).drawing;
      const mine = new Set([id]);
      const joined = () => {
        for (const drawing of [before, after])
          for (const element of drawing.elements) {
            if (element.type === 'text' && mine.has(element.containerId)) mine.add(element.id);
            const ends = element.type === 'arrow' ? [element.startBinding, element.endBinding].flatMap(end => end?.elementId ?? []) : [];
            if (ends.some(end => mine.has(end) && end !== element.id)) mine.add(element.id);
            // Shapes name the arrows on them, and one that goes or lets go is named no more.
            if (element.id === id) for (const end of ends) mine.add(`${end} is named`);
          }
      };
      if (type === 'frame') for (const drawing of [before, after]) for (const element of drawing.elements) if (element.frameId === id) mine.add(element.id);
      joined();
      joined();
      // The keys of the order are the fewest that give the new one, which may be another's; and a shape that is named keeps the rest.
      const seen = element => JSON.stringify(element, (key, value) => ((name === 'order' && key === 'index') || (mine.has(`${element.id} is named`) && ['boundElements', 'version', 'versionNonce', 'updated'].includes(key)) ? undefined : value), 1);
      const others = ({ elements }) => elements.filter(element => !mine.has(element.id)).map(seen);
      assert.deepEqual(others(after), others(before), `seed ${seed}, ${name} ${id}`);
    }
  });
});

it('a text goes into the empty shape or arrow picked with it: over it, in its frame, turned as it is; anything else is left alone', () => {
  const free = { ...newText({ x: 400, y: 300 }, DEFAULT_STYLE), id: 't', text: 'Pay the bill', originalText: 'Pay the bill' };
  const start = sketch().shape('under', 'rectangle', [0, 0, 60, 60]).shape('box', 'rectangle', [0, 200, 200, 90]).shape('full', 'ellipse', [300, 0, 160, 80], { text: 'Full' }).arrow('join', 'under', 'box').drawing();
  const [first, ...rest] = start.elements;
  const drawing = { ...start, elements: [free, first, ...rest.map(element => (element.id === 'box' ? { ...element, angle: 0.5, groupIds: ['g'] } : element))] };
  const put = id => wordsAndShape([byId(drawing, 't'), byId(drawing, id)]);
  const inside = applyOps(drawing, wordsInOps(drawing, put('box'), meter)).drawing;
  const [text, box] = [byId(inside, 't'), byId(inside, 'box')];
  assert.deepEqual([text.containerId, text.angle, text.groupIds, text.originalText], ['box', 0.5, ['g'], 'Pay the bill']);
  assert.deepEqual(inside.elements.map(({ id }) => id).slice(0, 3), ['under', 'box', 't'], 'the words are over their shape, and that where it was');
  assert.ok(Math.abs(text.x + text.width / 2 - (box.x + box.width / 2)) < 1 && Math.abs(text.y + text.height / 2 - (box.y + box.height / 2)) < 1);
  assert.equal(byId(applyOps(drawing, wordsInOps(drawing, put('join'), meter)).drawing, 't').containerId, 'join');
  assert.deepEqual(wordsInOps(drawing, put('full'), meter), [], 'it has words already');
  assert.equal(wordsAndShape([byId(drawing, 'box'), byId(drawing, 'under')]), null);
});

it('taking away the outline keeps the label readable on light, dark and unfilled shapes', () => {
  for (const [backgroundColor, fillStyle, expected] of [
    ['#ffc9c9', 'solid', '#1e1e1e'], ['transparent', 'solid', '#1e1e1e'],
    ['#1e1e1e', 'solid', '#ffffff'], ['#1e1e1e', 'hachure', '#1e1e1e'],
  ]) {
    const drawing = labeled(withShapes(shape('box', 'rectangle', 0, 0, 180, 80, { backgroundColor, fillStyle, strokeColor: '#1971c2' })), 'box', 'Ready', 'label');
    const after = run(drawing, styleOps(drawing, ['box'], { strokeColor: 'transparent' }));
    assert.equal(byId(after, 'label').strokeColor, expected);
  }
});

it('words follow the paper and the fill as they go in and out, unless given their own color', () => {
  for (const strokeColor of ['transparent', '#1971c2']) {
    const style = { ...DEFAULT_STYLE, strokeColor, backgroundColor: '#101010' };
    for (const textColor of [undefined, '#e03131']) {
      const words = { ...newText('Ready', { x: 0, y: 0 }, { ...DEFAULT_STYLE, textColor }), id: 'words' };
      const drawing = withShapes(words, shape('box', 'rectangle', 300, 0, 180, 80, style));
      const around = shapesAroundOps(drawing, ['words'], style);
      const pair = wordsAndShape(drawing.elements);
      for (const inside of [run(drawing, around.ops), run(drawing, wordsInOps(drawing, pair))]) {
        const label = byId(inside, 'words');
        assert.equal(label.strokeColor, textColor ?? '#ffffff');
        const outside = run(inside, wordsOutOps(inside, [label.containerId]).ops);
        assert.equal(byId(outside, 'words').strokeColor, textColor ?? (strokeColor === 'transparent' ? '#1e1e1e' : strokeColor));
      }
    }
  }
});

it('an arrow lets go of its own new label, and follows the shape when the words go there', () => {
  const words = { ...newText('Ready', { x: 0, y: 0 }), id: 'words' };
  const start = withShapes(words, shape('box', 'rectangle', 0, 200, 180, 80), shape('end', 'rectangle', 400, 0, 180, 80));
  const drawing = arrowBetween(start, 'arrow', 'words', 'end');
  const put = id => run(drawing, wordsInOps(drawing, wordsAndShape([byId(drawing, 'words'), byId(drawing, id)])));
  const labeled = put('arrow');
  const arrow = byId(labeled, 'arrow');
  assert.equal(arrow.startBinding, null);
  assert.equal(arrow.endBinding.elementId, 'end');
  const moved = run(labeled, moveOps(labeled, ['end'], 30, 0));
  assert.deepEqual(ends(byId(moved, 'arrow'))[0], ends(arrow)[0]);
  const boxed = put('box');
  assert.equal(byId(boxed, 'arrow').startBinding.elementId, 'box');
  assert.ok(ends(byId(boxed, 'arrow'))[0][1] > 180);
  const lower = run(boxed, moveOps(boxed, ['box'], 0, 200));
  assert.ok(ends(byId(lower, 'arrow'))[0][1] > 380);
});

it('a right-angled arrow reaches the new shape as soon as it takes in the words', () => {
  const words = { ...newText('Ready', { x: 0, y: 0 }), id: 'words' };
  const start = withShapes(words, shape('box', 'rectangle', 0, 400, 180, 80), shape('end', 'rectangle', 400, 150, 180, 80));
  const drawing = arrowBetween(start, 'arrow', 'words', 'end', { elbowed: true });
  const pair = wordsAndShape([byId(drawing, 'words'), byId(drawing, 'box')]);
  const boxed = run(drawing, wordsInOps(drawing, pair));
  assert.ok(ends(byId(boxed, 'arrow'))[0][1] > 380);
});
