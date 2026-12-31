import { it } from 'node:test';
import assert from 'node:assert/strict';
import { applyOps, emptyDrawing, sketch } from './index.ts';
import { flow, shape } from '../testing/make.mjs';

const plain = value => JSON.parse(JSON.stringify(value));

it('ops one after another give what they give on the same drawing just read, whatever they join, take off or move', () => {
  const bound = elementId => ({ elementId, mode: 'orbit', fixedPoint: [0.5001, 0.5001] });
  const calls = [
    [{ op: 'add', elements: [shape('a', 'rectangle', 0, 300, 90, 90)] }],
    [{ op: 'add', elements: [shape('f', 'frame', -50, 250, 400, 400), shape('b', 'ellipse', 200, 300, 90, 90)], after: 'login' }],
    [{ op: 'update', id: 'arrow', set: { endBinding: bound('b') } }, { op: 'update', id: 'a', set: { frameId: 'f' } }],
    [{ op: 'update', id: 'a', set: { x: 20 } }],
    [{ op: 'update', id: 'login-text', set: { containerId: 'a' } }],
    [{ op: 'reorder', ids: ['a', 'arrow'], after: null }],
    [{ op: 'delete', ids: ['b'] }, { op: 'add', elements: [shape('b', 'diamond', 200, 300, 90, 90)], after: 'f' }],
    [{ op: 'add', elements: [shape('c', 'rectangle', 0, 600, 90, 90)] }, { op: 'update', id: 'arrow', set: { startBinding: bound('c') } }],
    [{ op: 'delete', ids: ['f', 'session'] }],
    [{ op: 'add', elements: [shape('d', 'rectangle', 0, 900, 90, 90)] }],
  ];
  let drawing = flow();
  for (const ops of calls) {
    const next = applyOps(drawing, ops, { at: 1 });
    assert.deepEqual(next.problems, []);
    assert.deepEqual(plain(next.drawing), plain(applyOps(plain(drawing), ops, { at: 1 }).drawing));
    const bonds = value => value.elements.map(({ id, type, x, containerId, frameId, startBinding, endBinding, boundElements }) => [id, type, x, containerId, frameId, startBinding, endBinding, new Set(boundElements.map(each => each.id))]);
    assert.deepEqual(bonds(applyOps(next.drawing, next.inverse, { lenient: true }).drawing), bonds(drawing));
    drawing = next.drawing;
  }
});

it('two ways on from one drawing do not see each other', () => {
  const start = applyOps(emptyDrawing(), sketch().shape('a', 'rectangle', [0, 0, 90, 90]).ops()).drawing;
  const add = (drawing, ...ids) => applyOps(drawing, [{ op: 'add', elements: ids.map(id => shape(id, 'rectangle', 0, 0, 9, 9)) }]).drawing;
  const [one, other] = [add(start, 'x', 'y'), add(start, 'y')];
  for (const [drawing, there] of [[start, ['a']], [one, ['a', 'x', 'y']], [other, ['a', 'y']]])
    for (const id of ['a', 'x', 'y']) assert.equal(applyOps(drawing, [{ op: 'update', id, set: { x: 5 } }]).problems.length, there.includes(id) ? 0 : 1, id);
});

it('an element that comes again under its id is newer than the one that went', () => {
  const drawing = flow();
  const { version } = drawing.elements.find(({ id }) => id === 'login');
  const next = applyOps(drawing, [{ op: 'delete', ids: ['login'] }, { op: 'add', elements: [shape('login', 'ellipse', 0, 0, 180, 80)], after: null }]).drawing;
  assert.ok(next.elements[0].version > version);
});

it('a late picture whose id is that of another by now keeps its own bytes, under an id that is free', () => {
  const file = (id, bytes) => ({ id, mimeType: 'image/png', dataURL: `data:image/png;base64,${bytes}`, created: 1 });
  const image = (id, fileId) => ({ ...shape(id, 'rectangle', 0, 0, 40, 40), type: 'image', fileId, status: 'saved', scale: [1, 1], crop: null });
  const pasted = (id, bytes) => [{ op: 'add-files', files: { logo: file('logo', bytes) } }, { op: 'add', elements: [image(id, 'logo')] }];
  let { drawing } = applyOps(emptyDrawing(), pasted('a', 'AAAA'));
  for (const [id, bytes] of [['b', 'BBBB'], ['c', 'CCCC'], ['d', 'AAAA'], ['e', 'BBBB']]) ({ drawing } = applyOps(drawing, pasted(id, bytes), { lenient: true }));
  assert.deepEqual(drawing.elements.map(({ id, fileId }) => [id, drawing.files[fileId].dataURL.slice(-4)]), [['a', 'AAAA'], ['b', 'BBBB'], ['c', 'CCCC'], ['d', 'AAAA'], ['e', 'BBBB']]);
  assert.deepEqual(Object.entries(drawing.files).map(([key, { id }]) => [key, id]), [['logo', 'logo'], ['logo-2', 'logo-2'], ['logo-3', 'logo-3']]);
});
