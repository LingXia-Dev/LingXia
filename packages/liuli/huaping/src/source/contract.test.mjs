// What a source answers and says of itself: each row is one way things can go.
import { after, before, describe, it } from 'node:test';
import assert from 'node:assert/strict';
import { setLx } from '@lingxia/logic/testing';
import { emptyDrawing, serializeDrawing } from '../schema/index.ts';
import '../testing/awake.mjs';
import { answerConflict, answerDraft, byId, channel, flow, reader, shape, suggestionsOf, waitingOf } from '../testing/make.mjs';
import { draftKeyOf } from './draft.ts';
import { createHuapingSources } from './index.ts';
import { LIMITS } from './limits.ts';
import { createHuapingSource } from './source.ts';

const { timeout } = AbortSignal;
const { error } = console;
before(() => {
  // A second of the source's waits is ten milliseconds here.
  AbortSignal.timeout = ms => timeout.call(AbortSignal, Math.ceil(ms / 100));
  console.error = () => {};
});
after(() => {
  AbortSignal.timeout = timeout;
  console.error = error;
});

const wait = ms => new Promise(resolve => setTimeout(resolve, ms));
const memory = (kept = new Map()) => ({ kept, get: async key => kept.get(key), set: async (key, value) => void kept.set(key, value), delete: async key => void kept.delete(key) });
const thrown = fields => async () => { throw Object.assign(new Error('no'), fields); };

/** A drawing with its store, whose next answers a test sets. */
async function board(options = {}) {
  const at = { file: { text: serializeDrawing(flow()), version: '1' }, load: null, save: null, copy: async () => ({ status: 'saved' }) };
  const source = createHuapingSource({
    key: 'k',
    load: () => (at.load ? at.load() : Promise.resolve(at.file && { ...at.file })),
    save: async request => {
      if (at.save) return at.save(request);
      if (request.baseVersion !== at.file.version) return { status: 'conflict' };
      at.file = { text: request.text, version: `${at.file.version}+` };
      return { status: 'saved', version: at.file.version };
    },
    saveAs: request => at.copy(request),
    ...options,
  });
  await source.open();
  return { at, source, draw: () => draw(source) };
}
let drawn = 0;
const draw = source => source.apply([{ op: 'update', id: 'login', set: { x: ++drawn } }], { by: 'person' });
const suggest = source => reader(source, { id: 'ada' }).edit(plan => plan.move('session', ++drawn, 0));
/** Someone else saves. */
const elsewhere = at => { at.file = { text: serializeDrawing(emptyDrawing()), version: 'theirs' }; };
const type = (source, onAsked = () => {}) => {
  const page = channel({ isSilent: true });
  const { send } = page;
  page.send = message => { send.call(page, message); if (message.t === 'take-words') queueMicrotask(() => onAsked(page, message.id)); };
  source.serve({ role: 'editor' }, page);
  page.say({ t: 'typing', isOn: true });
  return page;
};
const words = { t: 'ops', id: 'words', step: 'w', at: 1, ops: [{ op: 'add', elements: [{ ...shape('typed', 'rectangle', 0, 300, 90, 90) }] }] };
const givesWords = (page, id) => {
  page.say(words);
  page.say({ t: 'typing', isOn: false });
  page.say({ t: 'words-taken', id });
};
const cannot = (page, id) => page.say({ t: 'words-taken', id });

describe('`unsaved` says whether the app may close', () => {
  const rows = [
    ['as it was opened', async () => {}, 'none', 'none'],
    ['with something drawn', async ({ draw }) => draw(), 'in-memory', 'on-device'],
    ['once that is saved', async ({ source, draw }) => { draw(); await source.save(); }, 'none', 'none'],
    ['with a suggestion that waits', async ({ source }) => suggest(source), 'in-memory', 'on-device'],
    ['with one left after a save', async ({ source, draw }) => { suggest(source); draw(); await source.save(); }, 'in-memory', 'on-device', true],
    ['with words being typed', async ({ source }) => type(source), 'in-memory', 'in-memory'],
    ['with a conflict', async ({ at, source, draw }) => { draw(); elsewhere(at); await source.save(); }, 'in-memory', 'on-device', true],
    ['with a drawing whose file is gone', async ({ at, source, draw }) => { draw(); at.file = null; await source.refresh(); }, 'in-memory', 'on-device', true],
  ];
  for (const [name, act, bare, withStorage, isAnswered = false] of rows)
    it(name, async () => {
      for (const [options, expected] of [[{}, bare], [{ storage: memory() }, withStorage]]) {
        const it = await board(options);
        const told = [];
        it.source.subscribe(({ unsaved }) => told.push(unsaved));
        await act(it);
        const now = it.source.getState().unsaved;
        if (withStorage === 'on-device' && options.storage) assert.equal(now, isAnswered ? 'on-device' : 'in-memory', 'what answers waits for the device, and nothing else does');
        await wait(40);
        assert.equal(it.source.getState().unsaved, expected);
        assert.equal(told.at(-1) ?? 'none', expected, 'and who listens has heard it');
      }
    });

  it('on-device is what the next run opens', async () => {
    const storage = memory();
    const { source, draw } = await board({ storage });
    draw();
    suggest(source);
    while (source.getState().unsaved !== 'on-device') await wait(5);
    const next = (await board({ storage: memory(new Map(storage.kept)) })).source;
    assert.deepEqual([byId(next.getState().drawing, 'login').x, suggestionsOf(next).length], [drawn - 1, 1]);
  });
});

describe('`waiting`', () => {
  it('has all that waits, the most urgent first, each once under an id that stays', async () => {
    const storage = memory(new Map([[draftKeyOf('k'), 'not a draft']]));
    const { at, source, draw } = await board({ storage });
    suggest(source);
    draw();
    elsewhere(at);
    await source.save();
    const { waiting } = source.getState();
    assert.deepEqual(waiting.map(({ kind }) => kind), ['conflict', 'unread-draft', 'suggestion']);
    assert.deepEqual([waiting[0].remoteVersion, waiting[0].remoteDrawing.elements, waiting[1].reason], ['theirs', [], 'unreadable']);
    assert.equal(waiting[2].id, waiting[2].suggestion.id);
    await answerDraft(source, 'bring-back');
    await source.refresh();
    assert.deepEqual(source.getState().waiting.map(({ id }) => id), waiting.map(({ id }) => id));
    assert.equal(new Set(waiting.map(({ id }) => id)).size, 3);
  });

  it('has the other version of a conflict only where it can be read', async () => {
    const { at, source, draw } = await board();
    draw();
    at.file = { text: 'not a file', version: '2' };
    await source.save();
    const [item] = source.getState().waiting;
    assert.deepEqual(item, { kind: 'conflict', id: item.id, remoteVersion: '2' });
    assert.deepEqual(await source.answerConflict(item.id, 'theirs'), { status: 'refused', reason: 'unreadable' });
    assert.equal(waitingOf(source, 'conflict').length, 1);
  });

  const failure = { status: 'failed', error: 'HTTP 507', notice: 'Your plan is full' };
  const conflicts = [
    ['mine', {}, { status: 'settled' }, 0],
    ['theirs', {}, { status: 'settled' }, 0],
    ['copy', {}, { status: 'settled' }, 0],
    ['copy', { copy: async () => ({ status: 'canceled' }) }, { status: 'canceled' }, 1],
    ['copy', { copy: async () => failure }, failure, 1],
    ['mine', { save: async () => failure }, failure, 1],
    ['mine', { save: async () => ({ status: 'conflict', remoteVersion: 'newer', remoteText: '' }) }, { status: 'failed', error: 'The stored drawing was changed again.' }, 1],
    ['mine', { save: async () => ({ status: 'missing' }) }, { status: 'failed', error: 'The stored drawing is gone.' }, 1],
  ];
  for (const [answer, answers, expected, left] of conflicts)
    it(`a conflict answered with ${answer}: ${expected.status}${answers.save || answers.copy ? `, ${expected.error ?? ''}` : ''}`, async () => {
      const { at, source, draw } = await board();
      draw();
      elsewhere(at);
      await source.save();
      const { id } = waitingOf(source, 'conflict')[0];
      const mine = source.file();
      Object.assign(at, answers);
      assert.deepEqual(await source.answerConflict(id, answer), expected);
      assert.equal(waitingOf(source, 'conflict').length, left);
      if (expected.status !== 'settled') assert.equal(source.file(), mine, 'what was drawn is still there');
      else assert.deepEqual(await source.answerConflict(id, answer), { status: 'none-waiting' }, 'it is another question by then, if any');
    });

  it('an earlier draft is brought back, thrown away, or waits on with a reason', async () => {
    const first = memory();
    const { source, draw } = await board({ storage: first });
    draw();
    while (source.getState().unsaved !== 'on-device') await wait(5);
    const mine = byId(source.getState().drawing, 'login').x;
    const setup = async () => {
      let fails = true;
      const storage = memory(new Map(first.kept));
      const it = await board({ storage: { ...storage, get: async key => { if (fails) throw new Error('locked'); return storage.get(key); } } });
      return { ...it, storage, heal: () => (fails = false) };
    };
    const back = await setup();
    assert.deepEqual(await answerDraft(back.source, 'bring-back'), { status: 'refused', reason: 'unreadable' });
    back.draw();
    back.heal();
    assert.deepEqual(await answerDraft(back.source, 'bring-back'), { status: 'refused', reason: 'unsaved' }, 'not over what was drawn since');
    await back.source.save();
    const { id } = waitingOf(back.source, 'unread-draft')[0];
    assert.deepEqual([await back.source.answerUnreadDraft('another', 'discard'), waitingOf(back.source, 'unread-draft').length], [{ status: 'none-waiting' }, 1]);
    assert.deepEqual(await back.source.answerUnreadDraft(id, 'bring-back'), { status: 'settled' });
    assert.equal(byId(back.source.getState().drawing, 'login').x, mine);
    assert.deepEqual(await back.source.answerUnreadDraft(id, 'discard'), { status: 'none-waiting' });
    assert.equal(byId(back.source.getState().drawing, 'login').x, mine, 'an answer that comes late takes nothing');
    const gone = await setup();
    assert.deepEqual(await answerDraft(gone.source, 'discard'), { status: 'settled' });
    assert.deepEqual([gone.source.getState().waiting, gone.storage.kept.has(draftKeyOf('k'))], [[], false]);
  });
});

describe('a stored drawing that is gone', () => {
  const rows = [
    ['`load` answers null', at => { at.file = null; }, 'refresh', 'not-found'],
    ['`load` throws that there is none', at => { at.load = thrown({ code: 'E_NOT_FOUND' }); }, 'refresh', 'not-found'],
    ['the store reports lost access', at => { at.file = { missing: 'access-revoked' }; }, 'refresh', 'access-revoked'],
    ['a conflict reveals a missing file', at => { at.save = async () => ({ status: 'conflict' }); at.file = { missing: 'not-found' }; }, 'save', 'not-found'],
    ['the access was revoked', at => { at.load = thrown({ reason: 'accessRevoked' }); }, 'refresh', 'access-revoked'],
    ['the file was forgotten', at => { at.load = thrown({ reason: 'handleForgotten' }); }, 'refresh', 'access-revoked'],
    ['`load` answers an empty version', at => { at.file = { text: '', version: '' }; }, 'refresh', 'not-found'],
    ['`save` answers so', at => { at.save = async () => ({ status: 'missing' }); }, 'save', 'not-found'],
    ['`save` answers that it may not be reached', at => { at.save = async () => ({ status: 'missing', reason: 'access-revoked' }); }, 'save', 'access-revoked'],
    ['`save` throws that there is none', at => { at.save = thrown({ code: 'E_NOT_FOUND' }); }, 'save', 'not-found'],
  ];
  for (const [name, act, call, reason] of rows)
    it(`${name}: it stays as it is shown, until it is found again`, async () => {
      const { at, source, draw } = await board();
      const page = channel();
      source.serve({ role: 'editor' }, page);
      if (call === 'save') draw();
      const [mine, { file }] = [source.file(), at];
      act(at);
      assert.deepEqual(await source[call](), { status: 'missing', reason });
      assert.deepEqual([source.file(), source.getState().missing, page.last('state').state.missing], [mine, reason, reason]);
      assert.equal(source.getState().saveStatus, call === 'save' ? 'dirty' : 'saved');
      Object.assign(at, { file, load: null, save: null });
      assert.deepEqual(await source.refresh(), { status: 'unchanged' });
      assert.equal(source.getState().missing, undefined);
      draw();
      assert.equal((await source.save()).status, 'saved');
    });

  it('does not save by itself meanwhile, and does once it is back', async () => {
    const { at, source, draw } = await board({ saveMode: 'auto' });
    let saves = 0;
    at.save = async () => { saves += 1; return { status: 'missing' }; };
    draw();
    await wait(60);
    draw();
    await wait(60);
    assert.equal(saves, 1);
    at.save = null;
    await source.refresh();
    await wait(20);
    assert.deepEqual([source.getState().saveStatus, source.getState().missing], ['saved', undefined]);
  });

  it('opens with what was drawn and never saved, and says so', async () => {
    const storage = memory();
    const { source, draw } = await board({ storage });
    draw();
    while (source.getState().unsaved !== 'on-device') await wait(5);
    let isThere = false;
    const sources = createHuapingSources(() => ({ storage: memory(new Map(storage.kept)), load: async () => (isThere ? { text: source.file(), version: '1' } : null) }));
    const again = await sources.open('k');
    assert.deepEqual([byId(again.getState().drawing, 'login').x, again.getState().missing, again.getState().unsaved], [drawn, 'not-found', 'on-device']);
    isThere = true;
    assert.equal(await createHuapingSources(() => ({ load: async () => null })).open('k'), null, 'with nothing of it left there is nothing to open');
  });
});

describe('a save, a copy and a look at the store', () => {
  const failure = { status: 'failed', error: 'HTTP 507', notice: 'Your plan is full' };
  it('answer one status, with what belongs to it', async () => {
    const rows = [
      ['save', {}, { save: async () => ({ status: 'saved', version: '2' }) }, { status: 'saved', version: '2' }],
      ['save', {}, { save: async () => failure }, failure],
      ['save', {}, { save: thrown({}) }, { status: 'failed', error: 'no' }],
      ['save', {}, { save: async () => ({ status: 'conflict' }) }, { status: 'conflict', id: 'its own' }],
      ['save', { save: undefined }, {}, { status: 'refused', reason: 'not-supported' }],
      ['saveAs', {}, {}, { status: 'saved' }],
      ['saveAs', {}, { copy: async () => ({ status: 'canceled' }) }, { status: 'canceled' }],
      ['saveAs', {}, { copy: async () => failure }, failure],
      ['saveAs', {}, { copy: async () => ({ saved: true }) }, { status: 'failed', error: "Huaping: `saveAs` must answer { status: 'saved' }, { status: 'canceled' } or { status: 'failed', error }." }],
      ['saveAs', { saveAs: undefined }, {}, { status: 'refused', reason: 'not-supported' }],
      ['refresh', {}, {}, { status: 'unchanged' }],
      ['refresh', {}, { file: { text: '', version: '2' } }, { status: 'conflict', id: 'its own' }],
      ['refresh', {}, { load: thrown({}) }, { status: 'failed', error: 'no' }],
    ];
    for (const [call, options, answers, expected] of rows) {
      const { at, source, draw } = await board(options);
      draw();
      const mine = source.file();
      Object.assign(at, answers);
      const answer = await source[call]();
      if (expected.id) expected.id = waitingOf(source, 'conflict')[0].id;
      assert.deepEqual(answer, expected, `${call} ${JSON.stringify(expected)}`);
      assert.equal(source.file(), mine, 'none of them changes what is shown');
      const { saveError, saveNotice, checkError } = source.getState();
      assert.deepEqual([saveError, saveNotice, checkError], [call === 'save' ? expected.error : undefined, call === 'save' ? expected.notice : undefined, call === 'refresh' ? expected.error : undefined]);
    }
  });

  it('a drawing that can only be read is not saved, though a copy is', async () => {
    const { at, source, draw } = await board();
    draw();
    at.file = { ...at.file, readOnly: true };
    await source.refresh();
    assert.deepEqual([await source.save(), await source.saveAs()], [{ status: 'refused', reason: 'read-only' }, { status: 'saved' }]);
  });
});

describe('words being typed', () => {
  it('are in what is saved, copied or kept, or nothing is written', async () => {
    const setup = async onAsked => {
      const it = await board();
      const written = [];
      it.draw();
      elsewhere(it.at);
      await it.source.refresh();
      it.at.save = async ({ text }) => { written.push(text); return { status: 'saved', version: 'mine' }; };
      it.at.copy = async ({ text }) => { written.push(text); return { status: 'saved' }; };
      return { ...it, written, page: type(it.source, onAsked) };
    };
    const calls = {
      saveAs: source => source.saveAs(),
      mine: source => answerConflict(source, 'mine'),
      copy: source => answerConflict(source, 'copy'),
      theirs: source => answerConflict(source, 'theirs'),
    };
    const unfinished = { status: 'refused', reason: 'unfinished-text' };
    for (const [name, call] of Object.entries(calls)) {
      const taken = await setup(givesWords);
      assert.ok(['saved', 'settled'].includes((await call(taken.source)).status), name);
      if (name === 'theirs') taken.source.undo();
      assert.match(taken.written[0] ?? taken.source.file(), /"typed"/, name);
      for (const answers of [cannot, () => {}]) {
        const { source, written } = await setup(answers);
        const mine = source.file();
        assert.deepEqual(await call(source), unfinished, name);
        assert.equal(written.length, 0, name);
        assert.equal(source.file(), mine, name);
        assert.equal(source.getState().unsaved, 'in-memory');
      }
    }
  });

  it('are what `force` goes on without, and it gives up nothing else', async () => {
    const forced = {
      save: source => source.save({ skipUnfinishedText: true }),
      saveAs: source => source.saveAs({ skipUnfinishedText: true }),
      mine: source => source.answerConflict(waitingOf(source, 'conflict')[0].id, 'mine', { skipUnfinishedText: true }),
      copy: source => source.answerConflict(waitingOf(source, 'conflict')[0].id, 'copy', { skipUnfinishedText: true }),
    };
    for (const [name, call] of Object.entries(forced)) {
      const it = await board();
      it.draw();
      if (name === 'mine' || name === 'copy') {
        elsewhere(it.at);
        await it.source.refresh();
      }
      const written = [];
      it.at.save = async ({ text }) => { written.push(text); return { status: 'saved', version: 'mine' }; };
      it.at.copy = async ({ text }) => { written.push(text); return { status: 'saved' }; };
      const page = type(it.source, cannot);
      assert.ok(['saved', 'settled'].includes((await call(it.source)).status), name);
      assert.equal(written.length, 1, name);
      assert.equal(it.source.getState().unsaved, 'in-memory', 'the words are still in their field');
      page.say(words);
      page.say({ t: 'typing', isOn: false });
      assert.ok(byId(it.source.getState().drawing, 'typed'), `${name}: and come from there later`);
    }
    const { at, source, draw: change } = await board();
    change();
    elsewhere(at);
    assert.equal((await source.save({ skipUnfinishedText: true })).status, 'conflict');
    const other = await board();
    other.draw();
    other.at.file.readOnly = true;
    await other.source.refresh();
    assert.deepEqual(await other.source.save({ skipUnfinishedText: true }), { status: 'refused', reason: 'read-only' });
  });

  it('that the drawing does not take hold the save up, once', async () => {
    const { at, source, draw } = await board();
    draw();
    const page = type(source, (each, id) => {
      const [op] = words.ops;
      each.say({ ...words, ops: [{ ...op, elements: [{ ...op.elements[0], customData: { all: 'x'.repeat(LIMITS.bytes) } }] }] });
      each.say({ t: 'typing', isOn: false });
      each.say({ t: 'words-taken', id });
    });
    assert.deepEqual(await source.save(), { status: 'refused', reason: 'unfinished-text' });
    assert.equal(page.last('drawing').refused, 'words', 'the page is told, and has them to be copied');
    assert.equal(at.file.version, '1');
    page.send = () => {};
    assert.equal((await source.save({ skipUnfinishedText: true })).status, 'saved');
  });

  it('of a page that goes are missed once, and not waited for', async () => {
    const { source, draw } = await board();
    draw();
    const page = type(source, () => page.leave());
    const from = performance.now();
    assert.deepEqual(await source.save(), { status: 'refused', reason: 'unfinished-text' });
    assert.ok(performance.now() - from < 15, 'at once');
    assert.equal((await source.save()).status, 'saved');
  });

  it('hold up no save that nobody asked for', async () => {
    const { at, source, draw } = await board({ saveMode: 'auto' });
    const page = type(source);
    draw();
    await wait(60);
    assert.equal(byId(JSON.parse(at.file.text), 'login').x, drawn);
    assert.deepEqual([source.getState().saveStatus, source.getState().unsaved, page.last('take-words')], ['dirty', 'in-memory', undefined], 'it is no whole save');
  });
});

describe('an edit answers', () => {
  it('a lock stops agents and removal while the app can still move and style the shape', async () => {
    const { source } = await board();
    source.edit(plan => plan.lock('login'));
    const agent = reader(source, { id: 'ada' });
    assert.equal(agent.edit(plan => plan.move('login', 20, 0)).reason, 'locked');
    assert.equal(source.edit(plan => plan.remove('login')).reason, 'locked');
    assert.equal(source.edit(plan => plan.move('login', 5, 0).style('login', { strokeColor: '#123456' })).status, 'applied');
    const login = byId(source.getState().drawing, 'login');
    assert.deepEqual([login.x, login.strokeColor, login.locked], [5, '#123456', true]);
  });

  it('its status, and a reason when it is refused', async () => {
    const add = (id, fields) => [{ op: 'add', elements: [{ ...shape(id, 'rectangle', 0, 0, 9, 9), ...fields }] }];
    const rows = [
      ['applied', undefined, ({ draw }) => draw()],
      ['unchanged', undefined, ({ source }) => source.apply([])],
      ['unchanged', undefined, ({ source }) => source.undo()],
      ['unchanged', undefined, ({ source }) => source.redo()],
      ['unchanged', undefined, ({ source }) => source.answerAllSuggestions('reject')],
      ['unchanged', undefined, ({ source }) => source.agent({ id: 'ada' }).undo()],
      ['unchanged', undefined, ({ source }) => reader(source, { id: 'ada' }).edit(plan => plan.move('login', 0, 0))],
      ['suggested', undefined, ({ source }) => suggest(source)],
      ['withdrawn', undefined, ({ source }) => { suggest(source); return source.agent({ id: 'ada' }).undo(); }],
      ['refused', 'not-found', ({ source }) => source.edit(plan => plan.move('nobody', 1, 0))],
      ['refused', 'not-found', ({ source }) => source.undo('nobody')],
      ['refused', 'not-found', ({ source }) => source.answerSuggestion('nobody', 'accept')],
      ['refused', 'invalid', ({ source }) => source.apply([{ op: 'paint' }])],
      ['refused', 'too-large', ({ source }) => source.apply(add('big', { customData: { words: 'x'.repeat(LIMITS.bytes) } }))],
      ['refused', 'not-allowed', ({ source }) => {
        const { suggestionId } = suggest(source);
        source.answerSuggestion(suggestionId, 'accept');
        return source.agent({ id: 'ada' }).undo(suggestionId);
      }],
      ['refused', 'changed-since', ({ source }) => {
        const { batchId } = source.apply([{ op: 'update', id: 'login', set: { strokeColor: '#111111' } }]);
        source.apply([{ op: 'update', id: 'login', set: { strokeColor: '#222222' } }], { by: 'person' });
        return source.undo(batchId);
      }],
      ['refused', 'locked', ({ source }) => {
        reader(source, { id: 'ada' }).edit(plan => plan.move('login', 5, 0), { mode: 'direct' });
        source.apply([{ op: 'update', id: 'login', set: { locked: true } }], { by: 'person' });
        return source.agent({ id: 'ada' }).undo();
      }],
    ];
    for (const [status, reason, act] of rows) {
      const it = await board();
      const result = act(it);
      assert.deepEqual([result.status, result.reason], [status, reason], String(act));
      assert.equal(result.problems.length > 0, status === 'refused', String(act));
      assert.equal(result.revision, it.source.getState().revision);
    }
    const { at, source } = await board();
    at.file.readOnly = true;
    await source.refresh();
    assert.equal(draw(source).reason, 'read-only');
  });

  it('to an undo of what somebody went on with, who it was, and goes on with the step before', async () => {
    const { source } = await board();
    source.edit(plan => plan.style('session', { strokeColor: '#111111' }), { by: 'person' });
    source.edit(plan => plan.style('login', { strokeColor: '#111111' }), { by: 'person' });
    reader(source, { id: 'ada', label: 'Ada' }).edit(plan => plan.style('login', { strokeColor: '#222222' }), { mode: 'direct' });
    const { status, problems } = source.undo();
    assert.deepEqual([status, problems[0].by, problems[0].code], ['refused', 'Ada', 'OTHERS_WORK']);
    assert.equal(source.undo().status, 'applied');
    assert.deepEqual(['login', 'session'].map(id => byId(source.getState().drawing, id).strokeColor), ['#222222', byId(flow(), 'session').strokeColor]);
  });

  it('for suggestions accepted together, a step that is taken back whole', async () => {
    const { source } = await board();
    const before = source.file();
    suggest(source);
    reader(source, { id: 'bo' }).edit(plan => plan.style('login', { strokeColor: '#111111' }));
    const { batchId } = source.answerAllSuggestions('accept');
    assert.equal(source.undo(batchId).status, 'applied');
    assert.deepEqual(JSON.parse(source.file()).elements.map(({ x, strokeColor }) => [x, strokeColor]), JSON.parse(before).elements.map(({ x, strokeColor }) => [x, strokeColor]));
  });
});

describe('a revision', () => {
  it('of another run is behind everything in this one', async () => {
    const [one, two] = [(await board()).source, (await board()).source];
    assert.notEqual(one.getState().revision, two.getState().revision);
    const { suggestionId } = suggest(two);
    two.answerSuggestion(suggestionId, 'reject');
    const seen = two.getState().revision;
    draw(two);
    const { read } = two.agent({ id: 'ada' });
    assert.deepEqual([read({ since: one.getState().revision }).reviews.length, read({ since: seen }).reviews.length], [1, 0]);
  });
});

describe('deleting', () => {
  it('answers whether it was done, and leaves all as it was when not', async () => {
    let fails = true;
    const sources = createHuapingSources(key => (key === 'k' ? { load: async () => ({ text: serializeDrawing(flow()), version: '1' }), remove: async () => { if (fails) throw new Error('offline'); } } : null));
    assert.deepEqual(await sources.remove('other'), { status: 'refused', reason: 'not-found' });
    const source = await sources.open('k');
    draw(source);
    assert.deepEqual(await sources.remove('k'), { status: 'failed', error: 'offline' });
    assert.deepEqual([draw(source).status, source.getState().missing], ['applied', undefined]);
    fails = false;
    assert.deepEqual(await sources.remove('k'), { status: 'removed' });
    assert.deepEqual([source.getState().missing, draw(source).reason, await source.save()], ['not-found', 'not-found', { status: 'missing', reason: 'not-found' }]);
  });
});

it('refuses removal without a store operation and keeps the open draft', async () => {
  const sources = createHuapingSources(() => ({ load: async () => ({ drawing: flow(), version: '1' }) }));
  const source = await sources.open('open');
  draw(source);
  for (const key of ['open', 'closed']) assert.deepEqual(await sources.remove(key), { status: 'refused', reason: 'not-supported' });
  assert.equal(sources.peek('open'), source);
  assert.equal(source.getState().unsaved, 'in-memory');
});

it('names only the drawings that closing would lose', async () => {
  const sources = createHuapingSources(key => ({ load: async () => ({ drawing: flow(), version: '1' }), ...(key === 'kept' ? { save: async () => ({ status: 'saved', version: '2' }) } : {}) }));
  draw(await sources.open('kept'));
  assert.deepEqual(await sources.saveAll(), { status: 'safe' });
  draw(await sources.open('draft'));
  assert.deepEqual(await sources.saveAll(), { status: 'would-lose', keys: ['draft'] });
});

it('says that work would be lost, and does not wait for ever, when a store never answers', async () => {
  const sources = createHuapingSources(key => ({ load: async () => ({ drawing: flow(), version: '1' }), save: key === 'silent' ? () => new Promise(() => {}) : async () => ({ status: 'saved', version: '2' }) }));
  for (const key of ['silent', 'other']) draw(await sources.open(key));
  assert.deepEqual(await sources.saveAll(), { status: 'would-lose', keys: ['silent'] });
  assert.equal((await sources.open('other')).getState().saveStatus, 'saved', 'the others are saved all the same');
});

it('says that a save comes by itself: after a change, after a failed try, and no more once it is saved', async () => {
  const { at, source, draw } = await board({ saveMode: 'auto' });
  const planned = () => source.getState().savePlanned;
  assert.equal(planned(), false);
  at.save = async () => ({ status: 'failed', error: 'offline' });
  draw();
  assert.equal(planned(), true);
  await source.save();
  assert.deepEqual([source.getState().saveStatus, planned()], ['failed', true]);
  at.save = null;
  await source.save();
  assert.deepEqual([source.getState().saveStatus, planned()], ['saved', false]);
});

it('what was copied on one board is pasted on another where the system lets no app read its clipboard', async t => {
  setLx({ clipboard: { readText: thrown({ code: 'E_PERMISSION_DENIED' }) } });
  t.after(() => setLx(undefined));
  const serve = async () => {
    const { source } = await board();
    const page = channel();
    source.serve({ role: 'editor' }, page);
    t.after(() => source.close({ force: true }));
    return { source, page };
  };
  const [from, to] = [await serve(), await serve()];
  const answer = async ({ page }) => {
    page.say({ t: 'read-clipboard' });
    await wait(5);
    return page.sent.filter(message => message.t === 'clipboard').pop();
  };
  from.page.say({ t: 'keep-clip', name: 'first', ids: ['login'], isCut: false, isMore: false });
  from.page.say({ t: 'keep-clip', name: 'last', ids: ['session'], isCut: false, isMore: false });
  assert.deepEqual(await answer(to), { t: 'clipboard', text: null, kept: 'last' });
  const before = new Set(to.source.getState().drawing.elements.map(({ id }) => id));
  to.page.say({ t: 'paste-kept', name: 'last', x: 0, y: 900 });
  const made = to.source.getState().drawing.elements.filter(({ id }) => !before.has(id));
  assert.deepEqual(made.map(({ type, originalText }) => originalText ?? type), ['rectangle', byId(from.source.getState().drawing, 'session-text').originalText]);
  setLx({ clipboard: { readText: async () => ({ status: 'ok', text: 'Words' }) } });
  assert.deepEqual(await answer(to), { t: 'clipboard', text: 'Words' });
});

it('what was copied is forgotten when it is gone from the board, and when the board put something else on the clipboard', async t => {
  setLx({ clipboard: { readText: thrown({ code: 'E_PERMISSION_DENIED' }), write: async () => {} } });
  t.after(() => setLx(undefined));
  const { source } = await board();
  const page = channel();
  source.serve({ role: 'editor' }, page);
  t.after(() => source.close({ force: true }));
  const kept = async () => {
    page.say({ t: 'read-clipboard' });
    await wait(5);
    return page.sent.filter(message => message.t === 'clipboard').pop().kept;
  };
  const keep = (name, ids) => page.say({ t: 'keep-clip', name, ids, isCut: false, isMore: false });
  keep('shape', ['login']);
  assert.equal(await kept(), 'shape');
  keep('', []);
  assert.equal(await kept(), undefined);
  keep('shape', ['login']);
  page.say({ t: 'copy-picture', path: 'lx://temp/a.png' });
  await wait(1);
  assert.equal(await kept(), undefined);
  source.apply([{ op: 'delete', ids: ['login'] }]);
  keep('gone', ['login']);
  assert.equal(page.last('clip-kept').name, 'gone', 'a cut that waits hears of it');
  assert.equal(await kept(), undefined);
});

it('a batch that replaces an element and adds one is known when it is sent again after Logic was started anew', async t => {
  const swap = { t: 'ops', id: 'swap', step: 's', at: 1, ops: [{ op: 'delete', ids: ['session'] }, { op: 'add', elements: [shape('session', 'ellipse', 400, 0, 90, 90), shape('extra', 'rectangle', 0, 500, 20, 20)] }] };
  const serve = async options => {
    const { source } = await board(options);
    const page = channel();
    source.serve({ role: 'editor' }, page);
    t.after(() => source.close({ force: true }));
    return { source, page };
  };
  const first = await serve();
  first.page.say(swap);
  const text = serializeDrawing(first.source.getState().drawing);
  const next = await serve({ load: async () => ({ text, version: '2' }) });
  next.source.apply([{ op: 'update', id: 'session', set: { x: 777 } }]);
  next.page.say(swap);
  assert.equal(next.page.last('batch').id, 'swap');
  assert.equal(next.page.sent.some(message => message.refused), false);
  assert.equal(byId(next.source.getState().drawing, 'session').x, 777, 'what was changed since stays');
});

it('a drawing that cannot be opened is in the log also when no board has asked for it, and one that is missing is not', async t => {
  const logged = t.mock.method(console, 'error', () => {});
  const sources = createHuapingSources(key => (key === 'none' ? null : { load: async () => ({ text: '{"type":', version: '1' }) }));
  let shown;
  const page = sources.bind({ update: change => change({}), signal: new AbortController().signal, visible: { watch: () => () => {} } }, (_, state) => { shown = state; });
  await page.show('none');
  assert.deepEqual([shown.status, logged.mock.callCount()], ['missing', 0]);
  await page.show('broken');
  assert.equal(shown.status, 'failed');
  assert.match(String(logged.mock.calls[0].arguments[0]), /"broken" could not be opened/);
});
