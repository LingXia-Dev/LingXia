// What leaves the board is what the clipboard has, once, and nothing locked.
import { describe, it } from 'node:test';
import assert from 'node:assert/strict';
import { bindTo } from '../geometry/binding.ts';
import { boundsOf, centerOf, middleOf, union } from '../geometry/box.ts';
import { emptyDrawing, serializeDrawing } from '../schema/index.ts';
import { byId, labeled, run, shape } from '../testing/make.mjs';
import { dice } from '../testing/world.mjs';
import { clipText, cutOf, cutOps, parseClip, pasteOps } from './clipboard.ts';
import { DEFAULT_STYLE, newLinear } from './create.ts';
import { addOps, deleteOps, deletePickedOps, groupOps, lockOps, moveOps } from './edit.ts';
import { roughMeter } from '../geometry/text.ts';

const left = ({ elements }) => elements.filter(({ isDeleted }) => !isDeleted);
const idsOf = drawing => left(drawing).map(({ id }) => id);

/** Frames with shapes in them, words on some, arrows among them, groups and locks. */
function anyDrawing(random) {
  const some = n => Math.floor(random() * n);
  const put = (drawing, element) => run(drawing, addOps(drawing, [element], roughMeter));
  let drawing = emptyDrawing();
  for (let f = 0; f < 3; f++) drawing = put(drawing, { ...shape(`frame${f}`, 'frame', f * 700, 0, 600, 500), name: `Frame ${f}` });
  const shapes = Array.from({ length: 9 }, (_, i) => `s${i}`);
  for (const id of shapes) {
    drawing = put(drawing, shape(id, ['rectangle', 'ellipse', 'diamond'][some(3)], some(3) * 700 + 20 + some(2) * 260, 20 + some(7) * 150, 200, 90));
    if (random() < 0.5) drawing = labeled(drawing, id, `Words of ${id}`, `${id}-text`);
  }
  for (let i = 0; i < 4; i++) {
    const [a, b] = [byId(drawing, shapes[some(9)]), byId(drawing, shapes[some(9)])];
    if (a !== b) drawing = run(drawing, addOps(drawing, [{ ...newLinear('arrow', [centerOf(a), centerOf(b)], DEFAULT_STYLE), id: `a${i}`, startBinding: bindTo(a, centerOf(a)), endBinding: bindTo(b, centerOf(b)) }], roughMeter));
  }
  if (random() < 0.6) drawing = run(drawing, groupOps(drawing, [shapes[some(9)], shapes[some(9)]]));
  if (random() < 0.6) drawing = run(drawing, lockOps(drawing, [`frame${some(3)}`, shapes[some(9)], shapes[some(9)]].slice(some(3)), true));
  return drawing;
}
/** What of a drawing a person sees or keeps, whatever the ids are. */
const seen = drawing => {
  const names = new Map(left(drawing).map(({ id, type, x, y }) => [id, `${type} ${Math.round(x)} ${Math.round(y)}`]));
  return left(drawing).map(({ type, x, y, width, height, originalText, containerId, locked }) => [type, ...[x, y, width, height].map(Math.round), originalText, names.get(containerId), locked].join(' ')).sort();
};

describe('a cut', () => {
  it('and a paste at the same place give the drawing back, with each element once, whatever is picked', () => {
    for (let seed = 1; seed <= 400; seed++) {
      const random = dice(seed);
      const drawing = anyDrawing(random);
      // Words on a shape are picked with it.
      const pick = left(drawing).filter(({ containerId }) => !containerId && random() < 0.3).map(({ id }) => id);
      const clip = cutOf(drawing, pick);
      if (!clip.elements.length) continue;
      const without = run(drawing, cutOps(drawing, clip));
      const taken = new Set(clip.elements.map(({ id }) => id));
      assert.deepEqual(idsOf(without), idsOf(drawing).filter(id => !taken.has(id)), `seed ${seed}: what is gone is what the clip has`);
      for (const { id, locked } of left(drawing)) if (locked) assert.ok(byId(without, id) && !byId(without, id).isDeleted, `seed ${seed}: ${id} is locked`);
      const back = run(without, pasteOps(without, parseClip(clipText(clip)), middleOf(union(clip.elements.map(boundsOf)))).ops);
      assert.deepEqual(seen(back), seen(drawing), `seed ${seed}: ${pick}`);
    }
  });

  it('of a frame takes along what is in it, but for what is locked', () => {
    let drawing = run(emptyDrawing(), addOps(emptyDrawing(), [shape('in', 'rectangle', 20, 20, 90, 60), shape('kept', 'rectangle', 200, 20, 90, 60), shape('out', 'rectangle', 900, 0, 90, 60)], roughMeter));
    drawing = run(drawing, addOps(drawing, [{ ...shape('f', 'frame', 0, 0, 600, 400), name: 'Sprint' }], roughMeter));
    drawing = run(drawing, lockOps(drawing, ['kept'], true));
    const clip = cutOf(drawing, ['f']);
    assert.deepEqual(clip.elements.map(({ id }) => id).sort(), ['f', 'in']);
    const without = run(drawing, cutOps(drawing, clip));
    assert.deepEqual([idsOf(without), byId(without, 'kept').frameId], [['kept', 'out'], null]);
    assert.equal(serializeDrawing(without).includes('"f"'), false);
  });

  it('treats the words on a shape as the shape, whatever is locked in the file', () => {
    let drawing = run(emptyDrawing(), addOps(emptyDrawing(), [shape('f', 'frame', 0, 0, 600, 400), shape('a', 'rectangle', 20, 20, 200, 90), shape('b', 'rectangle', 300, 20, 200, 90)], roughMeter));
    for (const id of ['a', 'b']) drawing = labeled(drawing, id, 'Words', `${id}-text`);
    drawing = run(drawing, [{ op: 'update', id: 'a', set: { locked: true } }, { op: 'update', id: 'b-text', set: { locked: true } }]);
    assert.deepEqual(cutOf(drawing, ['f', 'a', 'b']).elements.map(({ id }) => id).sort(), ['b', 'b-text', 'f']);
  });

  it('takes nothing off once something of it is no longer what the clip has', () => {
    const drawing = labeled(run(emptyDrawing(), addOps(emptyDrawing(), [shape('a', 'rectangle', 0, 0, 200, 90)], roughMeter)), 'a', 'Words', 'a-text');
    const clip = cutOf(drawing, ['a']);
    const moved = run(drawing, moveOps(drawing, ['a'], 5, 0));
    assert.equal(cutOps(moved, clip), null);
    assert.equal(cutOps(run(drawing, lockOps(drawing, ['a'], true)), clip), null);
    assert.equal(cutOps(run(drawing, deleteOps(drawing, ['a'])), clip), null);
  });
});

it('frames that are deleted alone leave what is in them; with anything else they take it along', () => {
  let drawing = run(emptyDrawing(), addOps(emptyDrawing(), [shape('in', 'rectangle', 20, 20, 90, 60), shape('kept', 'rectangle', 200, 20, 90, 60), shape('out', 'rectangle', 900, 0, 90, 60)], roughMeter));
  drawing = run(drawing, addOps(drawing, [{ ...shape('f', 'frame', 0, 0, 600, 400), name: 'Sprint' }], roughMeter));
  drawing = run(drawing, lockOps(drawing, ['kept'], true));
  const after = ids => idsOf(run(drawing, deletePickedOps(drawing, ids)));
  assert.deepEqual([after(['f']), after(['f', 'out']), after(['f', 'kept'])], [['in', 'kept', 'out'], ['kept'], ['in', 'kept', 'out']]);
});
