import { test } from 'node:test';
import assert from 'node:assert/strict';
import { emptyDrawing } from '../schema/index.ts';
import { roughMeter } from '../geometry/text.ts';
import { advance, begin, finish } from './act.ts';
import { DEFAULT_STYLE, newImage } from './create.ts';
import { cropped, slid, wholeOf } from './crop.ts';
import { addOps } from './edit.ts';
import { byId, run } from '../testing/make.mjs';

const size = { width: 400, height: 200 };
const picture = { ...newImage('file', { x: 100, y: 100, width: 200, height: 100 }), id: 'pic' };
const near = (a, b) => assert.ok(Object.keys(b).every(key => Math.abs(a[key] - b[key]) < 1e-6), `${JSON.stringify(a)} is not ${JSON.stringify(b)}`);

test('an edge cuts the picture where it stands, and comes back to the whole of it', () => {
  const cut = cropped(picture, size, [1, 0], [-50, 30]);
  near(cut, { x: 100, y: 100, width: 150, height: 100 });
  near(cut.crop, { x: 0, y: 0, width: 300, height: 200, naturalWidth: 400, naturalHeight: 200 });
  near(wholeOf(cut, size), { x: 100, y: 100, width: 200, height: 100 });
  const back = cropped(cut, size, [1, 0], [500, 0]);
  assert.equal(back.crop, null);
  near(back, { x: 100, width: 200 });
});

test('a mirrored picture is cut at the side the person sees', () => {
  const cut = cropped({ ...picture, scale: [-1, 1] }, size, [-1, 0], [50, 0]);
  near(cut, { x: 150, width: 150 });
  near(cut.crop, { x: 0, width: 300 });
  near(wholeOf(cut, size), { x: 100, width: 200 });
});

test('a turned picture keeps the edge across from the one that is dragged', () => {
  const turned = { ...picture, angle: Math.PI / 2 };
  // Turned by a quarter, its right edge is at the bottom.
  const cut = cropped(turned, size, [1, 0], [0, -50]);
  near(cut, { width: 150, height: 100 });
  near({ x: cut.x + cut.width / 2, y: cut.y + cut.height / 2 }, { x: 200, y: 125 });
});

test('the picture slides under the part that is kept, as far as there is picture', () => {
  const cut = cropped(picture, size, [1, 0], [-100, 0]);
  near(slid(cut, size, [-30, 0]).crop, { x: 60, width: 200 });
  const far = slid(cut, size, [-900, 0]);
  near(far.crop, { x: 200, width: 200 });
  near(far, { x: 100, width: 100 });
});

test('dragging a corner on the board crops the picture and nothing else of it', () => {
  const drawing = run(emptyDrawing(), addOps(emptyDrawing(), [picture], roughMeter));
  const board = { drawing, selected: new Set(['pic']), scope: null, tool: 'select', style: DEFAULT_STYLE, zoom: 1, isCoarse: false, meter: roughMeter, crop: { id: 'pic', size } };
  const act = advance(board, begin(board, { point: [300, 200] }), { point: [260, 180] });
  const next = byId(run(drawing, finish(board, act).ops), 'pic');
  near(next, { x: 100, y: 100, width: 160, height: 80 });
  near(next.crop, { x: 0, y: 0, width: 320, height: 160 });
  assert.deepEqual(finish(board, begin(board, { point: [300, 200] })).ops, []);
});
