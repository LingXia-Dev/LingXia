// My shapes, kept on the device for every board.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { alive, broad, device, fileOf, middleOf, open, seeded, tap } from '../testing/board.mjs';
import { shapeLibrary } from '../source/index.ts';
import { shape } from '../testing/make.mjs';

const settled = () => new Promise(resolve => setTimeout(resolve, 30));
const there = (screen, id) => screen.queryAll(node => node.testId === id).length > 0;
const cells = screen => screen.queryAll(node => /^board-my-shapes-shape-/.test(node.testId ?? '')).map(node => node.props.ariaLabel);
const click = async (screen, id) => {
  screen.press(screen.getByTestId(id));
  await screen.settle();
  await settled();
  await screen.settle();
};
const boards = async storage => ({ from: await seeded({ storage, load: async () => ({ text: fileOf([shape('a', 'rectangle', 0, 0, 120, 70), shape('b', 'ellipse', 200, 0, 120, 70)]), version: '1' }) }), to: await seeded({ key: 'other', storage, load: async () => ({ text: fileOf([]), version: '1' }) }) });
const withLx = async (lx, run) => {
  const was = globalThis.lx;
  globalThis.lx = { ...was, ...lx };
  try {
    await run();
  } finally {
    globalThis.lx = was;
  }
};

const library = (...names) => JSON.stringify({ type: 'excalidrawlib', version: 2, libraryItems: names.map(name => ({ name, elements: name ? [shape('x', 'rectangle', 0, 0, 90, 60)] : [] })) });

test('an app can seed, watch and back up My shapes', async () => {
  const storage = device();
  const shelf = shapeLibrary(storage);
  let changes = 0;
  const stop = shelf.subscribe(() => changes++);
  for (const bad of ['torn', '{}', '{"type":"excalidrawlib"}']) await assert.rejects(shelf.add(bad), /excalidrawlib/);
  assert.equal(storage.kept.size, 0);
  const { from } = await boards(storage);
  const screen = await open(from, broad);
  await click(screen, 'board-tool-my-shapes');
  assert.deepEqual(await shelf.add(library('Door', '')), { added: 1, skipped: 1 });
  await settled();
  await screen.settle();
  assert.deepEqual(cells(screen), ['Door']);
  const copy = shapeLibrary(device());
  const backup = await shelf.file();
  assert.ok(JSON.parse(backup).libraryItems[0].id);
  assert.deepEqual(await copy.add(backup), { added: 1, skipped: 0 });
  assert.deepEqual(await shelf.add(backup), { added: 0, skipped: 0 });
  assert.equal(changes, 1);
  assert.equal(JSON.parse(await copy.file()).libraryItems[0].name, 'Door');
  await click(screen, 'board-my-shapes-tidy');
  await click(screen, 'board-my-shapes-shape-1');
  assert.equal(changes, 2);
  stop();
  await shelf.add(await copy.file());
  assert.equal(changes, 2);
  from.close();
});

test('a file id identifies a shape without choosing a record on the device', async () => {
  const storage = device();
  const shapes = shapeLibrary(storage);
  const id = '../boards/plan';
  const key = `huaping:shape:${id}`;
  await storage.set(key, 'unrelated');
  const item = name => ({ id, ...JSON.parse(library(name)).libraryItems[0] });
  const file = JSON.stringify({ type: 'excalidrawlib', libraryItems: [item('Door'), item('Window'), { id, elements: [] }, null] });
  assert.deepEqual(await shapes.add(file), { added: 2, skipped: 2 });
  const backup = await shapes.file();
  assert.deepEqual(await shapes.add(backup), { added: 0, skipped: 0 });
  assert.deepEqual(JSON.parse(backup).libraryItems.map(({ id, name }) => [id, name]), [[id, 'Door'], [`${id}-2`, 'Window']], 'two of one id are both kept');
  assert.equal(await storage.get(key), 'unrelated');
});

test('My shapes counts items that do not fit but leaves known ids out of both counts', async () => {
  const shapes = shapeLibrary(device());
  const [entry] = JSON.parse(library('Door')).libraryItems;
  const large = { ...entry, id: 'wall', elements: [{ ...entry.elements[0], customData: { notes: 'x'.repeat(400_000) } }] };
  const file = JSON.stringify({ type: 'excalidrawlib', libraryItems: [large, { ...entry, id: 'door' }] });
  assert.deepEqual(await shapes.add(file), { added: 1, skipped: 1 });
  assert.deepEqual(await shapes.add(file), { added: 0, skipped: 1 });
});

test('a backup brings back a shape whose record is gone', async () => {
  const storage = device();
  const shapes = shapeLibrary(storage);
  await shapes.add(library('Door', 'Window'));
  const backup = await shapes.file();
  const [{ slot }] = await storage.get('huaping:shapes');
  await storage.delete(`huaping:shape:${slot}`);
  assert.deepEqual(await shapes.add(backup), { added: 1, skipped: 0 });
  assert.deepEqual(JSON.parse(await shapes.file()).libraryItems.map(each => each.name).sort(), ['Door', 'Window']);
  assert.equal((await storage.get('huaping:shapes')).length, 2);
});

test('My shapes that are full take back the one that was lost, and no more', async () => {
  const storage = device();
  const shapes = shapeLibrary(storage);
  await shapes.add(library(...Array.from({ length: 200 }, (_, i) => `Shape ${i}`)));
  const backup = await shapes.file();
  assert.equal(JSON.parse(backup).libraryItems.length, 200);
  const [, { slot }] = await storage.get('huaping:shapes');
  await storage.set(`huaping:shape:${slot}`, 'damaged');
  assert.deepEqual(await shapes.add(library('One more')), { added: 0, skipped: 1 });
  assert.deepEqual(await shapes.add(backup), { added: 1, skipped: 0 });
  assert.equal(JSON.parse(await shapes.file()).libraryItems.length, 200);
  assert.equal(await storage.get(`huaping:shape:${slot}`), null, 'the damaged one is not left behind');
});

test('two handles to one store keep both additions even after reading an empty list', async () => {
  const storage = device();
  const [a, b] = [shapeLibrary(storage), shapeLibrary({ ...storage })];
  await Promise.all([a.file(), b.file()]);
  await Promise.all([a.add(library('Door')), b.add(library('Window'))]);
  for (const shelf of [a, b]) assert.deepEqual(JSON.parse(await shelf.file()).libraryItems.map(each => each.name).sort(), ['Door', 'Window']);
});

test('a storage that does not answer is reported, and what was added late is still kept', async () => {
  const storage = device();
  let answer;
  const stuck = new Promise(resolve => (answer = resolve));
  const { timeout } = AbortSignal;
  AbortSignal.timeout = () => timeout.call(AbortSignal, 20);
  // The timers of signals alone do not keep the process going.
  const going = setInterval(() => {}, 1_000);
  try {
    const shelf = shapeLibrary({ ...storage, get: async key => { await stuck; return storage.get(key); } });
    await assert.rejects(shelf.add(library('Door')), /does not answer/);
  } finally {
    AbortSignal.timeout = timeout;
    clearInterval(going);
    answer();
  }
  const after = shapeLibrary(storage);
  await after.add(library('Window'));
  assert.deepEqual(JSON.parse(await after.file()).libraryItems.map(each => each.name), ['Window', 'Door']);
});

test('a board without storage keeps My shapes while open', async () => {
  const { from, to } = await boards();
  const screen = await open(from, broad);
  tap(screen, middleOf(screen, 'a'));
  await screen.settle();
  await click(screen, 'board-tool-my-shapes');
  await click(screen, 'board-my-shapes-keep');
  assert.deepEqual(cells(screen), ['Shape 1']);
  const other = await open(to, broad);
  await click(other, 'board-tool-my-shapes');
  assert.deepEqual(cells(other), []);
  from.close();
  to.close();
});

test('what is kept on one board is drawn on another, and removing it can be undone', async () => {
  const storage = device();
  const { from, to } = await boards(storage);
  const screen = await open(from, broad);
  tap(screen, middleOf(screen, 'a'));
  await screen.settle();
  await click(screen, 'board-tool-my-shapes');
  await click(screen, 'board-my-shapes-keep');
  assert.deepEqual(cells(screen), ['Shape 1']);
  const other = await open(to, broad);
  await click(other, 'board-tool-my-shapes');
  await click(other, 'board-my-shapes-shape-1');
  const [made, ...rest] = alive(to);
  assert.deepEqual([made.type, made.width, rest.length], ['rectangle', 120, 0]);
  assert.notEqual(made.id, 'a');
  await click(other, 'board-tool-my-shapes');
  await click(other, 'board-my-shapes-tidy');
  assert.deepEqual(cells(other), ['Remove Shape 1']);
  await click(other, 'board-my-shapes-shape-1');
  await screen.settle();
  assert.deepEqual([cells(other), cells(screen)], [[], []], 'both boards show it');
  await click(other, 'board-my-shapes-restore');
  await screen.settle();
  assert.deepEqual(cells(screen), ['Shape 1']);
  from.close();
  to.close();
});

test('a library file of another app is taken in, of either version, and what is kept goes out as one', async () => {
  const { from } = await boards(device());
  const [box, ring] = [shape('x', 'rectangle', 500, 500, 90, 60), shape('y', 'ellipse', 0, 0, 80, 80)];
  const files = {
    'lx://temp/new.excalidrawlib': { type: 'excalidrawlib', version: 2, libraryItems: [{ id: '1', status: 'published', created: 1, name: 'Server', elements: [box, ring] }, { id: '2', elements: 'none' }] },
    'lx://temp/old.excalidrawlib': { type: 'excalidrawlib', version: 1, library: [[ring]] },
  };
  const written = [];
  let pick = 'lx://temp/new.excalidrawlib';
  await withLx({
    fs: { file: path => ({ text: async () => JSON.stringify(files[path]) }), write: async (path, text) => void written.push(text) },
    pick: { file: async () => ({ status: 'ok', file: { path: pick, name: 'shapes.excalidrawlib' } }), saveFile: async () => ({ status: 'ok' }) },
  }, async () => {
    const screen = await open(from, broad);
    await click(screen, 'board-tool-my-shapes');
    await click(screen, 'board-my-shapes-open');
    assert.deepEqual(cells(screen), ['Server']);
    assert.ok(there(screen, 'board-problem'), 'and says that one could not be read');
    await click(screen, 'board-my-shapes-open');
    assert.deepEqual(cells(screen), ['Server']);
    pick = 'lx://temp/old.excalidrawlib';
    await click(screen, 'board-my-shapes-open');
    assert.deepEqual(cells(screen), ['Shape 1', 'Server']);
    await click(screen, 'board-my-shapes-save');
    const { type, version, libraryItems } = JSON.parse(written[0]);
    assert.equal(libraryItems[1].id, '1');
    assert.deepEqual([type, version, libraryItems.map(({ elements }) => elements.length)], ['excalidrawlib', 2, [1, 2]]);
  });
  from.close();
});

test('shapes that cannot be read now are neither shown nor written over', async () => {
  const storage = device();
  await storage.set('huaping:shapes', [{ id: 'one', slot: 'good' }, { id: 'two', slot: 'torn' }]);
  await storage.set('huaping:shape:good', { elements: [shape('x', 'rectangle', 0, 0, 90, 60)] });
  await storage.set('huaping:shape:torn', { elements: 'later' });
  const { from } = await boards(storage);
  const screen = await open(from, broad);
  tap(screen, middleOf(screen, 'b'));
  await screen.settle();
  await click(screen, 'board-tool-my-shapes');
  await click(screen, 'board-my-shapes-keep');
  assert.equal(cells(screen).length, 2);
  assert.ok((await storage.get('huaping:shapes')).some(entry => entry.slot === 'torn'));
  from.close();

  const failing = { ...device(), get: async key => { if (key === 'huaping:shapes') throw new Error('busy'); return null; } };
  const wrote = [];
  failing.set = async key => void wrote.push(key);
  const { from: again } = await boards(failing);
  const other = await open(again, broad);
  tap(other, middleOf(other, 'b'));
  await other.settle();
  await click(other, 'board-tool-my-shapes');
  await click(other, 'board-my-shapes-keep');
  assert.ok(there(other, 'board-problem'));
  assert.ok(!wrote.includes('huaping:shapes'), 'a list that could not be read is not begun anew');
  again.close();
});
