// What a person drew is never lost: not by a store that fails, is slow or full, not by a second window, a close or a crash.
import { after, before, describe, it } from 'node:test';
import assert from 'node:assert/strict';
import { parseDrawing, serializeDrawing, sketch } from '../schema/index.ts';
import { answerConflict, answerDraft, channel, reader, suggestionsOf, waitingOf } from '../testing/make.mjs';
import { draftKeyOf } from './draft.ts';
import { createHuapingSources, deviceSourceOptions } from './index.ts';
import { shelfOf } from './keep.ts';
import { lostIn, watchOver } from './whole.ts';

const real = { timeout: AbortSignal.timeout, now: Date.now, random: Math.random, error: console.error };
/** Time that passes when the test says so. */
let now = 1_000_000;
let timers = [];
const at = (ms, run) => timers.push({ when: now + ms, run });
const settle = () => new Promise(resolve => setImmediate(resolve));
async function pass(ms) {
  const end = now + ms;
  await settle();
  for (;;) {
    const next = timers.filter(({ when }) => when <= end).sort((a, b) => a.when - b.when)[0];
    if (!next) break;
    timers.splice(timers.indexOf(next), 1);
    now = Math.max(now, next.when);
    next.run();
    await settle();
  }
  now = end;
}
/** What comes of a call, with as much time as it takes. */
async function through(call) {
  let isDone = false;
  void call.then(() => (isDone = true), () => (isDone = true));
  for (let i = 0; !isDone; i++) await (i < 20 ? settle() : pass(10));
  return call;
}
/** Numbers in a fixed order for a seed. */
const dice = seed => () => {
  seed = (seed + 0x6d2b79f5) | 0;
  let t = Math.imul(seed ^ (seed >>> 15), 1 | seed);
  t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
  return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
};

before(() => {
  AbortSignal.timeout = ms => {
    const controller = new AbortController();
    at(ms, () => controller.abort());
    return controller.signal;
  };
  Date.now = () => now;
  console.error = () => {};
});
after(() => {
  AbortSignal.timeout = real.timeout;
  Date.now = real.now;
  Math.random = real.random;
  console.error = real.error;
});

const KEY = 'board';
const pictureOf = (id, length = 60) => ({ id, mimeType: 'image/png', width: 1, height: 1, dataUrl: `data:image/png;base64,${id}${'A'.repeat(length)}` });
/** Each has a place of its own: what would lie right on something else is refused, and waits. */
const placeOf = id => (Number(/\d+/.exec(id)?.[0] ?? 0) + (/^\D+/.exec(id)?.[0].charCodeAt(0) ?? 0) * 1_000) * 200;
const add = (source, id) => assert.deepEqual(source.edit(plan => plan.text(id, id, [placeOf(id), 100]), { by: 'person' }).problems, []);
const addPicture = (source, id) => assert.deepEqual(source.edit(plan => plan.image(id, pictureOf(`p-${id}`), [placeOf(id), 0, 90, 90]), { by: 'person' }).problems, []);
const idsIn = ({ elements }) => elements.map(({ id }) => id);
const ids = source => idsIn(source.getState().drawing);
const AGENT = { kind: 'agent', id: 'app/ada', label: 'Ada' };
const suggest = (source, id, hasPicture) => reader(source, AGENT).apply(hasPicture
  ? [{ op: 'add-files', files: { [`p-${id}`]: { id: `p-${id}`, mimeType: 'image/png', dataURL: pictureOf(`p-${id}`).dataUrl, created: 1 } } }, { op: 'add', elements: [{ id, type: 'image', x: placeOf(id), y: 0, width: 90, height: 90, fileId: `p-${id}`, status: 'saved', scale: [1, 1], crop: null }] }]
  : [{ op: 'add', elements: [{ id, type: 'rectangle', x: placeOf(id), y: 0, width: 90, height: 90 }] }]);
const suggested = source => suggestionsOf(source).flatMap(({ ops }) => ops.flatMap(op => (op.op === 'add' ? op.elements.map(element => ({ id: element.id, isPicture: element.type === 'image', hasPicture: !element.fileId || ops.some(({ files }) => files?.[element.fileId]) })) : [])));
const isWhole = ({ elements, files }) => elements.every(element => element.type !== 'image' || files[element.fileId]);

/** Calls of a Logic that may crash: from then on none of them does or answers anything. */
const throughWhile = (isAlive, call) => async (...args) => {
  const check = () => { if (!isAlive()) throw new Error('crashed'); };
  check();
  const answer = await call(...args);
  check();
  return answer;
};

/** Storage whose calls a test can make fail, wait or run out of room. */
function device() {
  const map = new Map();
  const mode = { fails: () => false, slow: 0 };
  const call = async (what, key, value) => {
    if (mode.slow) await new Promise(resolve => at(mode.slow, resolve));
    if (mode.fails(what, key, value)) throw new Error(`${what} failed`);
    if (what === 'get') return structuredClone(map.get(key));
    if (what === 'set') map.set(key, structuredClone(value));
    else map.delete(key);
  };
  // Each window has a handle of its own to the one store.
  const handle = (isAlive = () => true) => {
    const through = throughWhile(isAlive, call);
    return { get: key => through('get', key), set: (key, value) => through('set', key, value), delete: key => through('delete', key) };
  };
  return { map, mode, handle };
}
function server(text = '') {
  const file = { text, version: '1' };
  const mode = { fails: false, slow: 0, forgets: false };
  const wait = async () => {
    if (mode.slow) await new Promise(resolve => at(mode.slow, resolve));
    if (mode.fails) throw new Error('offline');
  };
  return {
    file, mode,
    async load() { await wait(); return { ...file }; },
    async save({ text, baseVersion }) {
      await wait();
      if (baseVersion !== file.version) return { status: 'conflict', remoteText: file.text, remoteVersion: file.version };
      Object.assign(file, { text, version: String(Number(file.version) + 1) });
      if (mode.forgets) throw new Error('the answer was lost');
      return { status: 'saved', version: file.version };
    },
  };
}
const windowOn = (storage, { load, save }, more = {}) => createHuapingSources(() => ({ storage, load, save, ...more }));

describe('a draft', () => {
  it('that cannot be read once is read again', async () => {
    const [disk, store] = [device(), server()];
    const first = await windowOn(disk.handle(), store).open(KEY);
    add(first, 'precious');
    await first.close();
    let left = 2;
    disk.mode.fails = (what, key) => what === 'get' && key === draftKeyOf(KEY) && left-- > 0;
    const opening = windowOn(disk.handle(), store).open(KEY);
    await pass(1_000);
    assert.deepEqual(ids(await opening), ['precious']);
  });

  for (const [what, spoil, mend] of [
    ['cannot be read', disk => { disk.mode.fails = (call, key) => call === 'get' && key === draftKeyOf(KEY); }, disk => { disk.mode.fails = () => false; }],
    ['is no drawing', disk => { const was = disk.map.get(draftKeyOf(KEY)); disk.was = was; disk.map.set(draftKeyOf(KEY), { ...was, drawing: { type: 'later' } }); }, disk => disk.map.set(draftKeyOf(KEY), disk.was)],
  ])
    it(`that ${what} is told and stays, whatever is drawn and saved, until it is brought back or discarded`, async () => {
      const [disk, store] = [device(), server()];
      const first = await windowOn(disk.handle(), store).open(KEY);
      add(first, 'precious');
      await first.close();
      spoil(disk);
      const kept = structuredClone(disk.map.get(draftKeyOf(KEY)));
      const board = windowOn(disk.handle(), store);
      const opening = board.open(KEY);
      await pass(1_000);
      const source = await opening;
      const page = channel();
      source.serve({ role: 'editor' }, page);
      const { unreadDraftId: id } = page.last('state').state;
      assert.deepEqual([source.getState().waiting, source.getState().draftError.doing, source.getState().unsaved], [[{ kind: 'unread-draft', id, reason: 'unreadable' }], 'reading', 'on-device']);
      add(source, 'later');
      await pass(5_000);
      assert.equal(source.getState().unsaved, 'in-memory', 'what is drawn now is not kept, and that is said');
      assert.equal((await source.close()).status, 'failed');
      page.say({ t: 'answer-unread-draft', id, answer: 'bring-back' });
      await pass(0);
      assert.equal(page.last('problem').problem.code, 'UNSAVED');
      await through(source.save());
      await pass(0);
      assert.deepEqual(disk.map.get(draftKeyOf(KEY)), kept);
      mend(disk);
      page.say({ t: 'answer-unread-draft', id, answer: 'bring-back' });
      await pass(0);
      assert.deepEqual([ids(source), waitingOf(source, 'unread-draft')[0]], [['precious'], undefined]);
      assert.equal((await through(source.save())).status, 'conflict', 'and what was saved since is not written over');
      await pass(0);
      // The other answer.
      spoil(disk);
      const again = windowOn(disk.handle(), store).open(KEY);
      await pass(1_000);
      await through(answerDraft(await again, 'discard'));
      assert.deepEqual((await again).getState().waiting, []);
      assert.equal(disk.map.has(draftKeyOf(KEY)), false);
    });

  it('comes back by itself once it can be read, if nothing was drawn meanwhile', async () => {
    const [disk, store] = [device(), server()];
    const first = await windowOn(disk.handle(), store).open(KEY);
    add(first, 'precious');
    await first.close();
    disk.mode.fails = what => what === 'get';
    const opening = windowOn(disk.handle(), store).open(KEY);
    await pass(1_000);
    disk.mode.fails = () => false;
    await pass(5_000);
    assert.deepEqual(ids(await opening), ['precious']);
  });

  it('that turns out not to be there leaves its place to what was suggested meanwhile', async () => {
    const [disk, store] = [device(), server()];
    disk.mode.fails = what => what === 'get';
    const opening = windowOn(disk.handle(), store).open(KEY);
    await pass(1_000);
    const source = await opening;
    suggest(source, 'wish');
    await pass(100);
    disk.mode.fails = () => false;
    await pass(20_000);
    assert.equal(source.getState().unsaved, 'on-device');
    const again = await windowOn(disk.handle(), store).open(KEY);
    assert.deepEqual(suggested(again).map(({ id }) => id), ['wish']);
  });

  it('that was to be taken off stays when a suggestion went into it before its turn came', async () => {
    const [disk, store] = [device(), server()];
    const source = await windowOn(disk.handle(), store).open(KEY);
    add(source, 'first');
    await pass(1_000);
    disk.mode.slow = 300;
    await through(source.save());
    add(source, 'second');
    const closing = source.close();
    void source.save();
    await settle();
    suggest(source, 'wish');
    await pass(20_000);
    assert.equal((await closing).status, 'closed');
    disk.mode.slow = 0;
    const again = await windowOn(disk.handle(), store).open(KEY);
    assert.deepEqual([ids(again), suggested(again).map(({ id }) => id)], [['first', 'second'], ['wish']]);
  });

  it('of a drawing that can only be read now waits until it can be drawn on again', async () => {
    const [disk, store] = [device(), server()];
    const first = await windowOn(disk.handle(), store).open(KEY);
    add(first, 'precious');
    await first.close();
    let readOnly = true;
    const source = await windowOn(disk.handle(), { ...store, load: async () => ({ ...store.file, readOnly }) }).open(KEY);
    assert.deepEqual([ids(source), waitingOf(source, 'unread-draft')[0].reason, source.getState().draftError], [[], 'read-only', undefined]);
    readOnly = false;
    await through(source.refresh());
    await pass(100);
    assert.deepEqual(ids(source), ['precious']);
  });

  it('without a picture that did not fit takes it from the stored drawing, and is no reason to close', async () => {
    const [disk, store] = [device(), server(serializeDrawing(sketch().image('i', pictureOf('photo'), [0, 0, 90, 90]).drawing()))];
    const source = await windowOn(disk.handle(), store).open(KEY);
    disk.mode.fails = (what, key) => what === 'set' && key.startsWith('huaping:picture:');
    add(source, 'note');
    assert.equal((await source.close()).status, 'failed');
    // A crash.
    disk.mode.fails = () => false;
    const again = await windowOn(disk.handle(), store).open(KEY);
    assert.deepEqual([ids(again), again.getState().problems], [['i', 'note'], []]);
    assert.equal((await through(again.save())).status, 'saved');
    assert.ok(isWhole(JSON.parse(store.file.text)));
  });

  it('is not taken off by a save of the session before it, and goes on from what that saved', async () => {
    const [disk, store] = [device(), server()];
    const board = windowOn(disk.handle(), store);
    const first = await board.open(KEY);
    add(first, 'first');
    store.mode.slow = 100;
    const pending = first.save();
    await first.close();
    store.mode.slow = 0;
    const second = await board.open(KEY);
    add(second, 'second');
    await pass(90);
    const closing = second.close();
    await pass(100);
    assert.equal((await pending).status, 'saved');
    await closing;
    const last = await windowOn(disk.handle(), store).open(KEY);
    assert.deepEqual(ids(last), ['first', 'second']);
    const third = await board.open(KEY);
    assert.deepEqual(ids(third), ['first', 'second']);
  });

  it('that was kept though the device said it was not stays when its editor is made to close', async () => {
    const [disk, store] = [device(), server()];
    const source = await windowOn(disk.handle(), store).open(KEY);
    add(source, 'saved');
    await pass(1_000);
    disk.mode.fails = call => call === 'delete';
    await through(source.save());
    await pass(1_000);
    disk.mode.fails = (call, key, value) => {
      if (call !== 'set' || key !== draftKeyOf(KEY)) return false;
      disk.map.set(key, structuredClone(value));
      return true;
    };
    store.mode.fails = true;
    add(source, 'precious');
    await pass(1_000);
    assert.equal((await source.close()).status, 'failed');
    await source.close({ force: true });
    disk.mode.fails = () => false;
    store.mode.fails = false;
    assert.deepEqual(ids(await windowOn(disk.handle(), store).open(KEY)), ['saved', 'precious']);
  });

  it('of another window is neither written over nor taken off, and what cannot be kept is said', async () => {
    const [disk, store] = [device(), server()];
    const [one, two] = await Promise.all([windowOn(disk.handle(), store).open(KEY), windowOn(disk.handle(), store).open(KEY)]);
    add(one, 'one');
    await pass(1_000);
    add(two, 'two');
    await pass(1_000);
    assert.match(two.getState().draftError.error, /another window/);
    await through(two.save());
    const later = await windowOn(disk.handle(), store).open(KEY);
    assert.deepEqual(ids(later), ['one']);
  });
});

it('a drawing that could not be removed goes on, on every page and with all that is unsaved', async () => {
  const store = server();
  const removal = Promise.withResolvers();
  const board = windowOn(undefined, store, { remove: () => removal.promise });
  const source = await board.open(KEY);
  const page = channel();
  source.serve({ role: 'editor' }, page);
  add(source, 'precious');
  const removing = board.remove(KEY);
  await settle();
  // A save would bring back what is being removed.
  const saving = source.save();
  await settle();
  assert.equal(store.file.text, '');
  removal.reject(new Error('offline'));
  assert.deepEqual(await removing, { status: 'failed', error: 'offline' });
  assert.equal((await saving).status, 'saved');
  add(source, 'later');
  assert.deepEqual([await board.open(KEY), page.sent.at(-1).t, ids(source)], [source, 'state', ['precious', 'later']]);
});

for (const [what, breaks] of [
  ['the first of two pictures is taken off, not the second', () => { let gone = 0; return (call, key) => call === 'delete' && key.startsWith('huaping:picture:') && ++gone === 2; }],
  ['what is left cannot be listed', () => (call, key) => call === 'set' && key.startsWith('huaping:pictures:')],
])
  it(`a picture brought back is in the store again, although taking it off broke down: ${what}`, async () => {
    const disk = device();
    const open = () => createHuapingSources(() => ({ ...deviceSourceOptions(disk.handle(), 'device'), saveMode: 'manual' })).open(KEY);
    const one = await open();
    addPicture(one, 'a');
    addPicture(one, 'b');
    await through(one.save());
    const two = await open();
    disk.mode.fails = breaks();
    two.edit(plan => plan.remove(['a', 'b']), { by: 'person' });
    assert.equal((await through(two.save())).status, 'saved');
    disk.mode.fails = () => false;
    // The other window still has them, and answers for its own version.
    add(one, 'note');
    assert.equal((await through(one.save())).status, 'conflict');
    assert.equal((await through(answerConflict(one, 'mine'))).status, 'settled');
    assert.ok(isWhole((await open()).getState().drawing));
    await through(two.refresh());
    await through(answerConflict(two, 'mine'));
    two.undo();
    await through(two.save());
    assert.ok(isWhole((await open()).getState().drawing));
  });

for (const who of ['this window', 'another'])
  it(`a picture that is listed and never came to be stored is written by the next save of ${who}`, async () => {
    const disk = device();
    const open = () => createHuapingSources(() => ({ ...deviceSourceOptions(disk.handle(), 'device'), saveMode: 'manual' })).open(KEY);
    const one = await open();
    addPicture(one, 'a');
    addPicture(one, 'other');
    await through(one.save());
    const two = who === 'another' ? await open() : one;
    two.edit(plan => plan.remove('a'), { by: 'person' });
    await through(two.save());
    two.undo();
    disk.mode.fails = (call, key) => call === 'set' && key.startsWith('huaping:picture:');
    assert.equal((await through(two.save())).status, 'failed');
    disk.mode.fails = () => false;
    if (who === 'another') add(one, 'note');
    await through(one.save());
    await through(answerConflict(one, 'mine'));
    assert.ok(isWhole((await open()).getState().drawing));
  });

it('a save that would change what nobody changed is not made', async () => {
  const store = server(serializeDrawing(sketch().shape('box', 'rectangle', [0, 0, 90, 90]).drawing()));
  const source = await windowOn(undefined, store).open(KEY);
  add(source, 'note');
  const { text } = store.file;
  const { drawing } = source.getState();
  // As a fault of this package would.
  const box = drawing.elements.findIndex(({ id }) => id === 'box');
  drawing.elements[box] = { ...drawing.elements[box], backgroundColor: '#000000' };
  assert.deepEqual([await through(source.save()), store.file.text, source.getState().saveStatus], [{ status: 'refused', reason: 'not-whole' }, text, 'failed']);
  await source.close({ force: true });
});

it('one that is deleted and another under its id are two, in a file and in one change', async () => {
  const box = { id: 'box', type: 'rectangle', x: 0, y: 0, width: 90, height: 60 };
  const store = server(JSON.stringify({ type: 'excalidraw', version: 2, elements: [{ ...box, isDeleted: true }, { ...box, x: 200 }, { ...box, id: 'one', link: 'https://example.com', customData: { by: 'Ada' } }] }));
  const source = await windowOn(undefined, store).open(KEY);
  const inFile = () => JSON.parse(store.file.text).elements.filter(({ isDeleted }) => !isDeleted).map(({ type, x }) => [type, x]);
  add(source, 'note');
  assert.equal((await through(source.save())).status, 'saved');
  assert.deepEqual(inFile().slice(0, 2), [['rectangle', 200], ['rectangle', 0]]);
  source.apply([{ op: 'delete', ids: ['one'] }, { op: 'add', elements: sketch().shape('one', 'ellipse', [7, 0, 80, 80]).drawing().elements }], { by: 'person' });
  assert.equal((await through(source.save())).status, 'saved');
  assert.ok(inFile().some(([type, x]) => type === 'ellipse' && x === 7));
  await source.close({ force: true });
});

describe('what was sent and never answered', () => {
  const erase = (source, id) => source.edit(plan => plan.remove(id), { by: 'person' });

  it('is no conflict, and does not take what was undone since: left and opened again before the save lands', async () => {
    for (const visits of [1, 2]) {
      const [disk, store] = [device(), server(serializeDrawing(sketch().text('precious', 'Precious', [0, 0]).drawing()))];
      const board = windowOn(disk.handle(), store);
      const first = await board.open(KEY);
      erase(first, 'precious');
      store.mode.slow = 100;
      void first.save();
      await pass(10);
      store.mode.slow = 0;
      first.undo();
      await first.close();
      // One that is only passing through hands on what is under way.
      if (visits > 1) await (await board.open(KEY)).close();
      const again = await board.open(KEY);
      await pass(200);
      assert.deepEqual([ids(again), again.getState().saveStatus], [['precious'], 'dirty']);
      assert.equal((await through(again.save())).status, 'saved');
      assert.deepEqual(idsIn(parseDrawing(store.file.text).drawing), ['precious']);
    }
  });

  it('does not keep a drawing open whose save lands while it is closed', async () => {
    const [disk, store] = [device(), server()];
    let land;
    const board = windowOn(disk.handle(), { load: store.load, save: async request => { await new Promise(resolve => { land = resolve; }); return store.save(request); } });
    const first = await board.open(KEY);
    add(first, 'one');
    void first.save();
    await pass(0);
    first.undo();
    const closing = first.close();
    land();
    assert.equal((await closing).status, 'closed');
    const again = await board.open(KEY);
    assert.deepEqual([ids(again), again.getState().saveStatus], [[], 'dirty']);
  });

  for (const visits of [1, 2]) it(`is shown once it is stored, where the draft of it cannot be read: opened ${visits} times meanwhile`, async () => {
    const [disk, store] = [device(), server()];
    const board = windowOn(disk.handle(), store);
    const first = await board.open(KEY);
    add(first, 'sent');
    store.mode.slow = 6_000;
    void first.save();
    await pass(10);
    store.mode.slow = 0;
    await first.close();
    disk.mode.fails = (what, key) => what === 'get' && key === draftKeyOf(KEY);
    let again;
    for (let i = 0; i < visits; i++) {
      await again?.close();
      const opening = board.open(KEY);
      await pass(1_000);
      again = await opening;
    }
    assert.deepEqual(ids(again), []);
    await pass(6_000);
    assert.deepEqual([ids(again), again.getState().saveStatus], [['sent'], 'saved']);
  });

  for (const [how, look] of [['a save', source => source.save()], ['a look at the store', source => source.refresh()]])
    it(`is not asked about when ${how} finds it, also after a crash`, async () => {
      for (const crashes of [false, true]) {
        const [disk, store] = [device(), server()];
        let source = await windowOn(disk.handle(), store).open(KEY);
        add(source, 'first');
        await pass(1_000);
        store.mode.forgets = true;
        assert.equal((await through(source.save())).status, 'failed');
        store.mode.forgets = false;
        if (crashes) source = await windowOn(disk.handle(), store).open(KEY);
        add(source, 'second');
        await look(source);
        assert.notEqual(source.getState().saveStatus, 'conflict');
        assert.equal((await through(source.save())).status, 'saved');
        assert.deepEqual(idsIn(parseDrawing(store.file.text).drawing), ['first', 'second']);
      }
    });

  it('is still known after a crash while it is on its way', async () => {
    for (const isKeptBefore of [false, true]) {
      const [disk, store] = [device(), server()];
      let isAlive = true;
      const first = await windowOn(disk.handle(() => isAlive), { load: store.load, save: throughWhile(() => isAlive, store.save) }).open(KEY);
      add(first, 'first');
      if (!isKeptBefore) await pass(1_000);
      add(first, 'second');
      if (isKeptBefore) await pass(1_000);
      store.mode.slow = 100;
      void first.save();
      await pass(10);
      isAlive = false;
      store.mode.slow = 0;
      const next = await windowOn(disk.handle(), store).open(KEY);
      await pass(200);
      add(next, 'third');
      assert.equal((await through(next.save())).status, 'saved');
      assert.deepEqual(idsIn(parseDrawing(store.file.text).drawing), ['first', 'second', 'third']);
    }
  });

  it('is asked about once something else was saved, though somebody put exactly that back', async () => {
    const store = server();
    const source = await windowOn(undefined, store).open(KEY);
    add(source, 'mine');
    store.mode.forgets = true;
    await through(source.save());
    store.mode.forgets = false;
    const { text } = store.file;
    add(source, 'more');
    assert.equal((await through(source.save())).status, 'saved');
    Object.assign(store.file, { text, version: '9' });
    add(source, 'last');
    assert.equal((await through(source.save())).status, 'conflict');
  });

  it('is asked about once somebody else went on from it', async () => {
    const [disk, store] = [device(), server()];
    const source = await windowOn(disk.handle(), store).open(KEY);
    add(source, 'mine');
    store.mode.forgets = true;
    await through(source.save());
    store.mode.forgets = false;
    const other = await windowOn(undefined, store).open(KEY);
    add(other, 'theirs');
    await through(other.save());
    add(source, 'more');
    assert.equal((await through(source.save())).status, 'conflict');
    assert.deepEqual(idsIn(parseDrawing(store.file.text).drawing), ['mine', 'theirs']);
  });
});

it('a draft written again on a full device keeps the pictures it had there', async () => {
  const disk = device();
  const open = () => createHuapingSources(() => deviceSourceOptions(disk.handle(), 'device')).open(KEY);
  const first = await open();
  suggest(first, 'idea', true);
  await first.close();
  const source = await open();
  disk.mode.fails = (what, key) => what === 'set' && key.startsWith('huaping:picture:');
  add(source, 'note');
  await through(source.save());
  suggest(source, 'more', true);
  await pass(1_000);
  assert.ok(source.getState().draftError);
  // A crash.
  disk.mode.fails = () => false;
  const again = await open();
  assert.deepEqual(suggested(again), [{ id: 'idea', isPicture: true, hasPicture: true }, { id: 'more', isPicture: true, hasPicture: false }]);
});

describe('a drawing too large for one value of the device', () => {
  const MOST = 5 * 1024 * 1024;
  const isTooLong = value => Buffer.byteLength(JSON.stringify(value) ?? '') > MOST;
  /** Letters of three and of four bytes: wherever the text is cut, none may be lost. */
  const long = (source, id, letter) => assert.deepEqual(source.edit(plan => plan.text(id, `${id}${letter.repeat(40_000)}`, [placeOf(id), 0]), { by: 'person' }).problems, []);
  const textOf = source => source.getState().drawing.elements.map(({ text }) => text);

  it('is saved, comes back whole, leaves nothing behind when it gets small or is removed', async () => {
    const disk = device();
    disk.mode.fails = (what, key, value) => what === 'set' && isTooLong(value);
    const windowOf = () => createHuapingSources(() => deviceSourceOptions(disk.handle(), 'large'));
    const source = await windowOf().open('large');
    for (let n = 0; n < 45; n++) long(source, `text${n}`, n % 2 ? '😀' : '畫');
    assert.ok(isTooLong(source.getState().drawing), 'one value does not take it');
    assert.equal((await through(source.save())).status, 'saved');
    const again = await windowOf().open('large');
    assert.deepEqual(textOf(again), textOf(source));

    // One part does not fit: what was stored before stays.
    const before = textOf(again);
    add(again, 'late');
    let left = 2;
    disk.mode.fails = (what, key) => what === 'set' && key.startsWith('huaping:picture:') && --left < 1;
    assert.equal((await through(again.save())).status, 'failed');
    disk.mode.fails = () => false;
    assert.deepEqual(textOf(await windowOf().open('large')), before);

    again.edit(plan => ids(again).filter(id => id !== 'late').forEach(id => plan.remove(id)) ?? plan, { by: 'person' });
    assert.equal((await through(again.save())).status, 'saved');
    assert.deepEqual([...disk.map.keys()].filter(key => key.startsWith('huaping:picture:')), []);
    assert.equal((await through(windowOf().remove('large'))).status, 'removed');
    assert.deepEqual([...disk.map.keys()], []);
  });

  it('is there after a crash as a draft, with what was suggested', async () => {
    const [disk, store] = [device(), server()];
    disk.mode.fails = (what, key, value) => what === 'set' && isTooLong(value);
    const source = await windowOn(disk.handle(), store).open(KEY);
    for (let n = 0; n < 45; n++) long(source, `text${n}`, '畫');
    suggest(source, 'idea', true);
    await pass(5_000);
    assert.equal(source.getState().draftError, undefined);
    const again = await windowOn(disk.handle(), store).open(KEY);
    assert.deepEqual(textOf(again), textOf(source));
    assert.deepEqual(suggested(again), [{ id: 'idea', isPicture: true, hasPicture: true }]);
  });
});

it('a picture that another window put another one in place of is written anew', async () => {
  const disk = device();
  const [one, other] = [0, 1].map(() => shelfOf(disk.handle(), 'shelf', ['a', 'b']));
  const pictured = letter => sketch().image('i', { ...pictureOf('photo'), dataUrl: `data:image/png;base64,${letter.repeat(8)}` }, [0, 0, 90, 90]).drawing();
  await one.put('a', pictured('A'), {});
  await other.remove('a');
  await other.put('b', pictured('B'), {});
  await one.put('a', sketch().text('note', 'Note', [0, 0]).drawing(), {});
  await one.put('a', pictured('A'), {});
  const shown = async at => Object.values((await shelfOf(disk.handle(), 'shelf', ['a', 'b']).get(at)).drawing.files)[0].dataURL.slice(-1);
  assert.deepEqual([await shown('a'), await shown('b')], ['A', 'B']);
});

it('a picture that could not be taken off is taken off with the next draft', async () => {
  const [disk, store] = [device(), server()];
  const board = windowOn(disk.handle(), store);
  const first = await board.open(KEY);
  addPicture(first, 'photo');
  await pass(1_000);
  let left = 2;
  disk.mode.fails = (what, key, value) => left > 0 && (what === 'set' ? value.going?.length > 0 : what === 'delete' && key.startsWith('huaping:picture:')) && left-- > 0;
  await through(first.save());
  await pass(61_000);
  assert.equal(left, 0);
  first.edit(plan => plan.remove('photo').text('note', 'Note', [0, 0]), { by: 'person' });
  await pass(1_000);
  await through(first.save());
  await first.close();
  await pass(100);
  assert.deepEqual([...disk.map.keys()], []);
});

it('a save that ends after its editor was left is known when the drawing is opened again', async () => {
  const [disk, store] = [device(), server()];
  const board = windowOn(disk.handle(), store);
  const first = await board.open(KEY);
  add(first, 'first');
  store.mode.slow = 100;
  const saving = first.save();
  add(first, 'second');
  await first.close();
  await pass(150);
  await saving;
  store.mode.slow = 0;
  const again = await board.open(KEY);
  assert.deepEqual([(await through(again.save())).status, ids(again)], ['saved', ['first', 'second']]);
});

for (const [how, isEdited, arrive] of [
  ['a save that found it', true, source => source.save()],
  ['a look at the store that found it', true, source => source.refresh()],
  ['a look at the store with nothing unsaved', false, source => source.refresh()],
])
  it(`another version brings that it can only be read, and suggestions for what is not in it are outdated: ${how}`, async () => {
    let remote = { text: serializeDrawing(sketch().shape('mine', 'rectangle', [0, 0, 100, 60]).drawing()), version: '1' };
    const source = await createHuapingSources(() => ({ load: async () => remote, save: async ({ baseVersion }) => ({ status: baseVersion === remote.version ? 'saved' : 'conflict', version: '3' }) })).open(KEY);
    const agent = reader(source, AGENT);
    agent.apply([{ op: 'update', id: 'mine', set: { x: 250 } }]);
    if (isEdited) add(source, 'note');
    remote = { text: serializeDrawing(sketch().shape('theirs', 'ellipse', [0, 0, 100, 60]).drawing()), version: '2', readOnly: true };
    await arrive(source);
    assert.equal(source.getState().saveStatus, isEdited ? 'conflict' : 'saved');
    if (isEdited) await through(answerConflict(source, 'theirs'));
    assert.deepEqual([ids(source), source.getState().readOnly, suggestionsOf(source), agent.read().reviews[0].outcome], [['theirs'], true, [], 'outdated']);
  });

it('of two windows that save on one device at the same moment one is asked', async () => {
  const disk = device();
  const open = () => createHuapingSources(() => deviceSourceOptions(disk.handle(), 'device')).open(KEY);
  const [one, two] = [await open(), await open()];
  add(one, 'one');
  add(two, 'two');
  const [a, b] = await Promise.all([one.save(), two.save()]);
  assert.deepEqual([a.status, b.status], ['saved', 'conflict']);
});

it('keeping one’s own version of a drawing brings along the pictures only the other one has', async () => {
  const disk = device();
  const store = server(serializeDrawing(sketch().image('i', pictureOf('photo'), [0, 0, 90, 90]).drawing()));
  const bare = JSON.parse(store.file.text);
  const source = await windowOn(disk.handle(), { ...store, load: async () => ({ text: JSON.stringify({ ...bare, files: {} }), version: '0' }) }).open(KEY);
  add(source, 'note');
  assert.equal((await through(source.save())).status, 'conflict');
  await through(answerConflict(source, 'mine'));
  assert.ok(isWhole(JSON.parse(store.file.text)));
});

describe('a suggestion the person has not looked at', () => {
  const files = { p: { id: 'p', mimeType: 'image/png', dataURL: 'data:image/png;base64,AAAA', created: 1 } };
  const picture = { id: 'photo', type: 'image', x: 0, y: 0, width: 90, height: 90, fileId: 'p', status: 'saved', scale: [1, 1], crop: null };
  const kinds = { device: disk => createHuapingSources(() => deviceSourceOptions(disk.handle(), 'device')), store: (disk, store) => windowOn(disk.handle(), store) };
  for (const [kind, on] of Object.entries(kinds))
    it(`waits again after a crash, pictures and note included, beside a saved drawing: ${kind}`, async () => {
      const [disk, store] = [device(), server()];
      const first = await on(disk, store).open(KEY);
      add(first, 'mine');
      await through(first.save());
      reader(first, AGENT).apply([{ op: 'add-files', files }, { op: 'add', elements: [picture] }], { note: 'The map' });
      await pass(1_000);
      const next = await on(disk, store).open(KEY);
      const [suggestion] = suggestionsOf(next);
      const { saveStatus } = next.getState();
      assert.deepEqual([suggestion.note, suggestion.origin, saveStatus, ids(next)], ['The map', AGENT, 'saved', ['mine']]);
      next.answerSuggestion(suggestion.id, 'accept');
      assert.deepEqual([ids(next), next.getState().drawing.files], [['mine', 'photo'], files]);
      await through(next.save());
      await next.close();
      assert.deepEqual((await on(disk, store).open(KEY)).getState().waiting, [], 'once');
    });

  it('is gone when the drawing is opened and nothing is left of what it was about', async () => {
    const [disk, store] = [device(), server(serializeDrawing(sketch().text('old', 'Old', [0, 0]).drawing()))];
    const first = await windowOn(disk.handle(), store).open(KEY);
    reader(first, AGENT).apply([{ op: 'update', id: 'old', set: { x: 300 } }]);
    await first.close();
    Object.assign(store.file, { text: serializeDrawing(sketch().text('new', 'New', [0, 0]).drawing()), version: '2' });
    const again = await windowOn(disk.handle(), store).open(KEY);
    assert.deepEqual(suggestionsOf(again), []);
    assert.deepEqual(again.agent(AGENT).read().reviews.map(({ outcome }) => outcome), ['outdated']);
  });

  it('and just accepted is still in the draft until what it became is saved or kept', async () => {
    const disk = device();
    const first = await kinds.device(disk).open(KEY);
    first.answerSuggestion(suggest(first, 'idea').suggestionId, 'accept');
    suggest(first, 'idea2');
    await pass(500);
    first.answerAllSuggestions('accept');
    await pass(500);
    const next = await kinds.device(disk).open(KEY);
    assert.deepEqual(ids(next), ['idea', 'idea2']);
  });

  it('stays although the draft of what was just saved could not be taken off', async () => {
    const [disk, store] = [device(), server()];
    const first = await windowOn(disk.handle(), store).open(KEY);
    add(first, 'mine');
    await pass(500);
    disk.mode.fails = what => what === 'delete';
    await through(first.save());
    await pass(500);
    suggest(first, 'idea');
    assert.equal((await first.close()).status, 'closed');
    disk.mode.fails = () => false;
    const next = await windowOn(disk.handle(), store).open(KEY);
    assert.deepEqual([ids(next), suggestionsOf(next).length], [['mine'], 1]);
  });

  it('that nothing keeps is a reason not to close, unless forced', async () => {
    const source = await createHuapingSources(() => ({})).open(KEY);
    suggest(source, 'idea');
    assert.equal((await source.close()).status, 'failed');
    assert.equal((await source.close({ force: true })).status, 'closed');
  });

  it('is not said to be edited: the drawing it is on may have changed in the store', async () => {
    const [disk, store] = [device(), server()];
    const first = await windowOn(disk.handle(), store).open(KEY);
    suggest(first, 'idea');
    await first.close();
    Object.assign(store.file, { version: '7', text: serializeDrawing(sketch().text('theirs', 'theirs', [0, 0]).drawing()) });
    const next = await windowOn(disk.handle(), store).open(KEY);
    assert.deepEqual([ids(next), next.getState().saveStatus, suggestionsOf(next).length], [['theirs'], 'saved', 1]);
  });
});

describe('saving over a file', () => {
  const file = more => ({ ...JSON.parse(serializeDrawing(sketch().shape('a', 'rectangle', [0, 0, 90, 60], { text: 'A' }).shape('b', 'rectangle', [200, 0, 90, 60]).drawing())), ...more });

  it('counts the values it cannot take and leaves each in it, through a draft and a save, until somebody changes the field', async () => {
    const start = file({ appState: { viewBackgroundColor: 5 } });
    Object.assign(start.elements[0], { strokeColor: 7, opacity: 'half' });
    const [disk, store] = [device(), server(JSON.stringify(start))];
    const first = await windowOn(disk.handle(), store).open(KEY);
    const page = channel();
    first.serve({ role: 'editor' }, page);
    assert.equal(page.last('state').state.repaired, 3);
    first.apply([{ op: 'update', id: 'a', set: { opacity: 50, x: 5 } }]);
    await first.close();
    const next = await windowOn(disk.handle(), store).open(KEY);
    await through(next.save());
    const { elements: [a], appState } = JSON.parse(store.file.text);
    assert.deepEqual([a.strokeColor, a.opacity, a.x, appState.viewBackgroundColor], [7, 50, 5, 5]);
    assert.deepEqual(next.getState().problems.map(({ code, elementId, field }) => [code, elementId, field]), [['BAD_FIELD', 'a', 'strokeColor'], ['BAD_FIELD', undefined, 'viewBackgroundColor']]);
  });

  it('has the default where a person chose it, not what could not be read there, which only an undo brings back', async () => {
    const start = file();
    start.elements[0].strokeColor = 7;
    const store = server(JSON.stringify(start));
    const source = await windowOn(undefined, store).open(KEY);
    const colorSaved = async () => {
      assert.equal((await through(source.save())).status, 'saved');
      return JSON.parse(store.file.text).elements[0].strokeColor;
    };
    const paint = strokeColor => source.apply([{ op: 'update', id: 'a', set: { strokeColor } }], { by: 'person' });
    const shown = source.getState().drawing.elements[0].strokeColor;
    paint('#e03131');
    paint(shown);
    assert.equal(await colorSaved(), shown);
    source.undo();
    source.undo();
    assert.equal(await colorSaved(), 7);
    await source.close({ force: true });
  });

  it('goes through when a repaired arrow is led anew because its shape moved', async () => {
    const odd = JSON.parse(serializeDrawing(sketch().shape('a', 'rectangle', [0, 0, 100, 60]).shape('b', 'rectangle', [250, 0, 100, 60]).arrow('joins', 'a', 'b', { elbowed: true }).drawing()));
    odd.elements.find(({ id }) => id === 'joins').fixedSegments = [{ index: 0, start: [0, 0], end: [10, 0] }];
    const store = server(JSON.stringify(odd));
    const source = await windowOn(undefined, store).open(KEY);
    source.edit(plan => plan.move('a', 0, 40), { by: 'person' });
    assert.equal((await through(source.save())).status, 'saved');
    await source.close();
  });

  it('says nothing of an arrow that is on a shape without a fixed point', async () => {
    const plain = JSON.parse(serializeDrawing(sketch().shape('a', 'rectangle', [0, 0, 100, 60]).shape('b', 'rectangle', [250, 0, 100, 60]).arrow('joins', 'a', 'b').drawing()));
    for (const end of ['startBinding', 'endBinding']) plain.elements.find(({ id }) => id === 'joins')[end].fixedPoint = null;
    const source = await windowOn(undefined, server(JSON.stringify(plain))).open(KEY);
    assert.deepEqual(source.getState().problems, []);
    await source.close();
  });

  it('goes through when a shape is deleted that a deleted label was once on', async () => {
    const start = file();
    start.elements.push({ ...start.elements.find(({ type }) => type === 'text'), id: 'old-label', containerId: 'b', isDeleted: true });
    const store = server(JSON.stringify(start));
    const source = await windowOn(undefined, store).open(KEY);
    source.apply([{ op: 'delete', ids: ['b'] }], { by: 'person' });
    assert.equal((await through(source.save())).status, 'saved');
    assert.ok(!JSON.parse(store.file.text).elements.some(({ id, isDeleted }) => id === 'b' && !isDeleted));
    await source.close({ force: true });
  });

  it('goes through for elements other apps leave without a place, with a side below zero or with odd points', async () => {
    for (const element of [
      { type: 'arrow', points: [[10, 5], [60, 25]] },
      { type: 'line', x: 100, y: 50, width: -60, height: 30 },
      { type: 'rectangle', x: 100, y: 50, width: -40 },
      { type: 'rectangle', x: 100, y: 50, width: 40, height: 40, points: null },
      { type: 'freedraw', x: 10, y: 20, points: [[0, 0], [30, 40]] },
      { type: 'text', x: 10, y: 20, text: '', originalText: 'Hidden words' },
    ]) {
      const store = server(JSON.stringify(file({ elements: [{ id: 'odd', ...element }] })));
      const source = await windowOn(undefined, store).open(KEY);
      add(source, 'note');
      const { status, error } = await through(source.save());
      assert.equal(status, 'saved', `${JSON.stringify(element)}: ${error}`);
      if (element.originalText) assert.equal(source.getState().drawing.elements[0].text, 'Hidden words');
      await source.close({ force: true });
    }
  });

  it('goes through with an id used twice, of which one cannot be read', async () => {
    const store = server(JSON.stringify({ type: 'excalidraw', version: 2, elements: [{ id: 'twice', type: 'freedraw', x: 0, y: 0, width: 10, height: 10, points: [] }, { id: 'twice', type: 'rectangle', x: 100, y: 100, width: 120, height: 60 }] }));
    const source = await windowOn(device().handle(), store).open(KEY);
    add(source, 'more');
    assert.equal((await through(source.save())).status, 'saved');
    assert.equal(JSON.parse(store.file.text).elements.length, 3);
  });

  it('is refused when something that nobody changed would not be in it', () => {
    const [read, written] = [file(), file()];
    assert.equal(lostIn(read, written), null);
    const watch = watchOver(read);
    const [a, b] = read.elements;
    watch.note([{ op: 'update', id: 'b', set: { link: null } }, { op: 'delete', ids: ['a'] }], [[a, undefined], [b, { ...b, link: null }]]);
    written.elements = written.elements.filter(({ id }) => id !== 'a').map(element => ({ ...element, ...(element.id === 'b' ? { link: null, x: 1 } : {}) }));
    assert.match(watch.lostIn(written), /"x" of "b"/);
    assert.match(watch.lostIn({ ...written, elements: written.elements.slice(1) }), /./);
    assert.match(lostIn({ ...read, more: 1 }, read), /more/);
    assert.match(lostIn({ ...read, elements: [...read.elements, 'odd'] }, read), /without an id/);
  });
});

/**
 * One life of a drawing: one window or two, each a Logic of its own, on one device or one server, with everything going
 * wrong at random. Every element and picture nobody took away has to be in what is stored, in a draft, in a copy, or among
 * what the person was told is not kept. With one window all is the person's own work: they are asked about none of it, what
 * they took off stays off, and what is called saved is what the store has.
 */
async function life(seed) {
  const random = dice(seed);
  Math.random = random;
  timers = [];
  const pick = list => list[Math.floor(random() * list.length)];
  const disk = device();
  const store = server();
  const kind = pick(['device', 'auto', 'manual']);
  const isAlone = random() < 0.4;
  const copies = [];
  const story = [kind, isAlone ? 'alone' : 'two'];
  /** What must still be somewhere: id to whether it has a picture. */
  const owed = new Map();
  /** Since when the person may count on it. */
  const drawnAt = new Map();
  const secured = new Set();
  /** What was taken off once: a draft may say so after the undo of it was lost. */
  const erased = new Set();
  const letGo = id => { owed.delete(id); };
  /** What is off for good, unless it is brought back or a crash takes that along. */
  const away = new Set();
  let calls = 0;
  /** The device could not note or read what was saved: then the store's own work looks like that of another. */
  let mayAsk = !isAlone;
  const counted = call => async (...args) => {
    calls += 1;
    try {
      return await call(...args);
    } finally {
      calls -= 1;
    }
  };

  const windowNew = () => {
    const life = { isAlive: true };
    const isAlive = () => life.isAlive;
    const guarded = call => throughWhile(isAlive, call);
    const saveAs = guarded(async ({ text }) => { copies.push(text); return { status: 'saved' }; });
    const sources = createHuapingSources(() => (kind === 'device'
      ? { ...deviceSourceOptions(disk.handle(isAlive), 'device'), saveAs }
      : { storage: disk.handle(isAlive), load: guarded(counted(store.load)), save: guarded(counted(store.save)), saveAs, saveMode: kind }));
    return { life, sources, source: null, opening: false };
  };
  const windows = isAlone ? [windowNew()] : [windowNew(), windowNew()];
  const open = async board => {
    if (board.opening || board.source) return;
    board.opening = true;
    void board.sources.open(KEY).then(source => { if (board.life.isAlive) board.source = source; }, () => {}).finally(() => { board.opening = false; });
    await pass(50);
  };
  const isAsked = ({ waiting }) => waiting.some(({ kind }) => kind === 'unread-draft');
  const isTold = state => Boolean(state.draftError || isAsked(state));
  /** Those that have said that a picture is missing. */
  const told = new WeakSet();
  /** Draws a line under what is safe by now. */
  const look = () => {
    for (const { source } of windows) {
      if (!source) continue;
      const state = source.getState();
      if (isAlone) {
        const where = `seed ${seed}\n${story.join(', ')}`;
        // They are told that something of theirs waits, and may draw on without it.
        if (isAsked(state)) mayAsk = true;
        if (!mayAsk) assert.notEqual(state.saveStatus, 'conflict', `asked about their own work: ${where}`);
        if (!mayAsk) assert.deepEqual(ids(source).filter(id => away.has(id)), [], `came back by itself: ${where}`);
        if (!mayAsk && state.saveStatus === 'saved' && !calls && kind !== 'device') assert.deepEqual(ids(source), store.file.text ? idsIn(parseDrawing(store.file.text).drawing) : [], `called saved, and is not: ${where}`);
      }
      const isMissing = element => element.type === 'image' && !state.drawing.files[element.fileId];
      if (state.problems.some(({ code }) => code === 'NO_PICTURE')) told.add(source);
      if (state.drawing.elements.some(isMissing)) assert.ok(told.has(source), `seed ${seed}: a picture is missing without a word\n${story.join(', ')}`);
      for (const element of state.drawing.elements) {
        const { id } = element;
        if (owed.has(id) && !(owed.get(id) && isMissing(element)) && (state.saveStatus === 'saved' || state.unsaved !== 'in-memory' || (!isTold(state) && now - drawnAt.get(id) > 9_000))) secured.add(id);
      }
      for (const { id, hasPicture } of suggested(source)) if (owed.has(id) && !(owed.get(id) && !hasPicture) && (state.unsaved !== 'in-memory' || (!isTold(state) && now - drawnAt.get(id) > 9_000))) secured.add(id);
    }
  };
  const elsewhere = (id, but) => windows.flatMap(({ source }) => (source && source !== but ? source.getState().drawing.elements.filter(element => element.id === id).map(({ fileId }) => ({ hasPicture: Boolean(source.getState().drawing.files[fileId]) })).concat(suggested(source).filter(each => each.id === id)) : []));

  let made = 0;
  /** The windows in which something is off. */
  const erasers = new Map();
  const takenOffIn = (id, board) => erasers.set(id, new Set([...(erasers.get(id) ?? []), windows.indexOf(board)]));
  let trouble = '';
  const steps = {
    async draw({ source }) {
      const id = `e${made++}`;
      const isPicture = random() < 0.35;
      if (isPicture) addPicture(source, id);
      else add(source, id);
      if (!ids(source).includes(id)) return;
      owed.set(id, isPicture);
      drawnAt.set(id, now);
    },
    async erase(board) {
      const { source } = board;
      const id = pick(ids(source));
      if (!id) return;
      takenOffIn(id, board);
      source.edit(plan => plan.remove(id), { by: 'person' });
      letGo(id);
      erased.add(id);
      away.add(id);
      // It may come back with undo.
      drawnAt.set(id, now);
    },
    /** Takes something off, saves without it, and wants it back. */
    async rethink(board) {
      await steps.erase(board);
      void board.source.save();
      await pass(pick([10, 300, 1_600]));
      if (board.source && board.life.isAlive) await steps.undo(board, true);
    },
    /** Leaves while a save is on its way that is not of what they see any more. */
    async leave(board) {
      const { slow } = store.mode;
      store.mode.slow = pick([0, 200, 700, 5_000]);
      await steps[pick(['draw', 'erase', 'undo'])](board);
      void board.source.save();
      store.mode.slow = slow;
      await pass(pick([0, 10, 300]));
      if (!board.source || !board.life.isAlive) return;
      await steps[pick(['undo', 'undo', 'draw', 'erase'])](board, true);
      if (random() < 0.8) await steps.close(board);
      await pass(pick([0, 10, 300]));
      if (!board.source && random() < 0.7) await open(board);
    },
    async undo(board, isBack = random() < 0.7) {
      const { source } = board;
      const [was, didWait] = [new Set(ids(source)), new Set(suggested(source).map(({ id }) => id))];
      source[isBack ? 'undo' : 'redo']();
      const { elements, files } = source.getState().drawing;
      const is = new Set(ids(source));
      // An answer taken back leaves what it was about waiting.
      const waits = suggested(source);
      for (const id of [...was, ...didWait]) if (!is.has(id) && !waits.some(each => each.id === id)) {
        letGo(id);
        if (!was.has(id)) continue;
        away.add(id);
        takenOffIn(id, board);
      }
      for (const [id, hasPicture] of [...elements.map(({ id, type, fileId }) => [id, type === 'image' && Boolean(files[fileId])]), ...waits.map(each => [each.id, each.isPicture && each.hasPicture])]) {
        if ((is.has(id) ? was : didWait).has(id)) continue;
        away.delete(id);
        // Another window, in which it was taken off, goes on without it.
        erasers.get(id)?.delete(windows.indexOf(board));
        if (erasers.get(id)?.size) continue;
        owed.set(id, hasPicture);
        drawnAt.set(id, now);
        secured.delete(id);
      }
    },
    async suggest({ source }) {
      const id = `s${made++}`;
      const isPicture = random() < 0.35;
      if (!suggest(source, id, isPicture).suggestionId) return;
      owed.set(id, isPicture);
      drawnAt.set(id, now);
    },
    async review({ source }) {
      const [one] = suggested(source);
      const isAccepted = random() < 0.6;
      const was = new Set(ids(source));
      source.answerSuggestion(suggestionsOf(source)[0]?.id ?? 'none', isAccepted ? 'accept' : 'reject');
      if (one && !isAccepted) letGo(one.id);
      // Of two windows the other may have accepted it before, and its copy goes by another name.
      for (const id of ids(source)) if (!was.has(id)) {
        away.delete(id);
        if (!owed.has(id)) letGo(id);
      }
    },
    async save({ source }) { void source.save(); },
    async refresh({ source }) { void source.refresh(); },
    async close(board) {
      const { source } = board;
      void source.close().then(({ status }) => { if (status === 'closed' && board.source === source) board.source = null; });
    },
    async crash(board) {
      look();
      for (const id of [...ids(board.source), ...suggested(board.source).map(({ id }) => id)]) {
        const mayBeErased = erased.has(id) && board.source.getState().saveStatus !== 'saved';
        if (!owed.has(id) || (secured.has(id) && !mayBeErased)) continue;
        const others = elsewhere(id, board.source);
        if (!others.length || mayBeErased) letGo(id);
        else if (!others.some(({ hasPicture }) => hasPicture)) owed.set(id, false);
      }
      away.clear();
      // What was on its way at a crash may come to be stored later.
      if (calls || isTold(board.source.getState()) || disk.mode.slow || trouble.startsWith('device')) mayAsk = true;
      board.life.isAlive = false;
      windows[windows.indexOf(board)] = windowNew();
    },
    async answer({ source }) {
      if (source.getState().saveStatus !== 'conflict') return;
      const how = pick(['mine', 'theirs', 'copy']);
      story.push(how);
      const [{ remoteDrawing }] = waitingOf(source, 'conflict');
      const [mine, theirs] = [new Set(ids(source)), new Set(idsIn(remoteDrawing))];
      if (how === 'mine') for (const id of theirs) if (!mine.has(id)) letGo(id);
      // The store may have gone on from what this window was asked about.
      const stored = kind === 'device' ? theirs : new Set(store.file.text ? idsIn(parseDrawing(store.file.text).drawing) : []);
      if (how === 'theirs') for (const id of mine) if (!theirs.has(id) || !stored.has(id)) letGo(id);
      void answerConflict(source, how);
    },
    async bringBack({ source }) { void answerDraft(source, 'bring-back'); },
    async trouble() {
      const what = pick(['device fails', 'device reads fail', 'device is full', 'device is slow', 'store fails', 'store is slow', 'answers get lost', 'fine', 'fine']);
      story.push(what);
      trouble = what;
      // It may also keep a draft that was to be taken off.
      if (what === 'device fails' || what === 'device reads fail') mayAsk = true;
      disk.mode.fails = what === 'device fails' ? () => random() < 0.5 : what === 'device reads fail' ? call => call === 'get' : what === 'device is full' ? (call, key) => call === 'set' && (key.startsWith('huaping:picture:') || random() < 0.1) : () => false;
      disk.mode.slow = what === 'device is slow' ? 300 : 0;
      store.mode.fails = what === 'store fails';
      store.mode.slow = what === 'store is slow' ? 700 : 0;
      store.mode.forgets = what === 'answers get lost';
    },
  };
  const names = ['draw', 'draw', 'draw', 'draw', 'suggest', 'suggest', 'review', 'review', 'erase', 'undo', 'rethink', 'leave', 'leave', 'save', 'refresh', 'close', 'crash', 'answer', 'answer', 'bringBack', 'trouble'];
  for (let i = 0; i < 40; i++) {
    const board = pick(windows);
    const step = pick(names);
    if (!board.source && step !== 'trouble') await open(board);
    else {
      story.push(`${step}${windows.indexOf(board)}`);
      await steps[step](board);
    }
    await pass(pick([0, 0, 10, 300, 1_600, 10_000]));
    look();
  }

  // All is well again: everybody saves, a conflict is settled with a copy, and what waits on the device is opened too.
  disk.mode.fails = () => false;
  disk.mode.slow = 0;
  Object.assign(store.mode, { fails: false, slow: 0, forgets: false });
  await pass(200_000);
  for (let round = 0; round < 6; round++)
    for (const board of windows) {
      if (!board.source) await open(board);
      await pass(5_000);
      const { source } = board;
      if (!source) continue;
      for (let i = 0; i < 4; i++) {
        // A crash may leave pictures no draft shows: the next draft takes them off.
        if (i === 1) add(source, `end${round}${windows.indexOf(board)}`);
        source.answerAllSuggestions('accept');
        await pass(1_000);
        void source.save();
        await pass(3_000);
        if (source.getState().saveStatus === 'conflict') void answerConflict(source, 'copy');
        await pass(3_000);
        void answerDraft(source, 'bring-back');
        await pass(3_000);
      }
      const { saveStatus } = source.getState();
      assert.equal(saveStatus, 'saved', `seed ${seed}: ${story.join(', ')}`);
      const closing = source.close();
      await pass(3_000);
      assert.equal((await closing).status, 'closed');
      board.source = null;
    }
  const last = kind === 'device' ? await windowNew().sources.open(KEY) : null;
  const all = [last ? serializeDrawing(last.getState().drawing) : store.file.text, ...copies].filter(Boolean).map(text => parseDrawing(text).drawing);
  for (const [id, isPicture] of owed) {
    const held = all.filter(drawing => idsIn(drawing).includes(id));
    assert.ok(held.length, `seed ${seed}: "${id}" is gone\n${story.join(', ')}`);
    if (isPicture) assert.ok(held.some(({ elements, files }) => files[elements.find(element => element.id === id).fileId]), `seed ${seed}: the picture of "${id}" is gone\n${story.join(', ')}`);
  }
  assert.deepEqual([...disk.map.keys()].filter(key => kind !== 'device' && key.startsWith('huaping:picture')), [], `seed ${seed}: a picture is left behind\n${story.join(', ')}`);
  return owed.size;
}

it('every element nobody deleted is stored, in a draft, in a copy, or was said not to be kept, whatever goes wrong', async () => {
  let kept = 0;
  for (let seed = 1; seed <= Number(process.env.LIVES ?? 300); seed++) kept += await life(seed);
  assert.ok(kept > 1_000, `${kept} elements were at stake`);
});

it('a save that never answers counts as failed, is given up and tried again', async () => {
  const store = server();
  const signals = [];
  let mute = 2;
  const sources = createHuapingSources(() => ({ saveMode: 'auto', load: () => store.load(), save: async ({ signal, ...request }) => {
    signals.push(signal);
    return mute-- > 0 ? new Promise(() => {}) : store.save(request);
  } }));
  const source = await through(sources.open(KEY));
  add(source, 'first');
  await pass(3_000);
  add(source, 'second');
  assert.deepEqual([signals.length, source.getState().saveStatus], [1, 'saving']);
  await pass(61_000);
  assert.ok(signals[0].aborted);
  assert.notEqual(source.getState().saveStatus, 'saved');
  await pass(600_000);
  assert.deepEqual([source.getState().saveStatus, signals.length, signals.at(-1).aborted], ['saved', 3, false]);
  assert.deepEqual(ids(source), ['first', 'second']);
});

it('one that was given up and arrived after all is no conflict', async () => {
  const store = server();
  let isFirst = true;
  const sources = createHuapingSources(() => ({ saveMode: 'auto', load: () => store.load(), save: async ({ signal, ...request }) => {
    const answer = await store.save(request);
    if (!isFirst) return answer;
    isFirst = false;
    return new Promise(() => {});
  } }));
  const source = await through(sources.open(KEY));
  add(source, 'first');
  await pass(3_000);
  add(source, 'second');
  await pass(600_000);
  assert.deepEqual([source.getState().saveStatus, waitingOf(source, 'conflict').length, ids(source)], ['saved', 0, ['first', 'second']]);
});

it('a photo is written to the draft once, however often the drawing is saved, and goes a while after the last save', async () => {
  const [disk, store] = [device(), server()];
  const board = windowOn(disk.handle(), store);
  const source = await board.open(KEY);
  let written = 0;
  disk.mode.fails = (what, key) => (what === 'set' && key.startsWith('huaping:picture:') && written++, false);
  addPicture(source, 'photo');
  for (let i = 0; i < 5; i++) {
    add(source, `note${i}`);
    await pass(1_000);
    await through(source.save());
    await pass(5_000);
  }
  assert.equal(written, 1);
  assert.ok([...disk.map.keys()].some(key => key.startsWith('huaping:picture:')));
  await pass(61_000);
  assert.deepEqual([...disk.map.keys()], []);
});

it('photos of a draft that was saved just before the app ended go when the drawing is opened next', async () => {
  const [disk, store] = [device(), server()];
  const first = await windowOn(disk.handle(), store).open(KEY);
  addPicture(first, 'photo');
  await pass(1_000);
  await through(first.save());
  assert.notEqual(disk.map.size, 0);
  timers = [];
  const again = await windowOn(disk.handle(), store).open(KEY);
  await pass(100);
  assert.deepEqual([[...disk.map.keys()], ids(again), again.getState().saveStatus], [[], ['photo'], 'saved']);
});
