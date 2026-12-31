// What is on the device from an earlier run, and what is only gone from there once the person or a save said so.
import { describe, it } from 'node:test';
import assert from 'node:assert/strict';
import { parseDrawing, serializeDrawing, sketch } from '../schema/index.ts';
import { channel, reader, suggestionsOf, waitingOf } from '../testing/make.mjs';
import { device, now, pass, server, takeOverTime } from '../testing/world.mjs';
import { draftKeyOf } from './draft.ts';
import { createHuapingSources, deviceSourceOptions } from './index.ts';

takeOverTime();

const KEY = 'board';
const file = edit => serializeDrawing(edit(sketch().text('stored', 'stored', [0, 0])).drawing());
const draw = (source, id) => assert.equal(source.edit(plan => plan.text(id, id, [100, 100]), { by: 'person' }).status, 'applied');
const idsIn = ({ elements }) => elements.filter(({ isDeleted }) => !isDeleted).map(({ id }) => id).sort();
const ids = source => idsIn(source.getState().drawing);
const inStore = store => idsIn(parseDrawing(store.file.text).drawing);
const question = source => waitingOf(source, 'restored-draft')[0];
const how = source => { const { saveStatus, unsaved } = source.getState(); return [saveStatus, unsaved]; };
const windowOn = (disk, store, more = {}) => createHuapingSources(() => ({ saveMode: 'auto', storage: disk.handle(), load: store.load, save: store.save, ...more }));

/** The app opened again after it ended with something unsaved. */
async function opened(more = {}) {
  const [disk, store] = [device(), server(file(plan => plan))];
  store.mode.fails = true;
  const window = () => true;
  const before = await createHuapingSources(() => ({ storage: disk.handle(window), load: async () => ({ ...store.file }), save: store.save })).open(KEY);
  draw(before, 'mine');
  await pass(1_000);
  assert.equal(before.getState().unsaved, 'on-device');
  const writtenAt = now;
  await before.close();
  store.mode.fails = false;
  await pass(60_000);
  const sources = windowOn(disk, store, more);
  const source = await sources.open(KEY);
  const page = channel();
  sources.serve({ drawing: KEY, role: 'editor' }, page);
  await pass(10);
  return { disk, store, sources, source, page, writtenAt };
}

describe('unsaved work of an earlier run', () => {
  it('is shown, asked about, and not saved by itself before the person said so', async () => {
    const { store, source, page, writtenAt } = await opened();
    await pass(600_000);
    assert.deepEqual([ids(source), inStore(store), ...how(source)], [['mine', 'stored'], ['stored'], 'dirty', 'on-device']);
    const { id, updatedAt } = question(source);
    assert.ok(updatedAt <= writtenAt && updatedAt > writtenAt - 1_000);
    assert.equal(page.last('state').state.restoredDraftId, id);
    page.say({ t: 'answer-restored-draft', id, answer: 'keep' });
    await pass(60_000);
    assert.deepEqual([inStore(store), question(source), page.last('state').state.restoredDraftId, ...how(source)], [['mine', 'stored'], undefined, undefined, 'saved', 'none']);
    assert.deepEqual(await source.answerRestoredDraft(id, 'discard'), { status: 'none-waiting' });
    assert.ok(ids(source).includes('mine'));
  });

  it('is saved with what the person draws on it', async () => {
    const { store, source } = await opened();
    reader(source, { id: 'ada' }).edit(plan => plan.text('hers', 'hers', [300, 0]), { mode: 'direct' });
    await pass(60_000);
    assert.deepEqual([inStore(store), Boolean(question(source))], [['stored'], true], 'an agent answers no question');
    draw(source, 'more');
    await pass(60_000);
    assert.deepEqual([inStore(store), question(source)], [['hers', 'mine', 'more', 'stored'], undefined]);
  });

  it('gives way to the stored drawing at the person’s word, and one undo brings it back', async () => {
    const { disk, store, source } = await opened();
    assert.deepEqual(await source.answerRestoredDraft(question(source).id, 'discard'), { status: 'settled' });
    await pass(1_000);
    assert.deepEqual([ids(source), ...how(source), disk.map.has(draftKeyOf(KEY))], [['stored'], 'saved', 'none', false]);
    assert.equal(source.undo().status, 'applied');
    assert.ok(ids(source).includes('mine'));
    await pass(60_000);
    assert.deepEqual(inStore(store), ['mine', 'stored']);
  });

  it('stays, and the question with it, when the stored drawing cannot be shown or it was drawn on meanwhile', async () => {
    const { store, source } = await opened({ saveMode: 'manual' });
    const { id } = question(source);
    store.mode.fails = true;
    assert.deepEqual(await source.answerRestoredDraft(id, 'discard'), { status: 'failed', error: 'offline' });
    store.mode.fails = false;
    store.mode.slow = 100;
    const answering = source.answerRestoredDraft(id, 'discard');
    await pass(50);
    draw(source, 'meanwhile');
    await pass(100);
    assert.deepEqual(await answering, { status: 'refused', reason: 'edited-meanwhile' });
    assert.deepEqual([ids(source), question(source).id], [['meanwhile', 'mine', 'stored'], id]);
    await assert.rejects(source.answerRestoredDraft(id, 'yes'), TypeError);
  });

  it('stays when it is saved while the stored drawing is on its way', async () => {
    const { store, source } = await opened({ saveMode: 'manual' });
    store.mode.slow = 100;
    const answering = source.answerRestoredDraft(question(source).id, 'discard');
    await pass(50);
    const saving = source.save();
    await pass(300);
    assert.deepEqual([(await saving).status, await answering], ['saved', { status: 'none-waiting' }]);
    assert.deepEqual([ids(source), inStore(store), ...how(source)], [['mine', 'stored'], ['mine', 'stored'], 'saved', 'none']);
  });

  it('is asked about again when nobody answered before the app ended', async () => {
    const { disk, store, source } = await opened();
    assert.equal((await source.close()).status, 'closed');
    assert.deepEqual(inStore(store), ['stored']);
    const again = await windowOn(disk, store).open(KEY);
    assert.ok(question(again) && ids(again).includes('mine'));
  });

  it('is behind a conflict, whose answer settles both', async () => {
    const { store, source } = await opened({ saveMode: 'manual' });
    Object.assign(store.file, { text: file(plan => plan.text('theirs', 'theirs', [0, 300])), version: '7' });
    await source.save();
    assert.deepEqual(source.getState().waiting.map(({ kind }) => kind), ['conflict']);
    await source.answerConflict(waitingOf(source, 'conflict')[0].id, 'mine');
    assert.deepEqual([source.getState().waiting, inStore(store)], [[], ['mine', 'stored']]);
  });
});

describe('`refresh` with `force`', () => {
  const unsaved = async () => {
    const store = server(file(plan => plan));
    const source = await windowOn(device(), store, { saveMode: 'manual' }).open(KEY);
    draw(source, 'mine');
    return { store, source };
  };
  it('gives up what is unsaved for the stored version, which one undo takes back', async () => {
    const { source } = await unsaved();
    assert.equal((await source.refresh()).status, 'unchanged');
    assert.ok(ids(source).includes('mine'));
    assert.deepEqual(await source.refresh({ discardEdits: true }), { status: 'reloaded' });
    assert.deepEqual([ids(source), ...how(source)], [['stored'], 'saved', 'none']);
    source.undo();
    assert.deepEqual([ids(source), source.getState().saveStatus], [['mine', 'stored'], 'dirty']);
    await assert.rejects(async () => source.refresh({ forced: true }), TypeError);
  });
  it('gives up no more than there was when it was called', async () => {
    const { store, source } = await unsaved();
    store.mode.slow = 100;
    const looking = source.refresh({ discardEdits: true });
    await pass(50);
    draw(source, 'meanwhile');
    await pass(100);
    assert.equal((await looking).status, 'conflict');
    assert.deepEqual(ids(source), ['meanwhile', 'mine', 'stored']);
  });
  it('keeps the suggestions, and all of it when the store does not answer', async () => {
    const { store, source } = await unsaved();
    reader(source, { id: 'ada' }).edit(plan => plan.text('hers', 'hers', [300, 0]));
    store.mode.fails = true;
    assert.equal((await source.refresh({ discardEdits: true })).status, 'failed');
    assert.ok(ids(source).includes('mine'));
    store.mode.fails = false;
    await source.refresh({ discardEdits: true });
    assert.deepEqual([ids(source), suggestionsOf(source).length], [['stored'], 1]);
  });
});

describe('a question', () => {
  const asked = async (more = {}) => {
    const store = server(file(plan => plan));
    const sources = windowOn(device(), store, { saveMode: 'manual', ...more });
    const source = await sources.open(KEY);
    const page = channel();
    sources.serve({ drawing: KEY, role: 'editor' }, page);
    await pass(10);
    page.say({ t: 'typing', isOn: true });
    Object.assign(store.file, { text: file(plan => plan.text('theirs', 'theirs', [0, 300])), version: '7' });
    assert.equal((await source.refresh()).status, 'conflict');
    return { store, source, page };
  };
  for (const [what, act] of [
    ['the words that were typed come to nothing', ({ page }) => page.say({ t: 'typing', isOn: false })],
    ['the page goes away', ({ page }) => page.leave()],
    ['the person looks at the other version', ({ page }) => { page.say({ t: 'typing', isOn: false }); page.say({ t: 'read-remote' }); }],
    ['all that was drawn is taken back', ({ source, page }) => { page.say({ t: 'typing', isOn: false }); draw(source, 'mine'); source.undo(); }],
    ['somebody asks for the store again', ({ source, page }) => { page.say({ t: 'typing', isOn: false }); void source.refresh(); }],
    ['the drawing is saved', ({ source, page }) => { page.say({ t: 'typing', isOn: false }); void source.save(); }],
  ])
    it(`is not answered because ${what}`, async () => {
      const it = await asked();
      const { id } = waitingOf(it.source, 'conflict')[0];
      act(it);
      await pass(60_000);
      assert.deepEqual([waitingOf(it.source, 'conflict')[0]?.id, ids(it.source), it.source.getState().saveStatus], [id, ['stored'], 'conflict']);
      assert.deepEqual(await it.source.answerConflict(id, 'theirs'), { status: 'settled' });
      assert.deepEqual(ids(it.source), ['stored', 'theirs']);
    });
});

describe('what is said to be on the device', () => {
  it('is written again when another window takes the draft off', async () => {
    const [disk, store] = [device(), server(file(plan => plan))];
    const one = await windowOn(disk, store, { saveMode: 'manual' }).open(KEY);
    draw(one, 'mine');
    await pass(1_000);
    const two = await windowOn(disk, store, { saveMode: 'manual' }).open(KEY);
    assert.deepEqual(await two.answerRestoredDraft(question(two).id, 'discard'), { status: 'settled' });
    await pass(1);
    assert.equal(one.getState().unsaved, 'in-memory');
    await pass(1_000);
    assert.deepEqual(how(one), ['dirty', 'on-device']);
    assert.ok(ids(await windowOn(disk, store).open(KEY)).includes('mine'));
  });
  it('is not said to be there when that cannot be looked at after another window changed it', async () => {
    const [disk, store] = [device(), server(file(plan => plan))];
    const one = await windowOn(disk, store, { saveMode: 'manual' }).open(KEY);
    draw(one, 'mine');
    await pass(1_000);
    const two = await windowOn(disk, store, { saveMode: 'manual' }).open(KEY);
    let isOff = false;
    disk.mode.fails = call => { isOff ||= call === 'delete'; return isOff && call === 'get'; };
    await two.answerRestoredDraft(question(two).id, 'discard');
    await pass(5_000);
    assert.equal(one.getState().unsaved, 'in-memory');
    disk.mode.fails = () => false;
    await pass(60_000);
    assert.equal(one.getState().unsaved, 'on-device');
  });
  it('is not said to be there while another window is taking it off', async () => {
    const [disk, store] = [device(), server(file(plan => plan))];
    const one = await windowOn(disk, store, { saveMode: 'manual' }).open(KEY);
    draw(one, 'mine');
    await pass(1_000);
    const two = await windowOn(disk, store, { saveMode: 'manual' }).open(KEY);
    // The draft is off at once, and the device is slow to say so.
    disk.mode.odd = what => (what === 'delete' ? 'unheard' : undefined);
    const told = [];
    one.subscribe(() => told.push(one.getState().unsaved));
    const answer = two.answerRestoredDraft(question(two).id, 'discard');
    await pass(50);
    assert.deepEqual([one.getState().unsaved, told.at(-1)], ['in-memory', 'in-memory']);
    disk.mode.odd = () => undefined;
    disk.answer();
    await pass(5_000);
    assert.deepEqual([(await answer).status, one.getState().unsaved], ['settled', 'on-device']);
    assert.ok(ids(await windowOn(disk, store).open(KEY)).includes('mine'));
  });
  it('is written again when the device took it off and said that it did not', async () => {
    const [disk, store] = [device(), server(file(plan => plan))];
    const one = await windowOn(disk, store, { saveMode: 'manual' }).open(KEY);
    draw(one, 'mine');
    await pass(1_000);
    const two = await windowOn(disk, store, { saveMode: 'manual' }).open(KEY);
    disk.mode.odd = what => (what === 'delete' ? false : undefined);
    await two.answerRestoredDraft(question(two).id, 'discard');
    await pass(1);
    assert.equal(one.getState().unsaved, 'in-memory');
    disk.mode.odd = () => undefined;
    await pass(5_000);
    assert.equal(one.getState().unsaved, 'on-device');
    assert.ok(disk.map.has(draftKeyOf(KEY)));
  });
  it('is looked at before the drawing is let go of', async () => {
    const [disk, store] = [device(), server(file(plan => plan))];
    const one = await windowOn(disk, store, { saveMode: 'manual' }).open(KEY);
    draw(one, 'mine');
    await pass(1_000);
    // Another Logic, which nobody here hears of.
    disk.map.clear();
    assert.equal((await one.close()).status, 'closed');
    assert.ok(ids(await windowOn(disk, store).open(KEY)).includes('mine'));
  });
});

describe('a draft that the device does not let go of', () => {
  it('is told by `remove`, which goes on from there, and never comes back in a new drawing', async () => {
    const [disk, store] = [device(), server(file(plan => plan))];
    let removals = 0;
    const sources = windowOn(disk, store, { saveMode: 'manual', remove: async () => { removals += 1; Object.assign(store.file, { text: '', version: '1' }); } });
    const source = await sources.open(KEY);
    draw(source, 'mine');
    await pass(1_000);
    disk.mode.fails = call => call === 'delete';
    assert.deepEqual(await sources.remove(KEY), { status: 'failed', error: 'delete failed' });
    assert.equal(source.getState().missing, 'not-found');
    await assert.rejects(sources.open(KEY), /delete failed/);
    assert.equal((await sources.remove(KEY)).status, 'failed');
    disk.mode.fails = () => false;
    assert.deepEqual(await sources.remove(KEY), { status: 'removed' });
    assert.deepEqual([removals, disk.map.size], [1, 0]);
    const next = await sources.open(KEY);
    assert.deepEqual([ids(next), next.getState().waiting], [[], []]);
  });
  it('is told for a drawing that is not open, too, and for one kept on the device', async () => {
    const disk = device();
    const sources = createHuapingSources(key => deviceSourceOptions(disk.handle(), key));
    draw(await sources.open(KEY), 'mine');
    await pass(60_000);
    const again = createHuapingSources(key => deviceSourceOptions(disk.handle(), key));
    disk.mode.fails = call => call === 'delete';
    assert.equal((await again.remove(KEY)).status, 'failed');
    disk.mode.fails = () => false;
    assert.equal((await again.remove(KEY)).status, 'removed');
    assert.equal(disk.map.size, 0);
  });
  it('still waits when the person discards one that cannot be read', async () => {
    const { disk, store } = await opened();
    disk.mode.fails = () => true;
    const opening = windowOn(disk, store).open(KEY);
    await pass(5_000);
    const source = await opening;
    const { id } = waitingOf(source, 'unread-draft')[0];
    assert.deepEqual(await source.answerUnreadDraft(id, 'discard'), { status: 'failed', error: 'delete failed' });
    assert.equal(waitingOf(source, 'unread-draft').length, 1);
    disk.mode.fails = () => false;
    assert.deepEqual(await source.answerUnreadDraft(id, 'discard'), { status: 'settled' });
  });
});
