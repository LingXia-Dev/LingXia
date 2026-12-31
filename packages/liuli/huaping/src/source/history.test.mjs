// What is kept to take steps back: repeats of a key take no more than one, and thousands moved at once not all the memory.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { deleteOps, moveOps, styleOps } from '../edit/edit.ts';
import { sketch } from '../schema/index.ts';
import { channel, reader } from '../testing/make.mjs';
import { joined, trimmed } from './history.ts';
import { createHuapingSource } from './source.ts';

const landed = (id, count, { step, others = 0, author = 'me' } = {}) => ({
  batches: [{ id, step, at: 1, origin: { kind: 'person', id: author }, ops: [] }],
  inverse: Array.from({ length: count }, (_, i) => ({ op: 'update', id: `e${i}`, set: { x: 0 }, expect: { x: 1 } })),
  joints: new Map(), change: { was: new Map(), is: new Map(), hidden: [], locked: [], hides: new Map() }, others,
});

test('small steps are kept by number, large ones by what they hold, and never fewer than ten', () => {
  const steps = (count, size) => Array.from({ length: count }, (_, i) => landed(`${i}`, size));
  assert.equal(trimmed(steps(300, 1)).length, 200);
  assert.equal(trimmed(steps(300, 1_000)).length, 40);
  assert.equal(trimmed(steps(300, 10_000)).length, 10);
  const [first, ...rest] = trimmed([...steps(300, 1), landed('a', 1, { step: 's' }), landed('b', 1, { step: 's' })]);
  assert.deepEqual([first.batches[0].id, rest.length], ['101', 200], 'a step of two batches is one');
});

test('only repeats of one step by one person are joined, with nothing in between', () => {
  const last = landed('a', 1, { step: 's' });
  assert.equal(joined(last, landed('b', 1, { step: 's' })).batches.length, 2);
  for (const other of [landed('b', 1, { step: 't' }), landed('b', 1), landed('b', 1, { step: 's', others: 1 }), landed('b', 1, { step: 's', author: 'you' }), { ...landed('b', 1, { step: 's' }), inverse: [{ op: 'add', elements: [] }] }]) assert.equal(joined(last, other), null);
});

test('a key held down is one step to take back and to do again, whatever an agent does meanwhile', async () => {
  const source = createHuapingSource({ key: 'k', load: async () => ({ drawing: sketch().shape('a', 'rectangle', [0, 0, 90, 60], { text: 'Words' }).shape('b', 'ellipse', [300, 0, 90, 60]).arrow('to', 'a', 'b').drawing(), version: '1' }) });
  await source.open();
  const page = channel();
  source.serve({ role: 'editor' }, page);
  const now = () => source.getState().drawing;
  let n = 0;
  const say = (ops, step) => page.say({ t: 'ops', id: `o${n++}`, step, at: n, ops });
  const start = structuredClone(now().elements);
  const look = elements => elements.map(({ version, versionNonce, updated, ...rest }) => rest);
  say(styleOps(now(), ['a'], { strokeColor: '#e03131' }), 'color');
  const colored = structuredClone(now().elements);
  for (let i = 0; i < 40; i++) say(moveOps(now(), ['a'], 1, i % 3), 'held');
  const moved = structuredClone(now().elements);
  source.undo();
  assert.deepEqual(look(now().elements), look(colored));
  source.redo();
  assert.deepEqual(look(now().elements), look(moved));
  source.undo();
  source.undo();
  assert.deepEqual(look(now().elements), look(start));

  for (let i = 0; i < 6; i++) {
    say(moveOps(now(), ['a'], 5, 0), 'again');
    if (i === 2) reader(source, { kind: 'agent', id: 'ada', label: 'Ada' }).apply([{ op: 'update', id: 'b', set: { strokeColor: '#1971c2' } }], { mode: 'direct' });
  }
  say(deleteOps(now(), ['a']), 'again');
  source.undo();
  const stand = () => [...['a', 'b'].map(id => now().elements.find(element => element.id === id)).map(({ x, strokeColor }) => [x, strokeColor]), source.getState().canUndo];
  assert.deepEqual(stand(), [[15, '#1e1e1e'], [300, '#1971c2'], true], 'what came before the agent is a step of its own');
  source.undo();
  assert.deepEqual(stand(), [[0, '#1e1e1e'], [300, '#1971c2'], false]);
  await source.close({ force: true });
});
