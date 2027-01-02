// Whether a step came to nothing: all that is drawn or saved counts, and what is not known for sure keeps the step.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { applyOps, parseDrawing, sketch } from '../schema/index.ts';
import { beganBefore, beginning, goOn, leftOf } from './began.ts';

const first = () => sketch().shape('a', 'rectangle', [0, 0, 90, 60]).shape('b', 'ellipse', [300, 0, 90, 60]).shape('c', 'diamond', [600, 0, 90, 60]).drawing();
/** What is left of a step of these batches, kept along the way and made out from what takes it back. */
function left(drawing, ...batches) {
  const began = beginning(drawing);
  const inverses = [];
  let now = drawing;
  for (const ops of batches) {
    const applied = applyOps(now, typeof ops === 'function' ? ops(now) : ops);
    assert.deepEqual(applied.problems, []);
    goOn(began, now, applied);
    inverses.unshift(applied.inverse);
    now = applied.drawing;
  }
  return [leftOf(began, now), leftOf(beganBefore(now, inverses), now)];
}
const set = (id, fields) => [{ op: 'update', id, set: fields }];
const nothing = [[], []];
const something = [null, null];

test('a change and its contrary leave nothing', () => {
  assert.deepEqual(left(first(), set('a', { strokeWidth: 4 }), set('a', { strokeWidth: 2 })), nothing);
  assert.deepEqual(left(first(), set('a', { strokeWidth: 4 }), set('b', { x: 1 }), set('a', { strokeWidth: 2 })), something);
  assert.deepEqual(left(first(), [{ op: 'background', color: '#fff9db' }], [{ op: 'background', color: '#ffffff' }]), nothing);
  assert.deepEqual(left(first(), [{ op: 'background', color: '#fff9db' }]), something);
});

test('what was there and was taken off or put elsewhere keeps the step, be it back', () => {
  const back = now => [{ op: 'add', elements: [first().elements.find(({ id }) => id === 'b')], after: now.elements[0].id }];
  assert.deepEqual(left(first(), [{ op: 'delete', ids: ['b'] }], back), something);
  assert.deepEqual(left(first(), [{ op: 'reorder', ids: ['a'], after: 'c' }], [{ op: 'reorder', ids: ['a'], after: null }]), something);
});

test('another seed draws another line', () => {
  const drawing = first();
  const began = beginning(drawing);
  goOn(began, drawing, { touched: new Set(['a']), inverse: [] });
  assert.deepEqual(leftOf(began, drawing), []);
  const elements = drawing.elements.map(element => (element.id === 'a' ? { ...element, seed: element.seed + 1 } : element));
  assert.equal(leftOf(began, { ...drawing, elements }), null);
});

test('what could not be read and is then written over keeps the step', () => {
  const file = { ...first(), appState: { viewBackgroundColor: 123 } };
  const { drawing } = parseDrawing(JSON.stringify({ ...file, elements: file.elements.map(element => (element.id === 'a' ? { ...element, opacity: 'much' } : element)) }));
  assert.equal(drawing.unreadFields.length, 2);
  assert.deepEqual(left(drawing, [{ op: 'background', color: '#fff9db' }], [{ op: 'background', color: drawing.appState.viewBackgroundColor }]), something);
  const { opacity } = drawing.elements[0];
  assert.deepEqual(left(drawing, set('a', { opacity: 50 }), set('a', { opacity })), something);
  assert.deepEqual(left(drawing, set('b', { opacity: 50 }), set('b', { opacity: 100 })), nothing);
});

test('a number as good as the same is set to what it was; one that differs to see is another', () => {
  assert.deepEqual(left(first(), set('a', { x: 1 }), set('a', { x: 1e-12 })), [[{ op: 'update', id: 'a', set: { x: 0 } }], [{ op: 'update', id: 'a', set: { x: 0 } }]]);
  assert.deepEqual(left(first(), set('a', { x: 1 }), set('a', { x: 0.001 })), something);
});

test('a small number of an app, or of the look, is no rounding', () => {
  const { drawing } = applyOps(first(), set('a', { customData: { tolerance: 0 }, roughness: 0 }));
  assert.deepEqual(left(drawing, set('a', { customData: { tolerance: 1 } }), set('a', { customData: { tolerance: 5e-8 } })), something);
  assert.deepEqual(left(drawing, set('a', { customData: { tolerance: 1 } }), set('a', { customData: { tolerance: 0 } })), nothing);
  assert.deepEqual(left(drawing, set('a', { roughness: 1 }), set('a', { roughness: 5e-8 })), something);
});
