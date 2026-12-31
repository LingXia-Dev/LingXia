import { describe, it } from 'node:test';
import assert from 'node:assert/strict';
import { createHash } from 'node:crypto';
import { aroundOf } from './draw/around.ts';
import { shownColor } from './draw/color.ts';
import { labelGap } from './draw/gap.ts';
import { ShapeCache, drawElement } from './draw/shape.ts';
import { drawingToSvg } from './draw/svg.ts';
import { pathData } from './rough/index.ts';
import { addOps } from './edit/edit.ts';
import { DEFAULT_STYLE, newLinear, newStroke, newText } from './edit/create.ts';
import { emptyDrawing, sketch } from './schema/index.ts';
import { boundsOf } from './geometry/box.ts';
import { labelPlace } from './geometry/text.ts';
import { flow, run, shape } from './testing/make.mjs';

const written = ({ path, ...piece }) => ({ d: typeof path === 'string' ? path : pathData(path), ...piece });
const digest = element => createHash('sha256').update(JSON.stringify(drawElement(element).map(written))).digest('hex').slice(0, 12);

// The wobble comes from the seed, so a file must look the same everywhere and after every change here.
// These were taken from shapes checked against the format's own renderer.
const PINNED = {
  box: [shape('a', 'rectangle', 0, 0, 180, 80, { backgroundColor: '#a5d8ff', fillStyle: 'cross-hatch' }), '455aff632686'],
  diamond: [shape('a', 'diamond', 0, 0, 180, 120, { strokeStyle: 'dashed' }), '1d3ffe7847c1'],
  ellipse: [shape('a', 'ellipse', 0, 0, 160, 100, { backgroundColor: '#ffc9c9', fillStyle: 'zigzag', roughness: 2 }), '3f52484ae40c'],
  note: [shape('a', 'stickynote', 0, 0, 180, 180, { roughness: 2 }), 'ea24f0207c85'],
  arrow: [{ ...newLinear('arrow', [[0, 0], [90, 40], [200, 10]], { ...DEFAULT_STYLE, startArrowhead: 'circle_outline', endArrowhead: 'triangle' }), seed: 7 }, '83bb3249fb72'],
  elbow: [{ ...newLinear('arrow', [[0, 0], [90, 0], [90, 80], [200, 80]], { ...DEFAULT_STYLE, elbowed: true }), seed: 7 }, 'ac56e495d72b'],
  pen: [{ ...newStroke(Array.from({ length: 30 }, (_, i) => [i * 5, Math.sin(i / 4) * 20]), []), seed: 7 }, 'a30a966c6dd4'],
};

describe('shapes', () => {
  for (const [name, [element, expected]] of Object.entries(PINNED)) it(`a ${name} keeps its hand-drawn line`, () => assert.equal(digest(element), expected));

  it('a slice that goes all the way round is a whole ellipse, with its words in it', () => {
    const [whole, round] = [undefined, { start: 1, sweep: 2 * Math.PI }].map(arc => ({ ...shape('a', 'ellipse', 0, 0, 160, 100), ...(arc ? { arc } : {}) }));
    assert.equal(digest(round), digest(whole));
    const words = { ...newText('Hello', { x: 0, y: 0 }, DEFAULT_STYLE, whole), id: 't' };
    assert.deepEqual(labelPlace(round, words), labelPlace(whole, words));
  });

  it('are drawn again only when their own form changes', () => {
    const cache = new ShapeCache();
    const box = shape('a', 'rectangle', 0, 0, 100, 50);
    const drawn = cache.piecesOf(box);
    assert.equal(cache.piecesOf({ ...box, x: 50, angle: 1, strokeColor: '#e03131', version: 9 }), drawn);
    assert.notEqual(cache.piecesOf({ ...box, width: 120 }), drawn);
    const empty = cache.piecesOf(box);
    assert.notEqual(cache.piecesOf({ ...box, backgroundColor: '#ffc9c9' }), empty);
  });

  it('fill a line only where it closes', () => {
    const line = points => newLinear('line', points, { ...DEFAULT_STYLE, backgroundColor: '#ffc9c9' });
    const isFilled = element => drawElement(element).some(({ ink }) => ink === 'fill');
    assert.deepEqual([[[0, 0], [100, 0], [50, 80]], [[0, 0], [100, 0], [50, 80], [3, 2]], [[0, 0], [5, 0]]].map(points => isFilled(line(points))), [false, true, false]);
  });
});

describe('colors', () => {
  it('trade light for dark and keep their hue and their alpha', () => {
    assert.equal(shownColor('#ffffff', true), '#121212');
    assert.equal(shownColor('#1e1e1e', true), '#d3d3d3');
    assert.equal(shownColor('#e0313180', true), `${shownColor('#e03131', true)}80`);
    assert.equal(shownColor('transparent', true), 'transparent');
    assert.equal(shownColor(`gr${'e'}y`, true), shownColor('#808080', true), 'both spellings CSS has');
    assert.equal(shownColor('#ABC', false), '#aabbcc');
    assert.equal(shownColor('red', false), '#ff0000');
    assert.equal(shownColor('#e0313180', false), '#e0313180');
  });

  it('never let anything but a color through', () => {
    assert.equal(shownColor('no color', true), shownColor('#1e1e1e', true));
    assert.equal(shownColor('no color', false, 'transparent'), 'transparent');
    const sly = '"/><script>alert(1)</script>';
    const drawing = run(emptyDrawing(), [
      { op: 'add', elements: [shape('a', 'rectangle', 0, 0, 50, 50, { strokeColor: sly, backgroundColor: sly })] },
      { op: 'background', color: sly },
    ]);
    for (const isDark of [false, true]) assert.ok(!drawingToSvg(drawing, { dark: isDark }).includes('script'));
  });
});

describe('the SVG picture', () => {
  it('holds the words, escaped, and leaves room in an arrow for its label', () => {
    const drawing = run(flow(), [{ op: 'update', id: 'login-text', set: { text: '<b> & "co"' } }]);
    const svg = drawingToSvg(drawing);
    assert.ok(svg.includes('&lt;b&gt; &amp; &quot;co&quot;'));
    assert.ok(!svg.includes('<b>'));
    assert.ok(!svg.includes('NaN') && !svg.includes('undefined'));
  });

  it('of some elements takes one id or any list, with their labels', () => {
    const drawing = flow();
    for (const ids of ['login', ['login'], new Set(['login'])]) {
      const svg = drawingToSvg(drawing, { ids });
      assert.ok(svg.includes('Login') && !svg.includes('Session'));
    }
  });

  it('shows what it does not know as a named box, and nothing deleted', () => {
    const drawing = run(emptyDrawing(), [{ op: 'add', elements: [{ ...shape('odd', 'rectangle', 0, 0, 100, 60), type: 'hologram' }] }]);
    assert.ok(drawingToSvg(drawing).includes('>hologram</text>'));
    const gone = { ...drawing, elements: [{ ...drawing.elements[0], isDeleted: true }] };
    assert.ok(!drawingToSvg(gone).includes('hologram'));
  });

  it('cuts what is in a frame to the frame', () => {
    const drawing = run(emptyDrawing(), [{ op: 'add', elements: [shape('frame', 'frame', 0, 0, 100, 100), { ...shape('box', 'rectangle', 80, 80, 100, 100), frameId: 'frame' }] }]);
    assert.match(drawingToSvg(drawing), /<clipPath id="clip0">.*<g clip-path="url\(#clip0\)">/);
  });

  it('lets an arrow and its words lead out of a frame', () => {
    const start = flow();
    const inFrame = ['arrow'].map(id => ({ op: 'update', id, set: { frameId: 'frame' } }));
    const drawing = run(start, [{ op: 'add', elements: [shape('frame', 'frame', -20, -20, 250, 200)] }, ...inFrame]);
    assert.ok(!drawingToSvg(drawing).includes('clip-path'));
  });

  it('names a frame that has no name, and shortens one too long for it', () => {
    const drawing = run(emptyDrawing(), [{ op: 'add', elements: [shape('a', 'frame', 0, 0, 100, 100), { ...shape('b', 'frame', 200, 0, 100, 100), name: 'A name far longer than the frame is wide' }] }]);
    const svg = drawingToSvg(drawing);
    assert.ok(svg.includes('>Frame</text>'));
    assert.match(svg, />A name[^<]*…<\/text>/);
  });

  it('sets right-to-left words from the right', () => {
    const say = text => drawingToSvg(run(emptyDrawing(), addOps(emptyDrawing(), [{ ...newText(text, { x: 0, y: 0 }), id: 'text' }])));
    assert.match(say('שלום (world)'), /text-anchor="end" direction="rtl"/);
    assert.match(say('hello שלום'), /text-anchor="start" xml/);
  });
});

it('a turned arrow with words is drawn to both its ends', () => {
  const drawing = sketch().shape('a', 'rectangle', [0, 0, 90, 60]).shape('b', 'rectangle', [1000, 0, 90, 60]).arrow('joins', 'a', 'b', { text: 'Yes' }).drawing();
  const label = drawing.elements.find(({ containerId }) => containerId === 'joins');
  const arrow = { ...drawing.elements.find(({ id }) => id === 'joins'), angle: Math.PI / 2 };
  const [, left, top] = /^M(-?[\d.]+)[ ,](-?[\d.]+)/.exec(labelGap(arrow, label));
  const box = boundsOf(arrow);
  assert.ok(box.height > 800 && Number(left) < box.x && Number(top) < box.y);
});

it('what a gesture changes is drawn as it would be in a drawing that has it: in its frame, and with the gap for its label', () => {
  const drawing = sketch().shape('a', 'rectangle', [0, 0, 90, 60]).shape('b', 'rectangle', [300, 0, 90, 60]).arrow('joins', 'a', 'b', { text: 'Yes' }).frame('area', 'Area', { around: ['a', 'b', 'joins'] }).drawing();
  const [label, area] = [drawing.elements.find(({ containerId }) => containerId === 'joins'), drawing.elements.find(({ id }) => id === 'area')];
  for (const over of [[], [{ ...area, opacity: 40 }], [{ ...area, isDeleted: true }], [{ ...label, text: 'No' }], [{ ...label, text: '' }], [{ ...label, containerId: null }], [{ ...label, id: 'new', text: 'More' }, { ...label, isDeleted: true }]]) {
    const ids = new Set(over.map(({ id }) => id));
    const whole = [...drawing.elements.filter(({ id }) => !ids.has(id)), ...over];
    for (const element of whole) assert.deepEqual(aroundOf(drawing.elements, over)(element), aroundOf(whole)(element));
  }
});
