// What a page's action keeps from the ops it is given is the drawing of the page.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { applyOps } from '../schema/ops.ts';
import { withoutEdits } from '../schema/originals.ts';
import { addOps, frameAround } from '../edit/edit.ts';
import { DEFAULT_STYLE } from '../edit/create.ts';
import { roughMeter } from '../geometry/text.ts';
import { emptyDrawing, parseDrawing, serializeDrawing } from '../schema/parse.ts';
import { sketch } from '../schema/sketch.ts';
import { passing } from './handOver.ts';

const MOST = 64 * 1024;
const picture = (id, letters) => ({ id, mimeType: 'image/png', dataUrl: `data:image/png;base64,${'A'.repeat(letters)}`, width: 60, height: 40 });

/** Hands everything over as an action gets it, each part `times` times. */
function handedOver(from, to, times = 1, keeps = from) {
  let [kept, has] = [keeps, from];
  const { next } = passing();
  for (let i = 0; i < 1_000; i++) {
    const part = next(has, to);
    if (part === null || typeof part === 'string') return { kept, end: part, count: i };
    assert.ok(JSON.stringify(part.ops).length < MOST, 'a page action takes no more');
    for (let j = 0; j < times; j++) kept = applyOps(kept, JSON.parse(JSON.stringify(part.ops)), { lenient: true }).drawing;
    has = part.drawing;
  }
  return assert.fail('it never ends');
}
/** Without what says how often each was touched. */
const inside = drawing => JSON.parse(serializeDrawing(drawing), (key, value) => (['version', 'versionNonce', 'updated', 'index'].includes(key) ? undefined : key === 'boundElements' ? value?.map(({ id }) => id).sort() : value));

const plan = sketch();
for (let i = 0; i < 400; i++) {
  plan.shape(`s${i}`, 'rectangle', [(i % 20) * 260, Math.floor(i / 20) * 160, 180, 80], { text: `Step ${i}` });
  if (i) plan.arrow(`a${i}`, `s${i - 1}`, `s${i}`);
}
const large = plan.image('photo', picture('p', 40_000), [0, -300, 60, 40]).drawing();

for (const [what, times] of [['once', 1], ['twice, as after an answer that was lost', 2]])
  test(`a large drawing goes over in parts, each heard ${what}, and so does a change to it`, () => {
    const there = handedOver(emptyDrawing(), large, times);
    assert.ok(there.end === null && there.count > 5);
    assert.deepEqual(inside(there.kept), inside(large));
    const less = parseDrawing(serializeDrawing(sketch(large).remove(['s3', 's4', 's5']).move('s9', 40, 0).setText('s10', 'Done').drawing())).drawing;
    assert.deepEqual(inside(handedOver(large, less, times).kept), inside(less));
  });

test('what no call can hold is said to be too large, and holds nothing else up', () => {
  const plan = sketch(large).move('s1', 0, -40).text('last', 'After it', [0, -900]);
  const more = sketch(plan.drawing()).image('huge', picture('h', 80_000), [0, -600, 60, 40]).drawing();
  const { end, kept } = handedOver(large, more);
  assert.equal(end, 'too-large');
  const words = kept.elements.map(({ id, x, y }) => [id, x, y]);
  assert.deepEqual(words, more.elements.map(({ id, x, y }) => [id, x, y]));
});

test('what could not be read is kept again once every change to it is taken back', () => {
  const file = { type: 'excalidraw', version: 2, elements: [{ id: 'a', type: 'rectangle', x: 0, y: 0, width: 90, height: 60, strokeColor: 7, opacity: 'half' }], appState: { viewBackgroundColor: 5 } };
  const read = parseDrawing(JSON.stringify(file)).drawing;
  const { drawing, inverse } = applyOps(read, [{ op: 'update', id: 'a', set: { strokeColor: '#e03131' } }, { op: 'background', color: '#fffce8' }]);
  const undone = withoutEdits(drawing, applyOps(drawing, inverse, { lenient: true }).drawing, [inverse]);
  const { kept } = handedOver(read, drawing);
  const inFile = each => { const { elements: [{ strokeColor, opacity }], appState } = JSON.parse(serializeDrawing(each)); return [strokeColor, opacity, appState.viewBackgroundColor]; };
  assert.deepEqual(inFile(kept), ['#e03131', 'half', '#fffce8']);
  assert.deepEqual(inFile(handedOver(drawing, undone, 2, kept).kept), [7, 'half', 5]);
});

test('a picture that nothing shows any more is not handed over', () => {
  const shown = sketch(emptyDrawing()).image('huge', picture('h', 80_000), [0, 0, 60, 40]).drawing();
  assert.equal(handedOver(emptyDrawing(), sketch(shown).remove('huge').drawing()).end, null);
});

/** Drawings of the same few ids, whatever refers to what: much of it is mended as soon as it is applied. */
function anyDrawing(random, isSound) {
  const pick = all => all[Math.floor(random() * all.length)];
  const ids = Array.from({ length: 1_200 }, (_, i) => `e${i}`);
  const some = () => (random() < 0.4 ? pick(ids) : null);
  const elements = ids.filter(() => random() < 0.7).sort(() => random() - 0.5).map(id => {
    const base = { id, x: Math.floor(random() * 900), y: Math.floor(random() * 900), width: 90, height: 60, frameId: some(), version: 1 + Math.floor(random() * 9), isDeleted: random() < 0.05, customData: { note: 'x'.repeat(!isSound && random() < 0.0005 ? 70_000 : 40) } };
    const type = pick(['rectangle', 'frame', 'text', 'arrow']);
    if (type === 'text') return { ...base, type, text: id, originalText: id, fontSize: 20, containerId: some() };
    if (type === 'arrow') return { ...base, type, points: [[0, 0], [50, 50]], startBinding: { elementId: pick(ids), focus: 0, gap: 1 }, endBinding: null };
    return { ...base, type };
  });
  if (!isSound) return { ...emptyDrawing(), elements };
  // Read twice, so that the file has nothing else left to keep.
  const read = parseDrawing({ type: 'excalidraw', elements }).drawing;
  return parseDrawing(JSON.stringify({ type: 'excalidraw', elements: read.elements })).drawing;
}
test('handing over ends whatever the drawings are, and says when it could not give all', () => {
  let seed = 7;
  const random = () => ((seed = (seed * 16807) % 2147483647) - 1) / 2147483646;
  for (let i = 0; i < 8; i++) {
    const isSound = i % 2 === 0;
    const to = anyDrawing(random, isSound);
    const { end, count, kept } = handedOver(anyDrawing(random, true), to);
    assert.ok(count < 60, `${count} calls`);
    if (isSound) assert.deepEqual([end, inside(kept)], [null, inside(to)]);
    else assert.ok(end === 'stuck' || end === 'too-large', 'it never becomes what cannot be');
  }
});

test('a frame around more shapes than one call holds takes them in', () => {
  const plan = sketch();
  for (let i = 0; i < 950; i++) plan.shape(`shape_number_${i}`, 'rectangle', [(i % 25) * 120, Math.floor(i / 25) * 80, 100, 60]);
  const from = plan.drawing();
  const to = applyOps(from, addOps(from, [frameAround(from, from.elements.map(({ id }) => id), DEFAULT_STYLE)], roughMeter)).drawing;
  const { end, kept, count } = handedOver(from, to);
  assert.ok(end === null && count < 6);
  assert.deepEqual(inside(kept), inside(to));
});

test('taking off more than one call can name goes over in parts', () => {
  assert.deepEqual(handedOver(large, sketch(large).remove(large.elements.flatMap(({ id, containerId, type }) => (containerId || type === 'image' ? [] : [id]))).drawing()).end, null);
});
