// The person takes the version that was stored elsewhere, and undo brings their own back: nothing of it is gone with one press.
import { describe, it } from 'node:test';
import assert from 'node:assert/strict';
import { parseDrawing, serializeDrawing, sketch } from '../schema/index.ts';
import { answerConflict, channel, reader, suggestionsOf, waitingOf } from '../testing/make.mjs';
import { device, pass, server, settle, takeOverTime } from '../testing/world.mjs';
import { createHuapingSources } from './index.ts';

takeOverTime();

const KEY = 'board';
const idsIn = ({ elements }) => elements.filter(({ isDeleted }) => !isDeleted).map(({ id }) => id).sort();
const ids = source => idsIn(source.getState().drawing);
const inStore = store => idsIn(parseDrawing(store.file.text).drawing);
const draw = (source, id, words = id) => assert.equal(source.edit(plan => plan.text(id, words, [100, 100]), { by: 'person' }).status, 'applied');
const wordsOf = (source, id) => source.getState().drawing.elements.find(each => each.id === id)?.originalText;
const how = source => { const { saveStatus, unsaved } = source.getState(); return [saveStatus, unsaved]; };
const fileWith = edit => serializeDrawing(edit(sketch().shape('box', 'rectangle', [0, 0, 200, 100], { text: 'Stored' })).drawing());

/** A board with work of the person's own, and a store in which somebody saved another version meanwhile. */
async function atOdds(more = {}, own = source => draw(source, 'mine')) {
  const [disk, store] = [device(), server(fileWith(plan => plan))];
  const copies = [];
  const sources = createHuapingSources(() => ({ storage: disk.handle(), load: store.load, save: store.save, saveAs: async ({ text }) => { copies.push(text); return { status: 'saved' }; }, ...more }));
  const source = await sources.open(KEY);
  own(source);
  Object.assign(store.file, { text: fileWith(plan => plan.text('theirs', 'theirs', [500, 0])), version: '7', ...(more.remote ?? {}) });
  await source.save();
  assert.equal(source.getState().saveStatus, 'conflict');
  return { disk, store, sources, source, copies };
}

describe('the stored version, taken in a conflict,', () => {
  for (const answer of ['theirs', 'copy'])
    it(`goes back with one undo after "${answer}", and saving asks again about what the store has`, async () => {
      const { disk, store, sources, source } = await atOdds();
      const own = source.getState().drawing;
      assert.equal((await answerConflict(source, answer)).status, 'settled');
      assert.deepEqual([ids(source).includes('mine'), ...how(source), source.getState().canUndo], [false, 'saved', 'none', true]);
      assert.equal(source.undo().status, 'applied');
      assert.deepEqual([source.getState().drawing, ...how(source)], [own, 'dirty', 'in-memory']);
      await pass(1_000);
      assert.equal(source.getState().unsaved, 'on-device');
      const text = store.file.text;
      assert.equal((await source.save()).status, 'conflict');
      assert.equal(store.file.text, text);
      assert.equal((await answerConflict(source, 'mine')).status, 'settled');
      assert.ok(inStore(store).includes('mine'));
      assert.ok(sources && disk);
    });

  it('comes again with redo, saved as it is, and the steps before and after it are steps still', async () => {
    const { source } = await atOdds();
    await answerConflict(source, 'theirs');
    draw(source, 'later');
    source.undo();
    source.undo();
    assert.ok(ids(source).includes('mine'));
    source.undo();
    assert.ok(!ids(source).includes('mine') && !ids(source).includes('theirs'));
    assert.equal(source.getState().canUndo, false);
    source.redo();
    source.redo();
    await settle();
    assert.deepEqual([ids(source).includes('theirs'), ...how(source)], [true, 'saved', 'none']);
    source.redo();
    assert.ok(ids(source).includes('later') && ids(source).includes('theirs'));
    assert.equal(source.getState().canRedo, false);
    source.undo();
    source.undo();
    assert.ok(ids(source).includes('mine'), 'and back once more');
  });

  it('that redo brings settles the question that a save asked meanwhile', async () => {
    const { source } = await atOdds();
    await answerConflict(source, 'theirs');
    source.undo();
    await source.save();
    assert.equal(waitingOf(source, 'conflict').length, 1);
    source.redo();
    await settle();
    assert.deepEqual([waitingOf(source, 'conflict').length, ...how(source)], [0, 'saved', 'none']);
  });

  it('is never written over without a question where the drawing saves by itself, also when a save was under way', async () => {
    for (const isSlow of [false, true]) {
      const { store, source } = await atOdds({ saveMode: 'auto' });
      await answerConflict(source, 'theirs');
      draw(source, 'later');
      if (isSlow) {
        store.mode.slow = 3_000;
        void source.save();
        await pass(10);
      }
      source.undo();
      source.undo();
      await pass(30_000);
      assert.ok(inStore(store).includes('theirs') && !inStore(store).includes('mine'), 'the store has theirs');
      assert.deepEqual([ids(source).includes('mine'), source.getState().saveStatus], [true, 'conflict']);
    }
  });

  it('nor after a restart, though the answer to that save got lost', async () => {
    const { disk, store, source } = await atOdds({ saveMode: 'auto' });
    await answerConflict(source, 'theirs');
    draw(source, 'later');
    store.mode.forgets = true;
    await source.save();
    store.mode.forgets = false;
    source.undo();
    source.undo();
    await pass(1_000);
    const again = await createHuapingSources(() => ({ saveMode: 'auto', storage: disk.handle(), load: store.load, save: store.save })).open(KEY);
    await again.answerRestoredDraft(waitingOf(again, 'restored-draft')[0].id, 'keep');
    await pass(30_000);
    assert.ok(inStore(store).includes('theirs') && ids(again).includes('mine'));
    assert.equal(again.getState().saveStatus, 'conflict');
  });

  it('may be followed by newer ones: the own drawing is one undo away as long as it is open', async () => {
    const { store, source } = await atOdds();
    await answerConflict(source, 'theirs');
    Object.assign(store.file, { text: fileWith(plan => plan.text('newer', 'newer', [0, 500])), version: '8' });
    assert.equal((await source.refresh()).status, 'reloaded');
    assert.ok(ids(source).includes('newer'));
    source.undo();
    assert.ok(ids(source).includes('mine'));
    assert.equal((await source.save()).status, 'conflict');
  });

  it('that can only be read gives the own drawing back too', async () => {
    const { source } = await atOdds({ save: async () => ({ status: 'conflict' }), load: (() => { let calls = 0; return async () => (calls++ ? { text: fileWith(plan => plan), version: '9', readOnly: true } : { text: '', version: '' }); })() });
    await answerConflict(source, 'theirs');
    assert.deepEqual([source.getState().readOnly, source.getState().canUndo], [true, true]);
    source.undo();
    assert.deepEqual([ids(source), source.getState().readOnly], [['mine'], false]);
  });

  it('is left with what an agent did to it since, and own words stand beside what that says instead', async () => {
    const { source } = await atOdds({}, own => assert.equal(own.edit(plan => plan.setText('box', 'My words'), { by: 'person' }).status, 'applied'));
    await answerConflict(source, 'theirs');
    const agent = reader(source, { id: 'ada', label: 'Ada' });
    for (const recipe of [plan => plan.text('note', 'A note', [0, 300]), plan => plan.setText('theirs', 'Theirs, better'), plan => plan.setText('box', 'Ada’s words')]) assert.equal(agent.edit(recipe, { mode: 'direct' }).status, 'applied');
    const said = () => source.getState().drawing.elements.map(({ originalText }) => originalText).filter(Boolean).sort();
    source.undo();
    assert.deepEqual(said(), ['A note', 'Ada’s words', 'My words', 'Theirs, better']);
    source.redo();
    assert.deepEqual(said(), ['A note', 'Ada’s words', 'Theirs, better']);
    source.undo();
    assert.ok(said().includes('My words'));
  });

  it('takes the suggestions with it that were about the own drawing, and undo brings them back', async () => {
    const { source } = await atOdds({}, own => {
      draw(own, 'mine');
      reader(own, { id: 'ada' }).edit(plan => plan.setText('mine', 'Better'));
    });
    await answerConflict(source, 'theirs');
    assert.equal(suggestionsOf(source).length, 0);
    source.undo();
    assert.equal(suggestionsOf(source).length, 1);
    source.answerAllSuggestions('accept');
    assert.equal(wordsOf(source, 'mine'), 'Better');
  });

  it('stays while words are typed on it', async () => {
    const { source } = await atOdds();
    await answerConflict(source, 'theirs');
    const page = channel();
    source.serve({ role: 'editor' }, page);
    page.say({ t: 'typing', isOn: true });
    const { status, reason } = source.undo();
    assert.deepEqual([status, reason, ids(source).includes('theirs')], ['refused', 'unfinished-text', true]);
    page.say({ t: 'typing', isOn: false });
    assert.equal(source.undo().status, 'applied');
  });
});

it('one’s own version is stored in place of the other also when nothing was drawn on it', async () => {
  const store = server(fileWith(plan => plan.text('own', 'own', [500, 0])));
  const source = await createHuapingSources(() => ({ storage: device().handle(), load: store.load, save: store.save })).open(KEY);
  const page = channel();
  source.serve({ role: 'editor' }, page);
  // The other version came while somebody typed, who then took the words back.
  page.say({ t: 'typing', isOn: true });
  Object.assign(store.file, { text: fileWith(plan => plan.text('theirs', 'theirs', [500, 0])), version: '7' });
  assert.equal((await source.refresh()).status, 'conflict');
  page.say({ t: 'typing', isOn: false });
  store.mode.fails = true;
  assert.equal((await answerConflict(source, 'mine')).status, 'failed');
  assert.deepEqual([how(source)[0], waitingOf(source, 'conflict').length], ['conflict', 1]);
  store.mode.fails = false;
  assert.equal((await answerConflict(source, 'mine')).status, 'settled');
  assert.deepEqual([inStore(store).includes('own'), inStore(store).includes('theirs'), ...how(source)], [true, false, 'saved', 'none']);
});

// An answer that did not work leaves everything as it was: offline is when a person says that theirs is the one to keep.
for (const [what, turnOff, status] of [
  ['the store fails', store => { store.mode.fails = true; }, 'failed'],
  ['the store changed again', store => { Object.assign(store.file, { text: fileWith(plan => plan.text('third', 'third', [500, 0])), version: '9' }); }, 'failed'],
  ['the store is gone', store => { store.save = async () => ({ status: 'missing', reason: 'not-found' }); }, 'failed'],
  ['the answer of the store is lost', store => { store.mode.forgets = true; }, 'failed'],
])
  for (const saveMode of ['manual', 'auto'])
    it(`an own version that could not be stored changes nothing, where ${what}: ${saveMode}`, async () => {
      const store = server(fileWith(plan => plan.text('old', 'old', [500, 0])));
      const disk = device();
      const open = () => createHuapingSources(() => ({ saveMode, storage: disk.handle(), load: store.load, save: (...given) => store.save(...given) })).open(KEY);
      const source = await open();
      const page = channel();
      source.serve({ role: 'editor' }, page);
      source.edit(plan => plan.text('own', 'own', [0, 0]), { by: 'person' });
      Object.assign(store.file, { text: fileWith(plan => plan.text('theirs', 'theirs', [500, 0])), version: '7' });
      await source.refresh();
      const before = [source.getState().baseVersion, source.getState().canUndo, waitingOf(source, 'conflict')[0].id];
      const { save } = store;
      turnOff(store);
      assert.equal((await answerConflict(source, 'mine')).status, status);
      const [conflict] = waitingOf(source, 'conflict');
      assert.deepEqual([source.getState().baseVersion, source.getState().canUndo, source.getState().saveStatus, source.getState().unsaved], [before[0], before[1], 'conflict', 'on-device']);
      if (what !== 'the store changed again') assert.equal(conflict.id, before[2]);
      // Nothing goes over the other version by itself, neither here nor in the next run.
      Object.assign(store, { save });
      Object.assign(store.mode, { fails: false, forgets: false });
      const written = store.file.text;
      await pass(300_000);
      assert.equal((await source.save()).status, 'conflict');
      assert.equal(store.file.text, written);
      assert.equal((await answerConflict(source, 'mine')).status, 'settled');
      assert.ok(inStore(store).includes('own'));
      assert.deepEqual([source.getState().saveStatus, waitingOf(source, 'conflict')], ['saved', []]);
    });

it('an answer to one question is never the answer to another', async () => {
  const store = server(fileWith(plan => plan.text('old', 'old', [500, 0])));
  const copies = [];
  let write;
  const source = await createHuapingSources(() => ({ load: store.load, save: store.save, saveAs: ({ text }) => new Promise(resolve => { write = () => { copies.push(text); resolve({ status: 'saved' }); }; }) })).open(KEY);
  const change = (name, version) => {
    source.edit(plan => plan.text(name, name, [0, 0]), { by: 'person' });
    Object.assign(store.file, { text: fileWith(plan => plan.text(`theirs${version}`, 'theirs', [500, 0])), version });
  };
  change('one', '7');
  await source.refresh();
  const [first] = waitingOf(source, 'conflict');
  const answered = source.answerConflict(first.id, 'copy');
  const again = source.answerConflict(first.id, 'copy');
  await settle();
  void source.refresh({ discardEdits: true });
  await settle();
  change('two', '8');
  void source.refresh();
  await settle();
  const [second] = waitingOf(source, 'conflict');
  assert.notEqual(second.id, first.id);
  const other = source.answerConflict(second.id, 'copy');
  await settle();
  write();
  assert.deepEqual([(await answered).status, (await again).status], ['none-waiting', 'none-waiting']);
  await settle();
  write();
  assert.equal((await other).status, 'settled');
  assert.deepEqual(copies.map(text => [text.includes('one'), text.includes('two')]), [[true, false], [false, true]]);
});
