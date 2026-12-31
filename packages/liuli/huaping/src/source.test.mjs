import { describe, it } from 'node:test';
import assert from 'node:assert/strict';
import { addOps, copied, deleteOps, lockOps, moveOps, reshapeOps, styleOps } from './edit/edit.ts';
import { attached } from './geometry/binding.ts';
import { roughMeter as meter } from './geometry/text.ts';
import { applyOps, emptyDrawing, parseDrawing, serializeDrawing, sketch } from './schema/index.ts';
import { setLx } from '@lingxia/logic/testing';
import { draftKeyOf } from './source/draft.ts';
import { ghostOf } from './source/ghost.ts';
import { LIMITS } from './source/limits.ts';
import { createHuapingSources, createHuapingTools, deviceSourceOptions, emptyHuapingPageState, fileSourceOptions, readImage } from './source/index.ts';
import { createHuapingSource } from './source/source.ts';
import './testing/awake.mjs';
import { answerConflict, arrowBetween, byId, channel, flow, labeled, reader, run, shape, suggestionsOf, waitingOf } from './testing/make.mjs';

const wait = ms => new Promise(resolve => setTimeout(resolve, ms));
const AGENT = { kind: 'agent', id: 'app/1', label: 'Ada' };

function store(drawing = flow()) {
  const file = { text: serializeDrawing(drawing), version: '1' };
  const saves = [];
  return {
    file, saves,
    load: async () => ({ ...file }),
    save: async ({ text, baseVersion }) => {
      saves.push(text);
      if (baseVersion !== file.version) return { status: 'conflict', remoteVersion: file.version, remoteText: file.text };
      Object.assign(file, { text, version: String(Number(file.version) + 1) });
      return { status: 'saved', version: file.version };
    },
  };
}

function memory() {
  const kept = new Map();
  return { kept, get: async key => kept.get(key), set: async (key, value) => void kept.set(key, value), delete: async key => void kept.delete(key) };
}

/** `file` and `saves` are for the test to look at; a source refuses what it does not know. */
const optionsOf = ({ file, saves, ...options }) => options;

async function opened(options = {}) {
  const source = createHuapingSource(optionsOf({ key: 'k', ...store(), ...options }));
  await source.open();
  return source;
}

const move = (source, id, dx, step) => ({ t: 'ops', id: `${id}${dx}${step}`, step, at: 1, ops: moveOps(source.getState().drawing, [id], dx, 0) });
const xOf = (source, id) => byId(source.getState().drawing, id).x;
const runOf = ({ drawing }) => (({ x, y, points }) => ({ x, y, points }))(byId(drawing, 'arrow'));
const isJoined = ({ drawing }) => attached(byId(drawing, 'arrow'), new Map(drawing.elements.map(element => [element.id, element]))) === byId(drawing, 'arrow');

describe('a page and the source', () => {
  it('stay the same drawing through edits, undo and an agent', async () => {
    const source = await opened();
    const [a, b] = [channel(), channel()];
    source.serve({ role: 'editor' }, a);
    source.serve({ role: 'reader' }, b);
    a.say(move(source, 'login', 40, 's1'));
    reader(source, AGENT).apply([{ op: 'update', id: 'session', set: { strokeColor: '#e03131' } }], { mode: 'direct' });
    a.say(move(source, 'session', 25, 's2'));
    a.say({ t: 'undo' });
    a.say({ t: 'undo' });
    a.say({ t: 'redo' });
    for (const page of [a, b]) {
      let { drawing } = page.sent.find(({ t }) => t === 'drawing');
      for (const message of page.sent.filter(({ t }) => t === 'batch')) drawing = applyOps(drawing, message.ops, { at: message.at, lenient: message.lenient }).drawing;
      assert.deepEqual(drawing, structuredClone(source.getState().drawing));
    }
    assert.equal(xOf(source, 'login'), 40);
    assert.equal(byId(source.getState().drawing, 'session').strokeColor, '#e03131');
  });

  it('a refused edit sends the drawing back; a reader cannot edit', async () => {
    const source = await opened();
    const [editor, reader] = [channel(), channel()];
    source.serve({ role: 'editor' }, editor);
    source.serve({ role: 'reader' }, reader);
    editor.say({ t: 'ops', id: 'bad', step: 's', at: 1, ops: [{ op: 'update', id: 'nobody', set: { x: 1 } }] });
    assert.equal(editor.last('drawing').refused, 'bad');
    assert.equal(editor.last('drawing').problems[0].code, 'NO_ELEMENT');
    const { revision } = source.getState();
    reader.say(move(source, 'login', 9, 's'));
    assert.equal(source.getState().revision, revision);
  });

  it('a read-only drawing takes no edit from anyone', async () => {
    const { load } = store();
    const source = await opened({ load: async () => ({ ...(await load()), readOnly: true }) });
    assert.equal(source.apply([{ op: 'background', color: '#000000' }]).problems[0].code, 'READ_ONLY');
    assert.equal(reader(source, AGENT).apply([]).problems[0].code, 'READ_ONLY');
  });
});

describe('undo', () => {
  it('takes a whole step back at once and leaves an agent’s later change to the same element', async () => {
    const source = await opened();
    const page = channel();
    source.serve({ role: 'editor' }, page);
    page.say(move(source, 'login', 10, 'drag'));
    page.say(move(source, 'login', 11, 'drag'));
    reader(source, AGENT).apply([{ op: 'update', id: 'login', set: { strokeColor: '#e03131' } }], { mode: 'direct' });
    page.say({ t: 'undo' });
    assert.equal(xOf(source, 'login'), 0);
    assert.equal(byId(source.getState().drawing, 'login').strokeColor, '#e03131');
    assert.equal(source.getState().canUndo, false);
    page.say({ t: 'redo' });
    assert.equal(xOf(source, 'login'), 21);
    page.say({ t: 'undo' });
    assert.equal(xOf(source, 'login'), 0);
  });

  it('keeps a field someone changed since', async () => {
    const source = await opened();
    const page = channel();
    source.serve({ role: 'editor' }, page);
    page.say(move(source, 'session', 10, 'a'));
    reader(source, AGENT).apply([{ op: 'update', id: 'session', set: { x: 999 } }], { mode: 'direct' });
    page.say({ t: 'undo' });
    assert.equal(xOf(source, 'session'), 999);
  });

  it('taking back a new shape leaves it where an agent attached an arrow to it since, and says whose that is', async () => {
    const source = await opened();
    const page = channel();
    source.serve({ role: 'editor' }, page);
    page.say({ t: 'ops', id: '1', step: '1', at: 1, ops: addOps(source.getState().drawing, [shape('new', 'ellipse', 0, 300, 50, 50)], meter) });
    reader(source, AGENT).apply([{ op: 'update', id: 'arrow', set: { endBinding: { elementId: 'new', mode: 'orbit', fixedPoint: [0.5001, 0.5001] } } }], { mode: 'direct' });
    page.say({ t: 'undo' });
    assert.equal(byId(source.getState().drawing, 'new').type, 'ellipse');
    assert.equal(byId(source.getState().drawing, 'arrow').endBinding.elementId, 'new');
    assert.deepEqual(page.sent.filter(({ t }) => t === 'problem').map(({ problem }) => [problem.code, problem.by]), [['OTHERS_WORK', AGENT.label]]);
  });

  it('gives back all bonds of what became another kind, went into a new frame, or lost its arrow to a new shape', async () => {
    const source = await opened({ load: async () => ({ drawing: sketch(flow()).frame('area', 'Area', { around: ['login'] }).drawing(), version: '1' }) });
    const now = () => source.getState().drawing;
    const bonds = () => now().elements.map(({ id, type, containerId, frameId, startBinding, endBinding, boundElements }) => [id, type, containerId, frameId, startBinding, endBinding, boundElements]);
    const before = bonds();
    const { endBinding } = byId(now(), 'arrow');
    for (const change of [
      () => reshapeOps(now(), ['login', 'session'], 'ellipse'),
      () => sketch(now()).frame('inner', 'Inner', { around: ['login'] }).ops(),
      () => [{ op: 'add', elements: [shape('new', 'rectangle', 400, 300, 90, 90)] }, { op: 'update', id: 'arrow', set: { endBinding: { ...endBinding, elementId: 'new' } } }],
    ]) {
      assert.deepEqual(source.apply(change(), { by: 'person' }).problems, []);
      const after = bonds();
      source.undo();
      assert.deepEqual(bonds(), before);
      source.redo();
      assert.deepEqual(bonds(), after);
      source.undo();
    }
  });

  it('of a shape leaves the words someone put on it since', async () => {
    const source = await opened();
    source.apply(addOps(source.getState().drawing, [shape('new', 'rectangle', 0, 300, 150, 80)], meter), { by: 'person' });
    reader(source, { id: AGENT.id, label: AGENT.label }).edit(plan => plan.setText('new', 'Hello'), { mode: 'direct' });
    const { missed } = source.undo();
    assert.deepEqual([missed.code, missed.by], ['WORDS_STAY', AGENT.label]);
    const left = source.getState().drawing.elements.filter(({ id }) => !byId(flow(), id));
    assert.deepEqual(left.map(({ text, containerId }) => [text, containerId]), [['Hello', null]]);
    source.redo();
    assert.ok(byId(source.getState().drawing, 'new'));
  });

  it('of a shape put around words that were there says nothing of them, nor does the redo of taking it off', async () => {
    const source = await opened();
    source.edit(plan => plan.text('old-text', 'Plan', [60, 330]), { by: 'person' });
    const box = shape('box', 'rectangle', 0, 300, 150, 80);
    source.apply([{ op: 'add', elements: [box] }, { op: 'update', id: 'old-text', set: { containerId: 'box' } }], { by: 'person' });
    assert.equal(source.undo().missed, undefined);
    source.redo();
    source.apply([{ op: 'update', id: 'old-text', set: { containerId: null } }, { op: 'delete', ids: ['box'] }], { by: 'person' });
    source.undo();
    assert.equal(source.redo().missed, undefined);
  });
});

describe('an agent of the app’s own', () => {
  it('suggests with the calls of a sketch, and hears what is wrong with them', async () => {
    const source = await opened();
    const ada = reader(source, { id: 'ada', label: 'Ada' });
    const { suggestionId } = ada.edit(plan => plan.setText('login', 'Sign in'), { note: 'As it is called' });
    const [waiting] = suggestionsOf(source);
    assert.deepEqual([waiting.id, waiting.note, waiting.origin], [suggestionId, 'As it is called', { kind: 'agent', id: 'ada', label: 'Ada' }]);
    assert.equal(ada.edit(plan => plan.setText('nobody', 'x')).problems[0].code, 'NO_ELEMENT');
    assert.throws(() => source.agent({ label: 'Ada' }), /has an id of its own/);
  });
});

describe('a file', () => {
  const textOf = (elements, indent) => JSON.stringify({ type: 'excalidraw', version: 2, elements, appState: { viewBackgroundColor: '#ffffff' }, files: {} }, null, indent);

  it('is saved with the indentation it was loaded with, a new one with two spaces', async () => {
    for (const [text, line] of [[textOf(flow().elements), /^\{"type"/], [textOf(flow().elements, 4), /^\{\n {4}"type"/], [textOf(flow().elements, '\t'), /^\{\n\t"type"/], ['', /^\{\n {2}"type"/]]) {
      const saved = [];
      const source = createHuapingSource({ key: 'k', load: async () => ({ text, version: '1' }), save: async ({ text: next }) => { saved.push(next); return { status: 'saved', version: String(saved.length + 1) }; } });
      await source.open();
      for (let i = 0; i < 2; i++) {
        source.edit(plan => plan.text(`t${i}`, 'More', [0, 500 + i * 40]));
        await source.save();
      }
      assert.equal(saved.length, 2);
      for (const each of [...saved, source.file()]) assert.match(each, line);
      await source.close();
    }
  });

  it('over the limits says so from the start, and what is in it is still changed and taken off', async () => {
    const elements = Array.from({ length: LIMITS.elements + 1 }, (_, i) => shape(`s${i}`, 'rectangle', i * 10, 0, 9, 9));
    const source = createHuapingSource({ key: 'k', load: async () => ({ text: textOf(elements), version: '1' }) });
    await source.open();
    const page = channel();
    source.serve({ role: 'editor' }, page);
    assert.ok(page.sent.some(({ t, state }) => t === 'state' && state.isTooLarge));
    assert.deepEqual(source.edit(plan => plan.move('s0', 5, 5).remove('s1')).problems, []);
    assert.equal(source.edit(plan => plan.text('more', 'x', [0, 0]).text('most', 'x', [0, 0])).problems[0].code, 'TOO_LARGE');
    await source.close({ force: true });
  });
});

describe('an arrow whose shapes were moved by two', () => {
  it('stays on both when one of them takes a step back, and is just as it was when the other did nothing', async () => {
    const source = await opened();
    const before = runOf(source.getState());
    source.apply(moveOps(source.getState().drawing, ['login'], 0, -300), { by: 'person' });
    source.undo();
    assert.deepEqual(runOf(source.getState()), before);
    source.redo();
    reader(source, AGENT).apply(moveOps(source.getState().drawing, ['session'], 300, 400), { mode: 'direct' });
    source.undo();
    assert.equal(byId(source.getState().drawing, 'login').y, 0);
    assert.ok(isJoined(source.getState()));
  });

  it('stays on both when a suggestion for one is accepted, as the page showed it', async () => {
    const source = await opened();
    const page = channel();
    source.serve({ role: 'editor' }, page);
    reader(source, AGENT).apply(moveOps(source.getState().drawing, ['login'], 0, -300));
    source.apply(moveOps(source.getState().drawing, ['session'], 300, 400), { by: 'person' });
    const { drawing } = source.getState();
    const shown = ghostOf(drawing, suggestionsOf(source)[0]).put.find(({ id }) => id === 'arrow');
    source.answerAllSuggestions('accept');
    assert.ok(isJoined(source.getState()));
    assert.deepEqual(runOf(source.getState()), runOf({ drawing: { elements: [shown] } }));
    const copy = page.sent.filter(({ t }) => t === 'batch').reduce((now, { ops, at, lenient }) => applyOps(now, ops, { at, lenient }).drawing, page.sent[0].drawing);
    assert.deepEqual(copy.elements, structuredClone(source.getState().drawing.elements));
  });
});

describe('an arrow taken off its shapes, then moved by another', () => {
  it('goes back to them when it is put back on them', async () => {
    const source = await opened();
    source.apply(moveOps(source.getState().drawing, ['arrow'], 0, 200), { by: 'person' });
    reader(source, AGENT).apply(moveOps(source.getState().drawing, ['arrow'], 0, 200), { mode: 'direct' });
    source.undo();
    const { drawing } = source.getState();
    assert.deepEqual([byId(drawing, 'arrow').startBinding.elementId, byId(drawing, 'arrow').endBinding.elementId], ['login', 'session']);
    assert.ok(isJoined(source.getState()));
    assert.deepEqual(runOf(source.getState()), runOf({ drawing: flow() }));
  });
});

describe('agents', () => {
  it('suggest by default; the person’s answer lands and is reported', async () => {
    const source = await opened();
    const agent = reader(source, AGENT);
    const { suggestionId } = agent.apply([{ op: 'update', id: 'login', set: { x: 5 } }]);
    assert.equal(xOf(source, 'login'), 0);
    source.answerSuggestion(suggestionId, 'accept');
    assert.equal(xOf(source, 'login'), 5);
    const second = agent.apply([{ op: 'update', id: 'login', set: { x: 6 } }]);
    source.answerSuggestion(second.suggestionId, 'reject');
    assert.equal(xOf(source, 'login'), 5);
    assert.deepEqual(agent.read().reviews.map(({ suggestionId, outcome }) => [suggestionId, outcome]), [[suggestionId, 'accepted'], [second.suggestionId, 'rejected']]);
    assert.deepEqual(source.agent({ ...AGENT, id: 'app/2' }).read().reviews, []);
  });

  it('wait when they touch what the person has selected', async () => {
    const source = await opened();
    const page = channel();
    source.serve({ role: 'editor' }, page);
    page.say({ t: 'select', ids: ['login'] });
    const held = reader(source, AGENT).apply([{ op: 'update', id: 'login', set: { x: 5 } }], { mode: 'direct' });
    assert.deepEqual([held.status, held.downgraded, page.last('suggestions').added[0].downgraded], ['suggested', 'selected', 'selected']);
    assert.equal(reader(source, AGENT).apply([{ op: 'update', id: 'session', set: { x: 5 } }], { mode: 'direct' }).suggestionId, undefined);
  });

  it('wait for the words, the letters and the place in the order of what is selected too', async () => {
    const source = await opened();
    const page = channel();
    source.serve({ role: 'editor' }, page);
    page.say({ t: 'select', ids: ['login'] });
    const direct = op => reader(source, AGENT).apply([op], { mode: 'direct' });
    assert.ok(direct({ op: 'update', id: 'login-text', set: { fontSize: 40 } }).suggestionId);
    assert.ok(direct({ op: 'delete', ids: ['login-text'] }).suggestionId);
    assert.ok(direct({ op: 'reorder', ids: ['login'], after: 'session' }).suggestionId);
    assert.equal(direct({ op: 'reorder', ids: ['session'], after: null }).suggestionId, undefined);
  });

  it('an accepted suggestion is the person’s own step, taken back and brought again', async () => {
    const source = await opened();
    const agent = reader(source, AGENT);
    agent.apply([{ op: 'update', id: 'login', set: { x: 5 } }]);
    const { suggestionId } = agent.apply([{ op: 'update', id: 'session', set: { x: 900 } }]);
    source.answerAllSuggestions('accept');
    assert.deepEqual([xOf(source, 'login'), xOf(source, 'session'), suggestionsOf(source).length], [5, 900, 0]);
    assert.equal(source.getState().canUndo, true);
    source.undo();
    assert.deepEqual([xOf(source, 'login'), xOf(source, 'session')], [0, 400]);
    assert.ok(agent.read().reviews.some(each => each.suggestionId === suggestionId && each.outcome === 'reopened'));
    source.redo();
    assert.deepEqual([xOf(source, 'login'), xOf(source, 'session')], [5, 900]);
    const third = agent.apply([{ op: 'update', id: 'session', set: { x: 950 } }]);
    source.answerSuggestion(third.suggestionId, 'accept');
    assert.equal(agent.undo(third.suggestionId).problems[0].code, 'BAD_OP');
    assert.deepEqual([xOf(source, 'login'), xOf(source, 'session')], [5, 950]);
  });

  it('undo gives back the place of a line whose points were put in order on the way in', async () => {
    const source = await opened();
    const before = runOf(source.getState());
    reader(source, AGENT).apply([{ op: 'update', id: 'arrow', set: { points: [[5, 5], [50, 50]] } }], { mode: 'direct' });
    assert.notDeepEqual(runOf(source.getState()), before);
    source.agent(AGENT).undo();
    assert.deepEqual(runOf(source.getState()), before);
  });

  it('hear of each suggestion that was undone and brought back, also of several in one step', async () => {
    const source = await opened();
    const [ada, bo] = [reader(source, AGENT), reader(source, { ...AGENT, id: 'app/2' })];
    const { suggestionId } = ada.apply([{ op: 'update', id: 'login', set: { x: 5 } }, { op: 'update', id: 'session', set: { x: 5 } }]);
    source.answerSuggestion(suggestionId, 'accept', { only: ['login'] });
    source.undo();
    source.redo();
    assert.deepEqual(ada.read().reviews.map(({ outcome, elementIds }) => [outcome, elementIds]), ['accepted', 'reopened', 'accepted'].map(outcome => [outcome, ['login']]));
    source.answerAllSuggestions('reject');
    const from = source.getState().revision;
    ada.apply([{ op: 'update', id: 'login', set: { y: 5 } }]);
    bo.apply([{ op: 'update', id: 'session', set: { y: 5 } }]);
    source.answerAllSuggestions('accept');
    source.undo();
    source.redo();
    for (const agent of [ada, bo]) assert.deepEqual(agent.read({ since: from }).reviews.map(({ outcome }) => outcome), ['accepted', 'reopened', 'accepted']);
    assert.equal(bo.undo().status, 'unchanged', 'the step is the person’s');
  });

  it('undo only their own', async () => {
    const source = await opened();
    reader(source, AGENT).apply([{ op: 'update', id: 'login', set: { x: 5 } }], { mode: 'direct' });
    assert.equal(source.agent({ ...AGENT, id: 'app/2' }).undo().status, 'unchanged');
    source.agent(AGENT).undo();
    assert.equal(xOf(source, 'login'), 0);
  });
});

it('a batch that puts another kind of element in the place of one it deletes goes in', async () => {
  const source = await opened();
  const page = channel();
  source.serve({ role: 'editor' }, page);
  page.say({ t: 'ops', id: 'swap', step: 's', at: 1, ops: [{ op: 'delete', ids: ['session'] }, { op: 'add', elements: [shape('session', 'ellipse', 400, 0, 90, 90)] }] });
  assert.equal(byId(source.getState().drawing, 'session').type, 'ellipse');
});

describe('a page whose connection broke', () => {
  it('learns what had landed, and what it sends again lands once', async () => {
    const source = await opened();
    const page = channel();
    source.serve({ role: 'editor' }, page);
    const first = move(source, 'login', 10, 'a');
    page.say(first);
    page.leave();
    const again = channel();
    source.serve({ role: 'editor' }, again);
    assert.deepEqual(again.last('drawing').landed, [first.id]);
    again.say(first);
    assert.equal(xOf(source, 'login'), 10);
  });

  it('brings all it drew, field by field where others changed the same, and is told only what it did to something gone', async () => {
    const source = await opened();
    // The page's own copy goes on from what it saw last.
    let mine = source.getState().drawing;
    const drawn = [];
    const draw = ops => { drawn.push(ops); mine = run(mine, ops); };
    draw(moveOps(mine, ['login'], 0, 200));
    draw(sketch(mine).shape('next', 'rectangle', [800, 0, 120, 60], { text: 'Next' }).arrow('on', 'login', 'next').ops());
    draw(styleOps(mine, ['session'], { strokeColor: '#e03131' }));
    draw([...styleOps(mine, ['session'], { opacity: 50 }), ...sketch(mine).shape('last', 'ellipse', [800, 300, 90, 90]).ops()]);
    const agent = reader(source, AGENT);
    agent.apply(styleOps(source.getState().drawing, ['login'], { backgroundColor: '#a5d8ff' }), { mode: 'direct' });
    agent.apply(moveOps(source.getState().drawing, ['login'], 50, 0), { mode: 'direct' });
    agent.apply(deleteOps(source.getState().drawing, ['session']), { mode: 'direct' });
    const page = channel();
    source.serve({ role: 'editor' }, page);
    drawn.forEach((ops, i) => page.say({ t: 'ops', id: `${i}`, step: `${i}`, at: 1, ops }));
    const { drawing } = source.getState();
    const { x, y, backgroundColor } = byId(drawing, 'login');
    assert.deepEqual([x, y, backgroundColor], [50, 200, '#a5d8ff']);
    assert.deepEqual(['next', 'next-text', 'on', 'last', 'session'].map(id => byId(drawing, id) !== undefined), [true, true, true, true, false]);
    const all = new Map(drawing.elements.map(element => [element.id, element]));
    assert.equal(attached(byId(drawing, 'on'), all), byId(drawing, 'on'), 'its new arrow starts where the shape is now');
    assert.deepEqual(page.sent.filter(({ refused }) => refused).map(({ refused, problems }) => [refused, problems[0].elementId]), [['2', 'session']]);
    assert.equal(page.last('problem').problem.elementId, 'session');
  });
});

describe('a value no file or message holds', () => {
  it('is refused by name, wherever it is put', async () => {
    const source = await opened();
    const { revision } = source.getState();
    for (const [value, words] of [[new Date(), /customData\.list\[0\] is a Date/], [NaN, /is NaN/], [new Map(), /is a Map/], [() => 1, /is a function/], [Array.from({ length: 70 }).reduce(inner => ({ inner }), 1), /goes too deep/]]) {
      const customData = { list: [value] };
      for (const op of [{ op: 'update', id: 'login', set: { customData } }, { op: 'add', elements: [{ ...shape('new', 'rectangle', 0, 0, 9, 9), customData }] }]) {
        const { problems: [problem] } = source.apply([op]);
        assert.match(problem.message, words);
        assert.equal(problem.elementId, op.id ?? 'new');
      }
    }
    assert.match(source.apply([{ op: 'add-files', files: { f1: { id: 'f1', mimeType: 'image/png', dataURL: 'data:,', created: new Date() } } }]).problems[0].message, /f1\.created is a Date/);
    assert.equal(source.getState().revision, revision);
    assert.deepEqual(source.apply([{ op: 'update', id: 'login', set: { customData: { left: undefined, list: [null, 'x'] } } }]).problems, []);
  });
});

describe('a large batch in pieces', () => {
  const image = { ...shape('pic', 'rectangle', 0, 300, 90, 90), type: 'image', fileId: 'f1', status: 'saved', scale: [1, 1], crop: null };
  const opsOf = (id, dataURL) => [{ op: 'add-files', files: { f1: { id: 'f1', mimeType: 'image/png', dataURL, created: 1 } } }, { op: 'add', elements: [{ ...image, id }] }];
  const cutUp = (ops, size) => { const text = JSON.stringify(ops); return Array.from({ length: Math.ceil(text.length / size) }, (_, i) => text.slice(i * size, (i + 1) * size)); };
  const piece = (id, data) => ({ t: 'piece', batch: id, data });
  const end = id => ({ t: 'ops', id, step: id, at: 1, ops: [] });

  it('lands as one, and leaves nothing of one that was never finished', async () => {
    const source = await opened();
    const cut = channel();
    source.serve({ role: 'editor' }, cut);
    cut.say(piece('a', '[{"op":'));
    cut.leave();
    const page = channel();
    source.serve({ role: 'editor' }, page);
    page.say(piece('a', '[{"op":"add"'));
    const pieces = cutUp(opsOf('b', 'data:image/png;base64,BBCC'), 100);
    for (const data of pieces) page.say(piece('b', data));
    assert.equal(page.sent.filter(({ t }) => t === 'taken').length, pieces.length + 1);
    assert.deepEqual(source.getState().drawing.files, {});
    const { revision } = source.getState();
    page.say(end('b'));
    assert.equal(source.getState().revision, revision + 1);
    assert.equal(source.getState().drawing.files.f1.dataURL, 'data:image/png;base64,BBCC');
  });

  it('is refused when it is too much for the drawing, and none of it stays', async () => {
    const source = await opened();
    const page = channel();
    source.serve({ role: 'editor' }, page);
    for (const data of cutUp(opsOf('a', 'A'.repeat(11_000_000)), 1_000_000)) page.say(piece('a', data));
    page.say(end('a'));
    assert.deepEqual([page.last('drawing').refused, page.last('drawing').problems[0].code], ['a', 'TOO_LARGE']);
    assert.deepEqual(source.getState().drawing.files, {});
  });
});

describe('a large drawing on its way to a page', () => {
  const pen = i => ({ ...shape(`p${i}`, 'rectangle', i, 0, 9, 9), customData: { note: '画'.repeat(3_000) } });
  const large = async () => {
    const source = await opened();
    const { problems } = source.apply([{ op: 'add', elements: Array.from({ length: 200 }, (_, i) => pen(i)) }, { op: 'add-files', files: { f1: { id: 'f1', mimeType: 'image/png', dataURL: `data:,${'A'.repeat(300_000)}`, created: 1 } } }]);
    assert.deepEqual(problems, []);
    return source;
  };
  // A page that does not listen yet holds 1 MiB, two bytes a character.
  const isTooMuch = page => page.sent.reduce((sum, message) => sum + JSON.stringify(message).length * 2, 0) >= 1_048_576;
  const joined = pieces => JSON.parse(pieces.map(({ data }) => data).join(''));

  it('goes in pieces as the page takes them, with what is said meanwhile behind it', async () => {
    const source = await large();
    const page = channel({ isSilent: true });
    source.serve({ role: 'editor' }, page);
    assert.ok(!isTooMuch(page));
    assert.equal(page.last('drawing'), undefined);
    source.apply([{ op: 'delete', ids: ['p0'] }]);
    for (let asked = 0; asked < page.sent.filter(({ t }) => t === 'piece').length; asked += 1) page.say({ t: 'taken' });
    const pieces = page.sent.filter(({ t }) => t === 'piece');
    const { t, drawing } = joined(pieces.slice(0, pieces.findIndex(({ isLast }) => isLast) + 1));
    assert.equal(t, 'drawing');
    assert.ok(drawing.elements.some(({ id }) => id === 'p0'), 'as it was before what came meanwhile');
    assert.deepEqual(drawing.files, source.getState().drawing.files);
    const said = page.sent.map(({ t: kind }) => kind);
    assert.ok(said.indexOf('suggestions') > said.lastIndexOf('piece', said.indexOf('suggestions')));
    assert.ok(said.includes('batch') || pieces.filter(({ isLast }) => isLast).length > 1);
  });

  it('is so for a large suggestion that waits, too, and each suggestion is sent once', async () => {
    const source = await opened();
    const page = channel();
    source.serve({ role: 'editor' }, page);
    const agent = reader(source, { id: 'a' });
    const image = { ...shape('pic', 'rectangle', 0, 300, 90, 90), type: 'image', fileId: 'f1', status: 'saved', scale: [1, 1], crop: null };
    const { suggestionId } = agent.apply([{ op: 'add-files', files: { f1: { id: 'f1', mimeType: 'image/png', dataURL: `data:,${'A'.repeat(900_000)}`, created: 1 } } }, { op: 'add', elements: [image] }]);
    agent.apply([{ op: 'delete', ids: ['arrow'] }]);
    assert.deepEqual(page.sent.filter(({ t }) => t === 'suggestions').map(({ added, gone }) => [added.length, gone]), [[0, 'all'], [1, []], [1, []]]);
    source.answerSuggestion(suggestionId, 'reject');
    assert.deepEqual([page.last('suggestions').added, page.last('suggestions').gone], [[], [suggestionId]]);
    source.undo();
    assert.equal(page.last('suggestions').added[0].id, suggestionId);
    const late = channel({ isSilent: true });
    source.serve({ role: 'reader' }, late);
    assert.ok(!isTooMuch(late));
  });
});

it('a note put on by an agent or the app bears its day, and so does a copy', async () => {
  const source = await opened();
  const before = Date.now();
  const note = (id, x, more) => ({ ...shape(id, 'stickynote', x, 400, 150, 150), ...more });
  source.edit(plan => plan.shape('mine', 'stickynote', [0, 400, 150, 150]));
  reader(source, { id: 'a' }).apply([{ op: 'add', elements: [note('theirs', 300), note('old', 600, { created: 5 }), note('undated', 900, { version: 4 })] }], { mode: 'direct' });
  const now = () => source.getState().drawing;
  assert.ok(byId(now(), 'mine').created >= before && byId(now(), 'theirs').created >= before);
  assert.deepEqual([byId(now(), 'old').created, byId(now(), 'undated').created], [5, null]);
  const copies = copied(now().elements, ['old'], 10, 10);
  source.apply([{ op: 'add', elements: copies }]);
  assert.ok(byId(now(), copies[0].id).created >= before);
});

describe('pictures', () => {
  const picked = (id, bytes = 10, more = {}) => ({ id, mimeType: 'image/png', dataUrl: `data:image/png;base64,${'A'.repeat(bytes)}`, width: 400, height: 200, ...more });
  const pick = async answer => {
    const source = await opened({ pickImage: async () => { if (answer instanceof Error) throw answer; return answer; } });
    const page = channel();
    source.serve({ role: 'editor' }, page);
    page.say({ t: 'pick-image', x: 100, y: 100, most: 200 });
    await wait(5);
    return { source, page };
  };

  it('go in at a size that fits, and the page selects them', async () => {
    const { source, page } = await pick(picked('one'));
    const image = byId(source.getState().drawing, page.last('added').ids[0]);
    assert.deepEqual([image.x, image.y, image.width, image.height], [0, 50, 200, 100]);
  });

  it('that are too large, broken or cannot be had say so on the page', async () => {
    assert.equal((await pick(picked('big', LIMITS.pictureBytes))).page.last('problem').problem.code, 'PICTURE_TOO_LARGE');
    assert.equal((await pick(picked('flat', 10, { height: 0 }))).page.last('problem').problem.code, 'BAD_PICTURE');
    assert.equal((await pick(new Error('no access'))).page.last('problem').problem.code, 'BAD_PICTURE');
    assert.equal((await pick(null)).page.last('problem'), undefined);
  });
});

describe('saving', () => {
  it('writes the file, and what is drawn meanwhile stays unsaved', async () => {
    const disk = store();
    let release;
    const source = await opened({ ...disk, save: async request => { await new Promise(resolve => (release = resolve)); return disk.save(request); } });
    source.apply([{ op: 'background', color: '#fffce8' }]);
    const saving = source.save();
    await wait(1);
    source.apply([{ op: 'background', color: '#f8f9fa' }]);
    release();
    await saving;
    assert.equal(source.getState().saveStatus, 'dirty');
    assert.equal(parseDrawing(disk.file.text).drawing.appState.viewBackgroundColor, '#fffce8');
  });

  it('a conflict waits for the person: mine, theirs or a copy', async () => {
    for (const choice of ['mine', 'theirs', 'copy']) {
      const disk = store();
      const copies = [];
      const source = await opened({ ...disk, saveAs: async ({ text }) => (copies.push(text), { status: 'saved' }) });
      Object.assign(disk.file, { version: '9', text: serializeDrawing(emptyDrawing()) });
      source.apply([{ op: 'background', color: '#fffce8' }]);
      assert.equal((await source.save()).status, 'conflict');
      assert.equal((await source.save()).status, 'conflict');
      assert.equal(disk.saves.length, 1, 'nothing saves until they choose');
      await answerConflict(source, choice);
      assert.equal(source.getState().saveStatus, 'saved');
      assert.equal(source.getState().drawing.elements.length, choice === 'mine' ? 5 : 0);
      assert.equal(copies.length, choice === 'copy' ? 1 : 0);
      assert.equal(parseDrawing(disk.file.text).drawing.elements.length, choice === 'mine' ? 5 : 0);
    }
  });

  it('a copy misses nothing: what is drawn while it is written keeps the question open', async () => {
    const disk = store();
    let source;
    source = await opened({ ...disk, saveAs: async () => { source.apply([{ op: 'update', id: 'login', set: { x: 33 } }]); return { status: 'saved' }; } });
    disk.file.version = '9';
    source.apply([{ op: 'background', color: '#fffce8' }]);
    await source.save();
    assert.deepEqual(await answerConflict(source, 'copy'), { status: 'refused', reason: 'edited-meanwhile' });
    assert.deepEqual([source.getState().saveStatus, xOf(source, 'login')], ['conflict', 33]);
  });

  it('a copy that cannot be written says why and keeps the question open', async () => {
    const disk = store();
    const source = await opened({ ...disk, saveAs: async () => { throw new Error('disk full'); } });
    disk.file.version = '9';
    source.apply([{ op: 'background', color: '#fffce8' }]);
    await source.save();
    assert.deepEqual(await answerConflict(source, 'copy'), { status: 'failed', error: 'disk full' });
    assert.equal(source.getState().saveStatus, 'conflict');
  });

  it('that says its version is read again only when that is another one', async () => {
    const file = store();
    let reads = 0;
    let readOnly = false;
    const source = await opened({ ...optionsOf(file), load: async () => { reads += 1; return file.load(); }, getVersion: async () => ({ version: file.file.version, readOnly }) });
    assert.deepEqual([await source.refresh(), reads], [{ status: 'unchanged' }, 1]);
    readOnly = true;
    await source.refresh();
    assert.deepEqual([source.getState().readOnly, reads], [true, 1]);
    Object.assign(file.file, { text: serializeDrawing(emptyDrawing()), version: '7' });
    assert.deepEqual([await source.refresh(), reads, source.getState().drawing.elements.length], [{ status: 'reloaded' }, 2, 0]);
  });

  it('looks at the store again: takes what is newer, and asks when both changed', async () => {
    const disk = store();
    const source = await opened(disk);
    assert.deepEqual(await source.refresh(), { status: 'unchanged' });
    Object.assign(disk.file, { version: '5', text: serializeDrawing(emptyDrawing()) });
    assert.deepEqual(await source.refresh(), { status: 'reloaded' });
    assert.equal(source.getState().drawing.elements.length, 0);
    source.apply([{ op: 'background', color: '#fffce8' }]);
    disk.file.version = '6';
    assert.equal((await source.refresh()).status, 'conflict');
    assert.equal(source.getState().saveStatus, 'conflict');
  });

  it('an element that cannot be read is told, and stays in the file where it was', async () => {
    const disk = store();
    const file = JSON.parse(disk.file.text);
    const long = { id: 'long', type: 'line', x: 0, y: 0, points: [[0, 0], [90_000, 0]], more: 1 };
    file.elements.splice(1, 0, long);
    file.files.odd = { url: 'https://example.com/a.png' };
    file.elements.push({ ...shape('pic', 'image', 0, 0, 9, 9), fileId: 'odd', status: 'saved', scale: [1, 1], crop: null });
    disk.file.text = JSON.stringify(file);
    const source = await opened(disk);
    const page = channel();
    source.serve({ role: 'editor' }, page);
    assert.equal(page.last('state').state.unreadable, 1);
    source.apply([{ op: 'background', color: '#fffce8' }]);
    await source.save();
    const saved = JSON.parse(disk.file.text);
    assert.deepEqual([saved.elements[1], saved.files.odd], [long, file.files.odd]);
    assert.equal('unreadElements' in saved, false);
  });

  it('a step can be taken back on a drawing over the limit', async () => {
    const big = run(emptyDrawing(), [{ op: 'add', elements: [shape('a', 'rectangle', 0, 0, 50, 50), { ...shape('b', 'rectangle', 0, 0, 50, 50), customData: 'x'.repeat(LIMITS.bytes) }] }]);
    const source = await opened(store(big));
    source.serve({ role: 'editor' }, channel());
    const page = channel();
    source.serve({ role: 'editor' }, page);
    page.say({ t: 'ops', id: '1', step: '1', at: 1, ops: [{ op: 'delete', ids: ['a'] }] });
    source.undo();
    assert.ok(byId(source.getState().drawing, 'a'));
  });

  it('a failure keeps the draft and says why', async () => {
    const source = await opened({ save: async () => { throw new Error('offline'); } });
    source.apply([{ op: 'background', color: '#fffce8' }]);
    await source.save();
    assert.deepEqual([source.getState().saveStatus, source.getState().saveError], ['failed', 'offline']);
  });

  it('auto-save tries again by itself, and says it has not saved until it has', async () => {
    let tries = 0;
    const source = await opened({ saveMode: 'auto', save: async () => (++tries < 2 ? { status: 'failed', error: 'offline' } : { status: 'saved', version: '2' }) });
    source.apply([{ op: 'background', color: '#fffce8' }]);
    await source.save();
    const seen = [];
    const saved = new Promise(resolve => source.subscribe(({ saveStatus }) => { seen.push(saveStatus); if (saveStatus === 'saved') resolve(); }));
    source.apply([{ op: 'background', color: '#ffffff' }]);
    await saved;
    assert.deepEqual([...new Set(seen)], ['failed', 'saved']);
    assert.equal(tries, 2);
    await source.close();
  });

  it('auto-save waits for a pause, whoever drew, and saves on leaving', async () => {
    const disk = store();
    const source = await opened({ ...disk, saveMode: 'auto' });
    reader(source, AGENT).apply([{ op: 'background', color: '#fffce8' }], { mode: 'direct' });
    assert.equal(disk.saves.length, 0);
    await wait(1700);
    assert.equal(disk.saves.length, 1);
    const page = channel();
    source.serve({ role: 'editor' }, page);
    page.say(move(source, 'login', 5, 'a'));
    page.leave();
    await wait(20);
    assert.equal(disk.saves.length, 2);
  });

  it('a draft survives a crash, and goes once saved', async () => {
    const [disk, storage] = [store(), memory()];
    const source = await opened({ ...disk, storage });
    source.apply([{ op: 'update', id: 'login', set: { x: 77 } }]);
    await wait(500);
    const next = await opened({ ...disk, storage });
    assert.equal(xOf(next, 'login'), 77);
    assert.equal(next.getState().saveStatus, 'dirty');
    await next.save();
    await wait(5);
    assert.equal(storage.kept.size, 0);
  });

  it('a draft a crash left is saved by itself where drawings are, once the person keeps it', async () => {
    const [disk, storage] = [store(), memory()];
    storage.kept.set(draftKeyOf('k'), { drawing: run(flow(), [{ op: 'update', id: 'login', set: { x: 77 } }]), baseVersion: '1' });
    const source = await opened({ ...disk, storage, saveMode: 'auto' });
    await wait(1700);
    assert.deepEqual([disk.saves.length, source.getState().saveStatus], [0, 'dirty']);
    await source.answerRestoredDraft(waitingOf(source, 'restored-draft')[0].id, 'keep');
    await wait(1700);
    assert.deepEqual([disk.saves.length, source.getState().saveStatus, storage.kept.size], [1, 'saved', 0]);
  });

  it('a draft the device does not take is said, and what was in it is not claimed to be there', async () => {
    const storage = { ...memory(), set: async () => { throw new Error('full'); } };
    let isOffline = true;
    const disk = store();
    const sources = createHuapingSources(() => optionsOf({ ...disk, storage, save: async request => (isOffline ? { status: 'failed', error: 'offline' } : disk.save(request)) }));
    const source = await sources.open('k');
    const page = channel();
    source.serve({ role: 'editor' }, page);
    page.say(move(source, 'login', 5, 'a'));
    await wait(500);
    const { doing, error } = source.getState().draftError;
    assert.deepEqual([doing, /could not be kept on the device: full/.test(error), page.last('state').state.draft, source.getState().unsaved], ['writing', true, 'failed', 'in-memory']);
    assert.equal((await source.close()).status, 'failed');
    assert.equal(await sources.open('k'), source, 'it is still there, with what was drawn');
    isOffline = false;
    await source.save();
    await wait(5);
    assert.equal(source.getState().draftError, undefined, 'saved, it needs no draft');
  });

  it('a slow device never ends with a draft older than what was saved', async () => {
    const [disk, storage] = [store(), memory()];
    const calls = [];
    const source = await opened({ ...disk, storage: { ...storage, set: async (key, value) => { if (key === draftKeyOf('k')) { calls.push('set'); await wait(300); calls.push('was set'); } await storage.set(key, value); } } });
    source.apply([{ op: 'update', id: 'login', set: { x: 1 } }]);
    await wait(500);
    source.apply([{ op: 'update', id: 'login', set: { x: 2 } }]);
    assert.deepEqual(calls, ['set'], 'the draft is still on its way');
    await source.save();
    await wait(500);
    assert.deepEqual([calls, storage.kept.size], [['set', 'was set'], 0]);
  });
});

describe('sources', () => {
  it('save what is left when one is closed, and read it anew when it is opened again', async () => {
    const disk = store();
    const sources = createHuapingSources(() => optionsOf({ ...disk, saveMode: 'auto' }));
    const source = await sources.open('k');
    source.apply([{ op: 'update', id: 'login', set: { x: 12 } }]);
    void source.close();
    assert.equal(sources.peek('k'), undefined);
    const again = await sources.open('k');
    assert.notEqual(again, source);
    assert.equal(xOf(again, 'login'), 12);
    assert.equal(source.apply([{ op: 'background', color: '#000000' }]).problems[0].code, 'NOT_OPEN');
  });

  it('keep an unsaved draft of one closed without auto-save, and nothing of one removed', async () => {
    const [disk, storage] = [store(), memory()];
    const sources = createHuapingSources(() => optionsOf({ ...disk, storage, remove: async () => {} }));
    const source = await sources.open('k');
    source.apply([{ op: 'update', id: 'login', set: { x: 12 } }]);
    await source.close();
    const again = await sources.open('k');
    assert.deepEqual([xOf(again, 'login'), again.getState().saveStatus], [12, 'dirty']);
    const page = channel();
    again.serve({ role: 'editor' }, page);
    await sources.remove('k');
    await page.closed;
    assert.equal(storage.kept.size, 0);
    assert.equal(disk.saves.length, 0);
  });

  it('take a page’s batch once, also when the drawing was closed and opened before the page heard', async () => {
    const sources = createHuapingSources(() => optionsOf({ ...store(), saveMode: 'auto' }));
    const page = channel();
    const source = await sources.open('k');
    source.serve({ role: 'editor' }, page);
    const batch = { t: 'ops', id: 'a', step: 'a', at: 1, ops: [{ op: 'add', elements: [shape('box', 'rectangle', 0, 300, 90, 90)] }] };
    page.say(batch);
    await source.close();
    const back = channel();
    (await sources.open('k')).serve({ role: 'editor' }, back);
    assert.deepEqual(back.last('drawing').landed, ['a']);
    back.say(batch);
    assert.equal(back.sent.some(({ refused }) => refused), false);
  });

  it('of two over one storage only one keeps the draft of a key at a time', async () => {
    const storage = memory();
    const [notes, plans] = [createHuapingSources(() => ({ storage })), createHuapingSources(() => ({ storage, remove: async () => {} }))];
    const first = await notes.open('k');
    await assert.rejects(plans.open('k'), /"k" is already open .* one namespace: give each a prefix .* "notes\/k"/);
    assert.ok(await plans.open('other'));
    await first.close();
    assert.ok(await plans.open('k'));
    await plans.remove('k');
    assert.ok(await notes.open('k'));
  });

  it('take no edit and save nothing before the stored drawing is there', async () => {
    const disk = store();
    const source = createHuapingSource(optionsOf({ key: 'k', ...disk }));
    assert.equal(source.apply([{ op: 'background', color: '#000000' }]).problems[0].code, 'NOT_OPEN');
    assert.equal((await source.save()).status, 'missing');
    assert.equal(disk.saves.length, 0);
  });

  it('share one draft per key, retry a failed load, and refuse an unknown key', async () => {
    let fails = true;
    const sources = createHuapingSources(key => (key === 'k' ? { load: async () => { if (fails) throw new Error('no network'); return { text: '', version: '1' }; } } : null));
    await assert.rejects(sources.open('k'), /no network/);
    fails = false;
    const [one, two] = await Promise.all([sources.open('k'), sources.open('k')]);
    assert.equal(one, two);
    assert.equal(sources.peek('k'), one);
    const page = channel();
    sources.serve({ drawing: 'other' }, page);
    assert.equal((await page.closed).error.code, 'E_NOT_FOUND');
  });

  it('refuse an option or an answer that would lose the drawing, in words that say what to write', async () => {
    const take = options => createHuapingSource({ key: 'k', ...options });
    assert.throws(() => take({ onSave: async () => {} }), /no option "onSave".*save/);
    assert.throws(() => take({ saveMode: 'auto' }), /needs a `save`/);
    await assert.rejects(take({ load: async () => undefined }).open(), /`load` must answer \{ text, version \}/);
    await assert.rejects(take({ load: async () => ({ text: '', version: 3 }) }).open(), /`version` as a string, not number/);
    const source = await opened({ save: async () => ({ ok: true }) });
    source.apply([{ op: 'background', color: '#fffce8' }]);
    const { status, error } = await source.save();
    assert.equal(status, 'failed');
    assert.match(error, /`save` must answer \{ status: 'saved', version \}/);
    assert.equal(source.getState().saveStatus, 'failed', 'the draft is still there to save');
  });

  it('close a page that names no drawing with a word on what is missing', async () => {
    const page = channel();
    createHuapingSources(() => ({})).serve({}, page);
    const { error } = await page.closed;
    assert.deepEqual([error.code, /drawingKey/.test(error.message)], ['E_INVALID_ARG', true]);
  });

  it('see that a drawing may no longer be changed, though it is the same version', async () => {
    const disk = store();
    let readOnly = false;
    const source = await opened({ ...disk, load: async () => ({ ...disk.file, readOnly }) });
    readOnly = true;
    assert.deepEqual(await source.refresh(), { status: 'unchanged' });
    assert.equal(source.getState().readOnly, true);
  });

  it('tell a page how its drawing stands until the page goes', async () => {
    const disk = store();
    const sources = createHuapingSources(key => (key === 'k' ? optionsOf(disk) : null));
    const data = { shown: emptyHuapingPageState() };
    const gone = new AbortController();
    let look = () => {};
    let watching = true;
    const page = { update: recipe => recipe(data), signal: gone.signal, visible: { watch: callback => { look = callback; return () => (watching = false); } } };
    const binding = sources.bind(page, (draft, shown) => void (draft.shown = shown));
    assert.equal(await binding.show('other'), null);
    assert.deepEqual([data.shown.status, data.shown.missing], ['missing', 'not-found']);
    const source = await binding.show('k');
    assert.deepEqual([data.shown.status, data.shown.saveStatus, data.shown.waitingCount, data.shown.unsaved], ['ready', 'saved', 0, 'none']);
    reader(source, AGENT).apply(moveOps(source.getState().drawing, ['login'], 9, 0));
    assert.deepEqual([data.shown.waitingCount, data.shown.suggestionCount, data.shown.unsaved], [1, 1, 'in-memory']);
    Object.assign(disk.file, { version: '2', text: serializeDrawing(emptyDrawing()) });
    look(false);
    look(true);
    await wait(1);
    assert.equal(source.getState().drawing.elements.length, 0, 'coming back looks at the store');
    gone.abort();
    const { revision } = data.shown;
    source.apply([{ op: 'background', color: '#fffce8' }]);
    assert.deepEqual([data.shown.revision, watching], [revision, false]);
  });

  it('that goes out of sight or is left has what was drawn kept at once, and then what its board still held', async () => {
    const held = { op: 'add', elements: [shape('typed', 'rectangle', 0, 300, 90, 90)] };
    for (const saveMode of ['manual', 'auto']) for (const goes of ['hidden', 'left']) {
      const [disk, storage] = [store(), memory()];
      const sources = createHuapingSources(() => optionsOf({ ...disk, saveMode, storage }));
      let look = () => {};
      const gone = new AbortController();
      const source = await sources.bind({ update: () => {}, signal: gone.signal, visible: { watch: callback => { look = callback; return () => {}; } } }, () => {}).show('k');
      const board = channel({ isSilent: true });
      sources.serve({ role: 'editor', drawing: 'k' }, board);
      await wait(1);
      board.say(move(source, 'login', 10, 'a'));
      if (goes === 'hidden') {
        look(false);
        await wait(1);
      } else {
        board.leave();
        gone.abort();
        await wait(1);
      }
      const isThere = part => (saveMode === 'auto' ? disk.file.text : JSON.stringify([...storage.kept])).includes(part);
      assert.ok(saveMode === 'auto' ? disk.saves.length === 1 : storage.kept.size > 0, `${saveMode}, ${goes}`);
      assert.equal(disk.saves.length, saveMode === 'auto' ? 1 : 0, 'a drawing saved by hand is not saved');
      if (goes === 'left') continue;
      board.say({ t: 'ops', id: 'words', step: 'w', at: 1, ops: [held] });
      board.say({ t: 'words-taken', id: board.last('take-words').id });
      await wait(1);
      assert.ok(isThere('typed'), `${saveMode}: what was typed is there too`);
    }
  });

  it('that goes out of sight while a save is slow has the words its board still held saved right behind it', async () => {
    const [disk, ends] = [store(), []];
    const sources = createHuapingSources(() => optionsOf({ ...disk, saveMode: 'auto', save: async given => { await new Promise(resolve => ends.push(resolve)); return disk.save(given); } }));
    let look = () => {};
    const source = await sources.bind({ update: () => {}, signal: new AbortController().signal, visible: { watch: callback => { look = callback; return () => {}; } } }, () => {}).show('k');
    const board = channel({ isSilent: true });
    sources.serve({ role: 'editor', drawing: 'k' }, board);
    await wait(1);
    board.say(move(source, 'login', 10, 'a'));
    look(false);
    board.say({ t: 'ops', id: 'words', step: 'w', at: 1, ops: [{ op: 'add', elements: [shape('typed', 'rectangle', 0, 300, 90, 90)] }] });
    board.say({ t: 'words-taken', id: board.last('take-words').id });
    await wait(1);
    ends.shift()();
    await wait(1);
    ends.shift()?.();
    await wait(1);
    assert.ok(disk.file.text.includes('typed'));
  });

  it('that goes out of sight while a picture is being read has the words its board held saved at once, and the picture when it is there', async () => {
    let give;
    setLx({ media: { imageInfo: () => new Promise(resolve => (give = () => resolve({ width: 10, height: 10, type: 'image/png' }))) }, fs: { file: () => ({ bytes: async () => new Uint8Array(4), base64: async () => 'AAAA' }) } });
    const disk = store();
    const sources = createHuapingSources(() => optionsOf({ ...disk, saveMode: 'auto' }));
    let look = () => {};
    await sources.bind({ update: () => {}, signal: new AbortController().signal, visible: { watch: callback => { look = callback; return () => {}; } } }, () => {}).show('k');
    const board = channel({ isSilent: true });
    sources.serve({ role: 'editor', drawing: 'k' }, board);
    await wait(1);
    board.say({ t: 'pick-image', x: 0, y: 0, most: 100, id: 'p', files: [{ path: 'a', name: 'a.png', type: 'image/png', size: 4 }] });
    await wait(1);
    look(false);
    board.say({ t: 'ops', id: 'words', step: 'w', at: 1, ops: [{ op: 'add', elements: [shape('typed', 'rectangle', 0, 300, 90, 90)] }] });
    board.say({ t: 'words-taken', id: board.last('take-words').id });
    await wait(5);
    assert.deepEqual([disk.file.text.includes('typed'), disk.file.text.includes('"image"')], [true, false]);
    give();
    for (let i = 0; i < 400 && !disk.file.text.includes('"image"'); i++) await wait(5);
    assert.ok(disk.file.text.includes('"image"'));
    setLx(undefined);
  });

  it('open and save a file the person picked', async () => {
    const disk = { text: serializeDrawing(flow()), version: 'a' };
    const file = {
      readText: async () => ({ ...disk, writable: true }),
      write: async (text, { baseVersion }) => {
        if (baseVersion !== disk.version) return { outcome: 'conflict', version: disk.version };
        Object.assign(disk, { text, version: `${disk.version}a` });
        return { outcome: 'saved', version: disk.version };
      },
    };
    const source = createHuapingSource({ ...fileSourceOptions(file, { saveMode: 'manual' }), key: 'k' });
    await source.open();
    source.apply([{ op: 'background', color: '#fffce8' }]);
    assert.deepEqual(await source.save(), { status: 'saved', version: 'aa' });
    disk.version = 'z';
    source.apply([{ op: 'background', color: '#f8f9fa' }]);
    assert.equal((await source.save()).status, 'conflict');
    assert.equal(waitingOf(source, 'conflict')[0].remoteVersion, 'z');
  });

  it('a file that is no drawing closes the page’s channel with that code', async () => {
    const sources = createHuapingSources(() => ({ load: async () => ({ text: '{}', version: '1' }) }));
    const page = channel();
    sources.serve({ drawing: 'k' }, page);
    assert.equal((await page.closed).error.code, 'NOT_A_DRAWING');
  });
});

describe('a source only boards opened', () => {
  /** Waits that end when the test says so, by their length. */
  const clock = t => {
    const { timeout } = AbortSignal;
    const waits = [];
    AbortSignal.timeout = ms => {
      const controller = new AbortController();
      waits.push({ ms, end: () => controller.abort() });
      return controller.signal;
    };
    t.after(() => { AbortSignal.timeout = timeout; });
    return { pass: async ms => { for (const each of waits.splice(0).filter(each => each.ms === ms || (waits.push(each), false))) each.end(); await wait(2); } };
  };
  const MINUTE = 60_000;
  const setup = (options = {}) => {
    const disk = store();
    let loads = 0;
    const sources = createHuapingSources(key => (key === 'k' ? optionsOf({ ...disk, load: async () => { loads += 1; return disk.load(); }, ...options }) : null));
    const visit = async () => {
      const page = channel();
      sources.serve({ drawing: 'k', role: 'editor' }, page);
      await wait(2);
      return page;
    };
    const leave = async page => { page.leave(); await wait(2); };
    return { disk, sources, visit, leave, loads: () => loads };
  };
  const pageOf = () => {
    const gone = new AbortController();
    const data = {};
    return { page: { signal: gone.signal, update: change => change(data), visible: { watch: () => () => {} } }, end: () => gone.abort() };
  };

  it('ends a minute after the last one left, and opening it again loads anew', async t => {
    const time = clock(t);
    const { visit, leave, loads } = setup();
    const [one, two] = [await visit(), await visit()];
    await leave(one);
    await time.pass(MINUTE);
    await leave(await visit());
    assert.equal(loads(), 1, 'the other board is still there');
    await leave(two);
    await leave(await visit());
    assert.equal(loads(), 1, 'a visit within the minute finds it open');
    await time.pass(MINUTE);
    await leave(await visit());
    assert.equal(loads(), 2);
  });

  it('stays while a change is unsaved or a suggestion waits', async t => {
    const time = clock(t);
    const { disk, visit, leave, loads } = setup();
    const board = await visit();
    board.say({ t: 'ops', id: 'a', step: 's', at: 1, ops: [{ op: 'update', id: 'login', set: { x: 9 } }] });
    await leave(board);
    await time.pass(MINUTE);
    const next = await visit();
    assert.equal(loads(), 1);
    next.say({ t: 'save', id: 'now' });
    await wait(5);
    assert.equal(disk.saves.length, 1);
    await leave(next);
    await time.pass(MINUTE);
    await visit();
    assert.equal(loads(), 2);
  });

  it('stays when the app has it, and ends when the app says so', async t => {
    const time = clock(t);
    const { sources, visit, leave, loads } = setup();
    await leave(await visit());
    const source = await sources.open('k');
    await time.pass(MINUTE);
    assert.equal(sources.peek('k'), source);
    sources.release('k');
    await time.pass(MINUTE);
    assert.equal(sources.peek('k'), undefined, 'to look at it does not keep it');
    assert.equal(loads(), 1);
  });

  it('stays while a page is bound to it', async t => {
    const time = clock(t);
    const { sources, visit, leave, loads } = setup();
    const { page, end } = pageOf();
    await sources.bind(page, () => {}).show('k');
    await time.pass(MINUTE);
    await leave(await visit());
    assert.equal(loads(), 1);
    end();
    await time.pass(MINUTE);
    await visit();
    assert.equal(loads(), 2);
  });

  it('is not kept by an agent that looked at it, but by what it suggested', async t => {
    const time = clock(t);
    const { sources, visit, leave, loads } = setup();
    const tools = createHuapingTools({ drawings: sources, list: () => [{ key: 'k', title: 'Plan' }] });
    const use = (name, args) => tools.find(tool => tool.name === name).run({ key: 'k', ...args }, { caller: { appId: 'app' }, conversation: '1' });
    assert.equal((await use('huaping_read')).status, 'ok');
    await time.pass(MINUTE);
    await use('huaping_read');
    assert.equal(loads(), 2);
    await use('huaping_edit', { edits: [{ do: 'delete', ids: ['arrow'] }] });
    await time.pass(MINUTE);
    const board = await visit();
    assert.equal(loads(), 2);
    board.say({ t: 'review', id: board.last('suggestions').added[0].id, answer: 'reject' });
    await leave(board);
    await time.pass(MINUTE);
    await visit();
    assert.equal(loads(), 3);
  });
});

describe('a drawing the store does not have', () => {
  const answers = { null: async () => null, 'an error with that code': async () => { throw Object.assign(new Error('gone'), { code: 'E_NOT_FOUND' }); } };
  for (const [what, load] of Object.entries(answers))
    it(`is missing on a board, in a title bar and for the app: ${what}`, async () => {
      const sources = createHuapingSources(() => ({ load }));
      assert.equal(await sources.open('k'), null);
      assert.equal(sources.peek('k'), undefined);
      const board = channel();
      sources.serve({ drawing: 'k' }, board);
      assert.equal((await board.closed).error.code, 'E_NOT_FOUND');
      const data = {};
      await sources.bind({ signal: new AbortController().signal, update: change => change(data), visible: { watch: () => () => {} } }, (page, drawing) => { page.shown = drawing; }).show('k');
      assert.equal(data.shown.status, 'missing');
    });

  for (const [what, load] of Object.entries({ answer: async () => ({ missing: 'access-revoked' }), error: async () => { throw Object.assign(new Error(), { code: 'E_NOT_FOUND', reason: 'accessRevoked' }); } }))
    it(`reports lost access in the title bar and rejects an open: ${what}`, async () => {
      const sources = createHuapingSources(() => ({ load }));
      await assert.rejects(sources.open('file'), { reason: 'accessRevoked' });
      const data = {};
      const binding = sources.bind({ signal: new AbortController().signal, update: change => change(data) }, (page, drawing) => { page.shown = drawing; });
      assert.equal(await binding.show('file'), null);
      assert.deepEqual([data.shown.status, data.shown.missing, data.shown.error], ['missing', 'access-revoked', undefined]);
    });

  it('while it is open keeps the drawing and says so', async () => {
    const disk = store();
    let isThere = true;
    const source = await opened({ ...disk, load: async () => (isThere ? disk.load() : null) });
    isThere = false;
    assert.deepEqual(await source.refresh(), { status: 'missing', reason: 'not-found' });
    assert.deepEqual([xOf(source, 'login'), source.getState().missing], [0, 'not-found']);
  });
});

describe('a change made as the person', () => {
  it('is their own step for undo, which passes over the app’s', async () => {
    const source = await opened();
    source.edit(plan => plan.move('login', 10, 0), { by: 'person' });
    source.apply(moveOps(source.getState().drawing, ['session'], 10, 0), { by: 'person' });
    source.edit(plan => plan.style('login', { strokeColor: '#1971c2' }));
    source.undo();
    assert.deepEqual([xOf(source, 'login'), xOf(source, 'session')], [10, 400]);
    source.undo();
    assert.deepEqual([xOf(source, 'login'), byId(source.getState().drawing, 'login').strokeColor], [0, '#1971c2']);
    assert.throws(() => source.apply([], { by: 'user' }), /TypeError.*'app', 'person', not "user"/);
    assert.throws(() => source.apply([], { kind: 'agent', id: 'ada' }), /takes `base` and `by`, not "kind"/, 'an agent acts through `agent()`');
  });
});

describe('a mistake in the app', () => {
  it('is named: a wrong suggestion, a save mode there is not, a conflict nobody can look up', async () => {
    const source = await opened();
    for (const action of ['accept', 'reject']) assert.match(source.answerSuggestion('nope', action).problems[0].message, /There is no suggestion "nope"/);
    assert.equal(source.answerAllSuggestions('accept').status, 'unchanged', 'all of none is fine');
    assert.throws(() => createHuapingSource({ key: 'k', saveMode: 'always', save: async () => {} }), /`saveMode` is 'auto' or 'manual', not "always"/);
    await assert.rejects(createHuapingSources(async () => ({})).open('k'), /TypeError.*must answer at once.*in `load`/);
    const bare = createHuapingSource({ key: 'k', save: async () => ({ status: 'conflict' }) });
    await bare.open();
    bare.apply([{ op: 'background', color: '#fffce8' }]);
    const { status, error } = await bare.save();
    assert.equal(status, 'failed');
    assert.match(error, /needs a `load`/);
  });
});

describe('what the page is told', () => {
  it('a save is answered once everything before it is stored, and when it is not', async () => {
    let fails = false;
    const source = await opened({ save: async () => (fails ? { status: 'failed', error: 'offline' } : { status: 'saved', version: '2' }) });
    const page = channel();
    source.serve({ role: 'editor' }, page);
    page.say({ t: 'save' });
    await wait(5);
    assert.equal(page.last('save-result').saved, true, 'nothing to save is saved');
    fails = true;
    page.say(move(source, 'login', 10, 'a'));
    page.say({ t: 'save' });
    await wait(5);
    assert.equal(page.last('save-result').saved, false);
  });

  it('a suggestion that no longer fits, a copy that failed and a stored file nobody can read are problems', async () => {
    const source = await opened({ save: async () => ({ status: 'conflict', remoteVersion: '9', remoteText: 'not a file' }), saveAs: async () => { throw new Error('no room'); } });
    const page = channel();
    source.serve({ role: 'editor' }, page);
    const { suggestionId } = reader(source, { id: 'a' }).apply([{ op: 'add', elements: [shape('wide', 'rectangle', 0, 0, 9, 9)] }]);
    let room = LIMITS.bytes;
    while (source.apply([{ op: 'add', elements: [{ ...shape('full', 'rectangle', 0, 0, 9, 9), customData: { words: 'x'.repeat(room) } }] }]).problems.length) room -= 500;
    page.say({ t: 'review', id: suggestionId, answer: 'accept' });
    assert.equal(page.last('problem').problem.code, 'TOO_LARGE');
    await source.save();
    const { conflictId: id } = page.last('state').state;
    page.say({ t: 'answer-conflict', id, answer: 'copy' });
    await wait(5);
    assert.equal(page.last('problem').problem.code, 'COPY_FAILED');
    page.say({ t: 'answer-conflict', id, answer: 'theirs' });
    await wait(5);
    assert.equal(page.last('problem').problem.code, 'NOT_A_DRAWING');
    assert.equal(source.getState().saveStatus, 'conflict');
  });

  it('a copy asked for twice is written once', async () => {
    let copies = 0;
    const source = await opened({ save: async () => ({ status: 'conflict', remoteVersion: '9', remoteText: '' }), saveAs: async () => { copies += 1; await wait(5); return { status: 'saved' }; } });
    source.apply([{ op: 'delete', ids: ['arrow'] }]);
    await source.save();
    await Promise.all([answerConflict(source, 'copy'), answerConflict(source, 'copy')]);
    assert.equal(copies, 1);
  });

  it('a removed drawing is gone, with no draft left by a last save that failed', async () => {
    const kept = new Map();
    const storage = { get: async key => kept.get(key), set: async (key, value) => void kept.set(key, value), delete: async key => void kept.delete(key) };
    const drawings = createHuapingSources(() => ({ storage, remove: async () => {}, saveMode: 'auto', save: async () => { await wait(10); return { status: 'failed', error: 'offline' }; } }));
    const source = await drawings.open('a');
    source.apply([{ op: 'add', elements: [shape('one', 'rectangle', 0, 0, 9, 9)] }]);
    void source.close();
    await drawings.remove('a');
    await wait(20);
    assert.equal(kept.size, 0);
    const again = await drawings.open('a');
    const page = channel();
    let why;
    const { close } = page;
    page.close = error => { why = error; close?.call(page, error); };
    again.serve({ role: 'reader' }, page);
    await drawings.remove('a');
    assert.equal(why.code, 'E_NOT_FOUND');
  });
});

/** Runs `work` with `console.error` kept, and gives what was written there. */
async function reported(work) {
  const { error } = console;
  const lines = [];
  console.error = (...args) => void lines.push(args.map(String).join(' '));
  try {
    await work();
  } finally {
    console.error = error;
  }
  return lines.join('\n');
}

/** A store whose answers wait until the test lets them go. */
function slowStore() {
  const kept = store();
  const held = [];
  const gate = () => new Promise(resolve => held.push(resolve));
  return { ...kept, held, release: async () => { held.shift()(); await wait(2); }, gate };
}

describe('what happens while the store is slow', () => {
  it('an older answer to a refresh does not replace what was saved meanwhile', async () => {
    const kept = slowStore();
    let isSlow = false;
    const source = await opened({ save: kept.save, load: async () => {
      const answer = { ...kept.file };
      if (isSlow) await kept.gate();
      return answer;
    } });
    isSlow = true;
    source.apply(moveOps(source.getState().drawing, ['login'], 70, 0));
    const looking = source.refresh();
    assert.equal((await source.save()).status, 'saved');
    await kept.release();
    assert.deepEqual(await looking, { status: 'unchanged' });
    assert.equal(xOf(source, 'login'), 70);
    assert.equal(source.getState().conflict, undefined);
    source.apply(moveOps(source.getState().drawing, ['login'], 5, 0));
    assert.equal((await source.save()).status, 'saved');
  });

  it('what is drawn during the last save of a close is saved too', async () => {
    const kept = slowStore();
    const source = await opened({ ...store(), load: kept.load, saveMode: 'auto', save: async request => { await kept.gate(); return kept.save(request); } });
    source.apply(moveOps(source.getState().drawing, ['login'], 10, 0));
    const closing = source.close();
    await wait(2);
    source.apply(moveOps(source.getState().drawing, ['login'], 20, 0));
    await kept.release();
    await kept.release();
    await closing;
    assert.equal(byId(parseDrawing(kept.file.text).drawing, 'login').x, 30);
  });

  it('a close that would lose what was drawn does not end the source, unless it is forced to', async () => {
    const sources = createHuapingSources(() => optionsOf({ ...store(), saveMode: 'auto', save: async () => ({ status: 'failed', error: 'offline' }) }));
    const source = await sources.open('k');
    source.apply(moveOps(source.getState().drawing, ['login'], 10, 0));
    assert.deepEqual(await source.close(), { status: 'failed', error: 'offline' });
    assert.equal(xOf(await sources.open('k'), 'login'), 10);
    assert.deepEqual(await source.close({ force: true }), { status: 'closed' });
    assert.equal(sources.peek('k'), undefined);
    assert.equal(source.apply([]).problems.length, 1);
  });

  it('a page’s save is answered with its id, and only when what it had drawn is stored', async () => {
    const kept = slowStore();
    const source = await opened({ load: kept.load, save: async request => { await kept.gate(); return kept.save(request); } });
    const page = channel();
    source.serve({ role: 'editor' }, page);
    page.say(move(source, 'login', 10, 'a'));
    page.say({ t: 'save', id: 'first' });
    await wait(1);
    page.say(move(source, 'login', 20, 'b'));
    page.say({ t: 'save', id: 'second' });
    await kept.release();
    assert.ok(!page.sent.some(({ t, id }) => t === 'save-result' && id === 'second'), 'the first write did not hold the second edit');
    await kept.release();
    assert.deepEqual(page.sent.filter(({ t }) => t === 'save-result').map(({ id, saved }) => [id, saved]), [['first', true], ['second', true]]);
    assert.equal(byId(parseDrawing(kept.file.text).drawing, 'login').x, 30);
  });
});

describe('an edit that changes nothing', () => {
  it('leaves the revision and the draft as they were, and still answers the page', async () => {
    const source = await opened();
    const page = channel();
    source.serve({ role: 'editor' }, page);
    const { revision } = source.getState();
    const result = source.apply([{ op: 'update', id: 'login', set: { x: 0 } }]);
    assert.deepEqual(result, { status: 'unchanged', revision, problems: [] });
    page.say({ t: 'ops', id: 'same', step: 's', at: 1, ops: [{ op: 'update', id: 'login', set: { x: 0 } }] });
    assert.deepEqual([page.last('batch').id, page.last('batch').ops], ['same', []]);
    const state = source.getState();
    assert.deepEqual([state.revision, state.saveStatus, state.canUndo], [revision, 'saved', false]);
  });
});

describe('a subscriber that throws', () => {
  it('is reported, and neither the change nor the other subscribers miss anything', async () => {
    const source = await opened();
    let heard = 0;
    source.subscribe(() => { throw new Error('broken listener'); });
    source.subscribe(() => heard++);
    const said = await reported(() => assert.deepEqual(source.apply(moveOps(source.getState().drawing, ['login'], 5, 0)).problems, []));
    assert.match(said, /broken listener/);
    assert.ok(heard > 0);
    assert.equal(xOf(source, 'login'), 5);
  });
});

describe('the steps a person can take back', () => {
  it('are counted as steps, however many batches one came in', async () => {
    const source = await opened();
    const page = channel();
    source.serve({ role: 'editor' }, page);
    page.say(move(source, 'session', 9, 'first'));
    for (let i = 0; i < 260; i++) page.say(move(source, 'login', 1, 'slide').id ? { ...move(source, 'login', 1, 'slide'), id: `b${i}` } : null);
    assert.equal(xOf(source, 'login'), 260);
    page.say({ t: 'undo' });
    assert.equal(xOf(source, 'login'), 0);
    page.say({ t: 'undo' });
    assert.equal(xOf(source, 'session'), 400);
  });

  it('take away what was put there though it was locked since', async () => {
    const source = await opened();
    const { batchId } = source.apply(addOps(source.getState().drawing, [shape('new', 'rectangle', 0, 300, 50, 50)], meter));
    source.apply(lockOps(source.getState().drawing, ['new'], true));
    source.undo(batchId);
    assert.equal(byId(source.getState().drawing, 'new'), undefined);
  });

  it('of a large drawing are taken back in one go', async () => {
    const many = run(emptyDrawing(), addOps(emptyDrawing(), Array.from({ length: 1_500 }, (_, i) => shape(`e${i}`, 'rectangle', (i % 50) * 120, Math.floor(i / 50) * 90, 100, 60)), meter));
    const source = await opened(store(many));
    const all = many.elements.map(({ id }) => id);
    source.apply(moveOps(many, all, 10, 0), { by: 'person' });
    const before = process.cpuUsage();
    source.undo();
    const { user, system } = process.cpuUsage(before);
    assert.equal(xOf(source, 'e0'), 0);
    // Element by element this took seconds.
    assert.ok((user + system) / 1_000 < 1_000, `${(user + system) / 1_000} ms`);
  });
});

describe('a drawing over the limit', () => {
  it('can be moved, locked and made smaller, but takes nothing more', async () => {
    const filled = run(flow(), [{ op: 'update', id: 'session', set: { customData: { fill: 'x'.repeat(LIMITS.bytes) } } }]);
    const source = await opened(store(filled));
    const now = () => source.getState().drawing;
    assert.deepEqual(source.apply(moveOps(now(), ['login'], 12_345, 0)).problems, []);
    assert.deepEqual(source.apply(lockOps(now(), ['login'], true)).problems, []);
    assert.equal(source.apply([{ op: 'update', id: 'login-text', set: { originalText: 'Login and more', text: 'Login and more' } }]).problems[0].code, 'TOO_LARGE');
    assert.equal(source.apply(addOps(now(), [shape('one', 'rectangle', 0, 300, 50, 50)], meter)).problems[0].code, 'TOO_LARGE');
    assert.deepEqual(source.apply([{ op: 'delete', ids: ['arrow'] }]).problems, []);
  });
});

describe('an answer there is not', () => {
  it('is an error that names those there are, and settles nothing', async () => {
    const disk = store();
    const source = await opened(disk);
    reader(source, AGENT).apply([{ op: 'background', color: '#fffce8' }]);
    assert.throws(() => source.answerAllSuggestions('approve'), /TypeError.*'accept', 'reject', not "approve"/);
    assert.equal(suggestionsOf(source).length, 1);
    disk.file.version = '2';
    source.apply([{ op: 'update', id: 'login', set: { x: 5 } }]);
    await source.save();
    await assert.rejects(answerConflict(source, 'yours'), /TypeError.*'mine', 'theirs', 'copy', not "yours"/);
    assert.deepEqual([source.getState().saveStatus, xOf(source, 'login')], ['conflict', 5]);
  });
});

describe('source.edit', () => {
  it('makes an element anew under its id, as another kind and on top', async () => {
    const source = await opened();
    const kinds = () => source.getState().drawing.elements.map(({ id, type }) => `${id} ${type}`);
    const before = kinds();
    const { problems } = source.edit(plan => plan.remove('login').shape('login', 'ellipse', [0, 0, 90, 90]).remove('session-text').text('session-text', 'Again', [500, 300]), { by: 'person' });
    assert.deepEqual(problems, []);
    assert.deepEqual(kinds(), ['session rectangle', 'arrow arrow', 'login ellipse', 'session-text text']);
    source.undo();
    assert.deepEqual(kinds(), before);
  });

  it('changes what is there with the calls of a sketch, as one step', async () => {
    const source = await opened();
    const { batchId, problems } = source.edit(plan => plan.move('login', 0, 120).setText('login', 'Sign in').shape('db', 'rectangle', { place: { side: 'bottom', of: 'session' } }, { text: 'Database' }).arrow('reads', 'session', 'db'));
    assert.deepEqual(problems, []);
    const { drawing } = source.getState();
    assert.deepEqual([byId(drawing, 'login').y, byId(drawing, 'login-text').originalText, byId(drawing, 'reads').endBinding.elementId], [120, 'Sign in', 'db']);
    source.undo(batchId);
    assert.deepEqual([byId(source.getState().drawing, 'login').y, byId(source.getState().drawing, 'db')], [0, undefined]);
  });

  it('refuses a bad arrangement as a whole and lets the person take back an accepted arrangement', async () => {
    const source = await opened();
    const failed = source.edit(plan => plan.move('login', 20, 0).align('session', 'up'));
    assert.equal(failed.status, 'refused');
    assert.match(failed.problems[0].message, /align/);
    const agent = reader(source, AGENT);
    const { suggestionId } = agent.edit(plan => plan.align(['login', 'session'], 'right'));
    assert.equal(source.answerSuggestion(suggestionId, 'accept').status, 'applied');
    assert.equal(byId(source.getState().drawing, 'login').x, 400);
    source.undo();
    assert.equal(byId(source.getState().drawing, 'login').x, 0);
  });

  it('names an id that is gone, changes nothing, and lets the app’s own mistakes through', async () => {
    const source = await opened();
    const { revision } = source.getState();
    const { problems } = source.edit(plan => plan.move('login', 5, 5).move('nobody', 1, 1));
    assert.deepEqual(problems.map(({ code, elementId }) => [code, elementId]), [['NO_ELEMENT', 'nobody']]);
    assert.equal(source.getState().revision, revision);
    assert.throws(() => source.edit(() => { throw new RangeError('mine'); }), RangeError);
    assert.throws(() => source.edit(async plan => plan.move('login', 1, 1)), /cannot wait/);
  });
});

describe('a conflict the store only names', () => {
  it('is looked up with `load`', async () => {
    const kept = store();
    const source = await opened({ load: kept.load, save: async ({ baseVersion }) => (baseVersion === kept.file.version ? { status: 'saved', version: 'next' } : { status: 'conflict' }) });
    const theirs = run(flow(), moveOps(flow(), ['login'], 500, 0));
    Object.assign(kept.file, { text: serializeDrawing(theirs), version: '7' });
    source.apply(moveOps(source.getState().drawing, ['login'], 1, 0));
    assert.equal((await source.save()).status, 'conflict');
    await answerConflict(source, 'theirs');
    assert.equal(xOf(source, 'login'), 500);
  });
});

describe('a new drawing from a template', () => {
  for (const [what, load] of Object.entries({ null: async () => null, empty: async () => ({ text: '', version: '' }), none: undefined })) {
    it(`starts once and waits for an edit to write it with load: ${what}`, async () => {
      const writes = [];
      let starts = 0;
      const sources = createHuapingSources(() => ({
        load, template: () => { starts++; return flow(); },
        save: async request => { writes.push(request); return { status: 'saved', version: '1' }; },
      }));
      await sources.overview('k');
      assert.equal(starts, 0);
      const source = await sources.open('k');
      assert.equal(xOf(source, 'login'), 0);
      await source.refresh();
      await source.save();
      assert.deepEqual([starts, writes.length], [1, 0]);
      source.edit(plan => plan.move('login', 10, 0));
      await source.save();
      assert.deepEqual([writes.length, writes[0].baseVersion, byId(writes[0].drawing, 'login').x], [1, '', 10]);
      if (load) assert.equal((await source.refresh()).status, 'missing');
      assert.equal(xOf(source, 'login'), 10);
    });
  }

  it('does not replace a stored, missing or inaccessible drawing and reports a failed start', async () => {
    const template = () => { throw new Error('no plan'); };
    const sources = createHuapingSources(key => ({ template, load: async () => ({
      stored: { text: '', version: '1' }, gone: { missing: 'not-found' }, lost: { missing: 'access-revoked' },
    })[key] ?? null }));
    assert.equal((await sources.open('stored')).getState().drawing.elements.length, 0);
    assert.equal(await sources.open('gone'), null);
    await assert.rejects(sources.open('lost'), /cannot be reached/);
    await assert.rejects(sources.open('new'), /no plan/);
    assert.equal(sources.peek('new'), undefined);
  });

  it('keeps the draft until discard, then goes back to the template', async () => {
    const storage = memory();
    let starts = 0;
    const make = () => opened({ storage: { ...storage }, template: () => { starts++; return flow(); }, load: async () => null, save: undefined });
    const source = await make();
    source.edit(plan => plan.move('login', 30, 0));
    await source.close();
    const again = await make();
    assert.equal(xOf(again, 'login'), 30);
    const [question] = again.getState().waiting;
    assert.equal((await again.answerRestoredDraft(question.id, 'discard')).status, 'settled');
    assert.equal(xOf(again, 'login'), 0);
    assert.equal(starts, 2, 'once for each opening');
    await again.close();
  });

  it('keeps a draft that cleared the template back to a blank drawing', async () => {
    const storage = memory();
    const template = sketch().background('#112233').drawing();
    const make = () => opened({ storage: { ...storage }, template, load: async () => null, save: undefined });
    const source = await make();
    const paper = emptyDrawing().appState.viewBackgroundColor;
    source.edit(plan => plan.background(paper));
    await source.close();
    const again = await make();
    const [question] = waitingOf(again, 'restored-draft');
    assert.equal(again.getState().drawing.appState.viewBackgroundColor, paper);
    assert.equal((await again.answerRestoredDraft(question.id, 'discard')).status, 'settled');
    assert.equal(again.getState().drawing.appState.viewBackgroundColor, '#112233');
    await again.close();
  });

  for (const [what, wrong] of Object.entries({ throws: () => { throw new Error('no plan'); }, 'gives nothing': () => undefined, 'gives no drawing': () => ({ hello: 1 }) })) it(`opens a draft although the template ${what}`, async () => {
    const storage = memory();
    let fails = false;
    const make = () => opened({ storage: { ...storage }, template: () => (fails ? wrong() : flow()), load: async () => null, save: undefined });
    const source = await make();
    source.edit(plan => plan.move('login', 30, 0));
    await source.close();
    fails = true;
    const again = await make();
    assert.equal(xOf(again, 'login'), 30);
    await again.close();
  });

  for (const template of [flow, undefined]) it(`goes on saving itself after \`getVersion\` says that nothing is stored yet${template ? '' : ', also without a template'}`, async () => {
    let file = null;
    const source = await opened({
      saveMode: 'auto', ...(template ? { template } : {}), load: async () => (file ? { ...file } : { text: '', version: '' }),
      getVersion: async () => (file ? { version: file.version } : { missing: 'not-found' }),
      save: async ({ text }) => { file = { text, version: '1' }; return { status: 'saved', version: '1' }; },
    });
    assert.deepEqual([await source.refresh(), source.getState().missing], [{ status: 'unchanged' }, undefined]);
    source.edit(plan => plan.shape('mine', 'rectangle', [0, 300, 90, 60]));
    await source.close();
    assert.ok(byId(JSON.parse(file.text), 'mine'));
  });

  it('does not offer the template as the other version of a conflict', async () => {
    const source = await opened({ template: flow, load: async () => null, save: async () => ({ status: 'conflict' }) });
    source.edit(plan => plan.move('login', 20, 0));
    assert.equal((await source.save()).status, 'missing');
    assert.equal(xOf(source, 'login'), 20);
  });

  it('removes an unopened drawing without making the template', async () => {
    let count = 0;
    const sources = createHuapingSources(() => ({ template: () => { throw new Error('unexpected start'); }, remove: async () => { count++; } }));
    assert.equal((await sources.remove('k')).status, 'removed');
    assert.equal(count, 1);
  });
});

describe('a drawing kept on the device', () => {
  it('opens a template without writing it and prefers the first saved drawing from then on', async () => {
    const storage = memory();
    const open = async template => {
      const source = createHuapingSource({ key: 'k', ...deviceSourceOptions(storage, 'boards/1'), template });
      await source.open();
      return source;
    };
    const template = flow();
    const source = await open(template);
    const page = channel();
    source.serve({ role: 'editor' }, page);
    const { draft, canKeepShapes } = page.last('state').state;
    assert.deepEqual([draft, canKeepShapes], ['kept', true]);
    assert.equal(byId(source.getState().drawing, 'login-text').originalText, 'Login');
    await source.save();
    page.leave();
    await source.close();
    assert.equal(storage.kept.size, 0);
    const changed = await open(template);
    changed.edit(plan => plan.setText('login', 'Start'));
    await changed.close();
    const again = await open(emptyDrawing());
    assert.equal(byId(again.getState().drawing, 'login-text').originalText, 'Start');
    assert.equal(byId(template, 'login-text').originalText, 'Login');
    await again.close();
  });

  for (const template of [undefined, sketch().shape('start', 'rectangle', [0, 0, 90, 60]).drawing()])
    it(`is not lost when its record is gone while it is drawn on${template ? ', with a template' : ''}`, async () => {
      const storage = memory();
      const make = async () => { const source = createHuapingSource({ key: 'k', ...deviceSourceOptions(storage, 'board'), ...(template ? { template } : {}) }); await source.open(); return source; };
      const source = await make();
      const draw = id => source.edit(plan => plan.shape(id, 'rectangle', [200, 0, 90, 60]), { by: 'person' });
      draw('first');
      assert.equal((await source.save()).status, 'saved');
      storage.kept.delete('board');
      draw('second');
      assert.equal((await source.save()).status, 'conflict');
      await source.close();
      const again = await make();
      assert.ok(byId(again.getState().drawing, 'second'), 'the draft has it');
      if ((await again.save()).status === 'conflict') await answerConflict(again, 'mine');
      await again.close();
      const last = await make();
      assert.deepEqual(['first', 'second'].map(id => Boolean(byId(last.getState().drawing, id))), [true, true]);
    });

  describe('whose record is gone', () => {
    const template = sketch().shape('start', 'rectangle', [0, 0, 90, 60]).drawing();
    const withRecord = async () => {
      const storage = memory();
      const make = async () => { const source = createHuapingSource({ key: 'k', ...deviceSourceOptions(storage, 'board'), template }); await source.open(); return source; };
      const source = await make();
      source.edit(plan => plan.shape('first', 'rectangle', [200, 0, 90, 60]), { by: 'person' });
      await source.save();
      return { storage, source, make };
    };
    const idsOf = source => source.getState().drawing.elements.filter(({ isDeleted }) => !isDeleted).map(({ id }) => id);

    it('still shows what is drawn when the edits are given up for what is stored', async () => {
      const { storage, source } = await withRecord();
      storage.kept.delete('board');
      source.edit(plan => plan.shape('second', 'rectangle', [400, 0, 90, 60]), { by: 'person' });
      assert.equal((await source.refresh({ discardEdits: true })).status, 'missing');
      assert.deepEqual(idsOf(source), ['start', 'first', 'second']);
      await source.close();
    });

    it('starts from the template once its draft is discarded', async () => {
      const { storage, source, make } = await withRecord();
      storage.kept.delete('board');
      source.edit(plan => plan.shape('second', 'rectangle', [400, 0, 90, 60]), { by: 'person' });
      await source.save();
      await source.close();
      const again = await make();
      const [question] = waitingOf(again, 'restored-draft');
      assert.equal((await again.answerRestoredDraft(question.id, 'discard')).status, 'settled');
      assert.deepEqual(idsOf(again), ['start']);
      await again.close();
    });

    it('starts from the template when only suggestions are left', async () => {
      const { storage, source, make } = await withRecord();
      reader(source, { id: 'ada' }).apply([{ op: 'update', id: 'first', set: { strokeColor: '#e03131' } }], { mode: 'suggest' });
      await source.close();
      storage.kept.delete('board');
      const again = await make();
      assert.deepEqual(idsOf(again), ['start']);
      await again.close();
    });
  });

  it('has the picture of its template although there was no room for it beside the draft', async () => {
    const storage = memory();
    const image = { id: 'logo', mimeType: 'image/png', dataUrl: `data:image/png;base64,${'A'.repeat(3000)}`, width: 100, height: 60 };
    const template = sketch().image('mark', image, [0, 0, 100, 60]).drawing();
    const narrow = { ...storage, set: async (key, value) => { if (JSON.stringify(value).includes('AAAA')) throw new Error('full'); storage.kept.set(key, value); } };
    const make = async on => { const source = createHuapingSource({ key: 'k', ...deviceSourceOptions(on, 'board'), template }); await source.open(); return source; };
    const source = await make(narrow);
    source.edit(plan => plan.shape('box', 'rectangle', [200, 0, 90, 60]), { by: 'person' });
    await source.save();
    await source.close().catch(() => {});
    const again = await make({ ...storage });
    assert.ok(byId(again.getState().drawing, 'box'));
    assert.ok(again.getState().drawing.files.logo, 'the picture is there');
    await again.close();
  });

  it('starts empty, saves itself, and is there the next time', async () => {
    const storage = memory();
    const open = async () => { const source = createHuapingSource({ key: 'k', ...deviceSourceOptions(storage, 'boards/1') }); await source.open(); return source; };
    const source = await open();
    source.apply(addOps(source.getState().drawing, [shape('a', 'rectangle', 0, 0, 50, 50)], meter));
    await source.close();
    assert.equal(source.getState().saveStatus, 'saved');
    assert.ok(byId((await open()).getState().drawing, 'a'));
    assert.deepEqual([...storage.kept.keys()], ['boards/1']);
  });

  it('with more pictures than one value holds is whole the next time, writes each once, and leaves nothing when it is removed', async () => {
    const most = 5 * 1024 * 1024;
    const storage = memory();
    const written = [];
    const limited = {
      ...storage,
      async set(key, value) {
        const text = JSON.stringify(value);
        if (text.length > most) throw new Error('Value size exceeds the limit');
        written.push([key, text.length]);
        storage.kept.set(key, JSON.parse(text));
      },
    };
    const albums = createHuapingSources(key => deviceSourceOptions(limited, `album/${key}`));
    const photo = (i, length = 900_000) => sketch().image(`img${i}`, { id: `p${i}`, mimeType: 'image/jpeg', dataUrl: `data:image/jpeg;base64,${String(i).repeat(length)}`, width: 100, height: 100 }, [i * 120, 0, 100, 100]).ops();
    const album = await albums.open('trip');
    for (let i = 0; i < 8; i++) {
      assert.deepEqual(album.apply(photo(i), { by: 'person' }).problems, []);
      assert.equal((await album.save()).status, 'saved');
    }
    assert.equal(written.filter(([, length]) => length > 800_000).length, 8);
    album.apply([{ op: 'delete', ids: ['img0'] }], { by: 'person' });
    await album.save();
    assert.equal(JSON.stringify([...storage.kept]).includes('0'.repeat(1000)), false, 'a picture no longer shown goes');
    album.undo();
    await album.close();
    const again = await albums.open('trip');
    const { drawing } = again.getState();
    assert.deepEqual([drawing.elements.length, Object.values(drawing.files).map(({ dataURL }) => dataURL.length)], [8, Array(8).fill(900_023)]);
    limited.set = async () => { throw new Error('Storage size exceeds the limit'); };
    again.apply(photo(9), { by: 'person' });
    assert.match((await again.save()).error, /could not be kept on the device: Storage size/);
    await albums.remove('trip');
    assert.equal(storage.kept.size, 0);
  });

  it('asks when another copy of the source wrote first', async () => {
    const storage = memory();
    const { load, save } = deviceSourceOptions(storage, 'k');
    const { version } = await load();
    const request = { drawing: flow(), text: serializeDrawing(flow()), baseVersion: version };
    assert.equal((await save(request)).status, 'saved');
    assert.equal((await save(request)).status, 'conflict');
  });
});

describe('a page that shows how its drawing stands', () => {
  const page = () => {
    const draft = { board: emptyHuapingPageState() };
    return { draft, update: change => change(draft), signal: new AbortController().signal, visible: { watch: () => () => {} } };
  };

  it('hears when the source is closed, opened again and removed', async () => {
    const sources = createHuapingSources(() => ({ ...optionsOf(store()), remove: async () => {} }));
    const shown = page();
    const binding = sources.bind(shown, (draft, state) => void (draft.board = state));
    await binding.show('k');
    for (const key of ['', undefined, 12, { toJSON() { throw new Error('unexpected serialization'); } }]) await assert.rejects(binding.show(key), /`show` needs the key/);
    await wait(2);
    assert.equal(shown.draft.board.status, 'ready');
    await sources.peek('k').close();
    assert.equal(shown.draft.board.status, 'missing');
    const again = await sources.open('k');
    await wait(2);
    assert.equal(shown.draft.board.status, 'ready');
    const board = channel();
    again.serve({ role: 'editor' }, board);
    board.say({ t: 'select', ids: ['login'] });
    assert.deepEqual(shown.draft.board.selectedIds, ['login']);
    await sources.remove('k');
    assert.equal(shown.draft.board.status, 'missing');
  });

  it('reports a `write` that throws, and the drawing keeps the change', async () => {
    const sources = createHuapingSources(() => optionsOf(store()));
    const binding = sources.bind(page(), () => { throw new Error('no such field'); });
    const said = await reported(async () => {
      await binding.show('k');
      const source = await sources.open('k');
      assert.deepEqual(source.apply(moveOps(source.getState().drawing, ['login'], 5, 0)).problems, []);
    });
    assert.match(said, /no such field/);
  });

  it('a board with an unknown key or none is told to the developer too', async () => {
    const sources = createHuapingSources(key => (key === 'k' ? optionsOf(store()) : null));
    const [unknown, none] = [channel(), channel()];
    const said = await reported(async () => {
      sources.serve({ drawing: 'nope', role: 'editor' }, unknown);
      sources.serve({ role: 'editor' }, none);
      assert.equal((await unknown.closed).error.code, 'E_NOT_FOUND');
      assert.equal((await none.closed).error.code, 'E_INVALID_ARG');
    });
    assert.match(said, /"nope"/);
    assert.match(said, /drawingKey/);
  });
});

describe('a picture as a file', () => {
  const files = { 'lx://temp/a.png': 'one', 'lx://temp/b.png': 'two', 'lx://temp/photo.heic': 'three' };
  const compressed = [];
  const lxWith = {
    media: {
      imageInfo: async path => {
        if (!(path in files) && path !== 'lx://temp/small.jpg') throw new Error('unreadable');
        return { path, width: 800, height: 400, type: path.endsWith('.heic') ? 'image/heic' : path.endsWith('.jpg') ? 'image/jpeg' : 'image/png' };
      },
      compressImage: async path => { compressed.push(path); return { path: 'lx://temp/small.jpg' }; },
    },
    fs: { file: path => ({ text: async () => files[path], bytes: async () => new TextEncoder().encode(files[path] ?? 'small'), base64: async () => Buffer.from(files[path] ?? 'small').toString('base64') }) },
  };
  const boardWith = async options => {
    setLx(lxWith);
    const source = await opened(options);
    const page = channel();
    source.serve({ role: 'editor' }, page);
    const answers = () => page.sent.filter(({ t }) => t === 'added' || t === 'problem').length;
    const ask = async more => {
      const before = answers();
      page.say({ t: 'pick-image', x: 100, y: 100, most: 200, ...more });
      for (let i = 0; answers() === before && i < 200; i++) await wait(10);
    };
    return { source, page, ask };
  };
  const png = path => ({ path, type: 'image/png', size: 10 });

  it('from the picker is read, named by its content and put in at a size that fits', async t => {
    t.after(() => setLx(undefined));
    const { source, page, ask } = await boardWith({ pickImage: async () => ({ file: png('lx://temp/a.png') }) });
    await ask();
    await ask();
    const { elements, files: kept } = source.getState().drawing;
    const images = elements.filter(({ type }) => type === 'image');
    assert.deepEqual(images.map(({ width, height }) => [width, height]), [[200, 100], [200, 100]]);
    assert.equal(Object.keys(kept).length, 1, 'the same picture is kept once');
    const [file] = Object.values(kept);
    assert.match(file.id, /^[0-9a-f]{40}$/);
    assert.equal(file.dataURL, `data:image/png;base64,${Buffer.from('one').toString('base64')}`);
    assert.deepEqual(page.last('added').ids, [images[1].id]);
  });

  it('dropped on the page goes in without the app’s help, beside the others and as one step', async t => {
    t.after(() => setLx(undefined));
    const { source, page, ask } = await boardWith();
    assert.equal(page.last('state').state.canAddFiles, true);
    await ask({ files: [png('lx://temp/a.png'), { path: 'lx://temp/photo.heic', type: 'image/heic', size: 10 }] });
    const images = source.getState().drawing.elements.filter(({ type }) => type === 'image');
    assert.deepEqual(page.last('added').ids, images.map(({ id }) => id));
    const [a, b] = images;
    assert.ok(a.x + a.width < b.x, 'side by side');
    assert.equal((a.x + b.x + b.width) / 2, 100, 'around the point');
    assert.deepEqual(compressed.splice(0), ['lx://temp/photo.heic'], 'a kind few apps show is written as JPEG');
    assert.equal(source.getState().drawing.files[b.fileId].mimeType, 'image/jpeg');
    page.say({ t: 'undo' });
    assert.equal(source.getState().drawing.elements.some(({ type }) => type === 'image'), false);
  });

  it('goes in though the page that asked for it went away while it was read', async t => {
    t.after(() => setLx(undefined));
    const { source, page } = await boardWith();
    page.say({ t: 'pick-image', x: 100, y: 100, most: 200, files: [png('lx://temp/a.png')] });
    page.leave();
    await wait(50);
    assert.equal(source.getState().drawing.elements.at(-1).type, 'image');
  });

  it('has at most the pixels the canvas shows, and a long screenshot keeps its words legible', async t => {
    const asked = [];
    const sizes = { 'lx://temp/wide.png': [6000, 3500], 'lx://temp/long.png': [1080, 9000], 'lx://temp/fine.png': [4000, 3000] };
    t.after(() => setLx(undefined));
    setLx({
      media: {
        imageInfo: async path => { const [width, height] = sizes[path] ?? [900, 600]; return { width, height, type: 'image/png' }; },
        compressImage: async (path, { maxWidth, maxHeight }) => { asked.push([path, maxWidth, maxHeight]); return { path: 'lx://temp/small.jpg' }; },
      },
      fs: lxWith.fs,
    });
    for (const path of Object.keys(sizes)) await readImage(png(path));
    assert.deepEqual(asked, [['lx://temp/wide.png', 1920, 1920], ['lx://temp/long.png', 4096, 4096]]);
  });

  it('that is an SVG, which the canvas cannot show, is refused instead of put in blank', async t => {
    t.after(() => setLx(undefined));
    const { source, page, ask } = await boardWith();
    await ask({ files: [{ path: 'lx://temp/logo.svg', type: 'image/svg+xml', size: 10 }] });
    assert.equal(page.last('problem').problem.code, 'BAD_PICTURE');
    assert.equal(source.getState().drawing.elements.some(({ type }) => type === 'image'), false);
  });

  it('that is none is refused, and the pictures beside it still go in', async t => {
    t.after(() => setLx(undefined));
    const { source, page, ask } = await boardWith();
    await ask({ files: [{ path: 'lx://temp/x.pdf', type: 'application/pdf', name: 'x.pdf', size: 3 }, png('lx://temp/b.png')] });
    assert.equal(page.last('problem').problem.code, 'BAD_PICTURE');
    assert.match(page.last('problem').problem.message, /x\.pdf/);
    assert.equal(source.getState().drawing.elements.filter(({ type }) => type === 'image').length, 1);
    await ask({ files: Array.from({ length: 21 }, () => png('lx://temp/a.png')) });
    assert.match(page.last('problem').problem.message, /At most 20/);
    assert.equal(source.getState().drawing.elements.filter(({ type }) => type === 'image').length, 1);
  });
});

describe('a suggestion, piece by piece', () => {
  const suggest = async (more = []) => {
    const source = await opened();
    const page = channel();
    source.serve({ role: 'editor' }, page);
    let next = source.getState().drawing;
    const ops = [];
    const add = more => { ops.push(...more); next = run(next, more); };
    add(addOps(next, [shape('db', 'rectangle', 400, 300, 180, 80)], meter));
    const named = labeled(next, 'db', 'Database', 'db-text');
    add([{ op: 'add', elements: [byId(named, 'db-text')], after: 'db' }]);
    const tied = arrowBetween(next, 'reads', 'session', 'db');
    add([{ op: 'add', elements: [byId(tied, 'reads')] }]);
    add([{ op: 'update', id: 'login', set: { strokeColor: '#e03131' } }]);
    const { suggestionId } = reader(source, AGENT).apply([...ops, ...more], { note: '  The session has to\n live somewhere ' });
    return { source, page, id: suggestionId };
  };

  it('says why it was made, in one line', async () => {
    const { source, page } = await suggest();
    assert.equal(suggestionsOf(source)[0].note, 'The session has to live somewhere');
    assert.equal(page.last('suggestions').added[0].note, 'The session has to live somewhere');
    reader(source, AGENT).apply([{ op: 'update', id: 'session', set: { opacity: 50 } }], { note: 'x'.repeat(300) });
    assert.equal(suggestionsOf(source)[1].note.length, 200);
  });

  it('accepted for one shape brings its label, and the rest waits on', async () => {
    const { source, page, id } = await suggest();
    page.say({ t: 'review', id, answer: 'accept', only: ['db'] });
    const { drawing } = source.getState();
    assert.equal(byId(drawing, 'db-text').containerId, 'db');
    assert.deepEqual([byId(drawing, 'reads'), byId(drawing, 'login').strokeColor], [undefined, byId(flow(), 'login').strokeColor]);
    const [{ outcome, elementIds }] = source.agent(AGENT).read().reviews;
    assert.deepEqual([outcome, elementIds], ['accepted', ['db']]);
    assert.deepEqual(suggestionsOf(source).map(each => each.id), [id]);
    page.say({ t: 'review', id, answer: 'accept' });
    const whole = source.getState().drawing;
    assert.deepEqual([byId(whole, 'reads').startBinding.elementId, byId(whole, 'reads').endBinding.elementId, byId(whole, 'login').strokeColor], ['session', 'db', '#e03131']);
    assert.deepEqual(suggestionsOf(source), []);
  });

  it('accepted for one shape leaves an arrow the agent took off it, and the arrow follows', async () => {
    const source = await opened();
    const { drawing } = source.getState();
    const { suggestionId } = reader(source, AGENT).apply([...moveOps(drawing, ['login'], 0, 200).filter(({ id }) => id !== 'arrow'), { op: 'delete', ids: ['arrow'] }]);
    source.answerSuggestion(suggestionId, 'accept', { only: ['login'] });
    assert.equal(byId(source.getState().drawing, 'login').y, 200);
    assert.ok(isJoined(source.getState()));
    assert.throws(() => source.answerSuggestion(suggestionId, 'accept', { onlyy: ['login'] }), /`only`, not "onlyy"/);
  });

  for (const [name, how, y, color] of [
    ['with the frame alone', { only: ['sprint'] }, 540, '#1e1e1e'],
    ['with the card, and its label named instead', { only: ['card-text'] }, 40, '#e03131'],
    ['with the card alone', { only: ['card'] }, 40, '#e03131'],
  ])
    it(`moves what is in a frame with it or not at all: ${name}`, async () => {
      const source = await opened(store(sketch().shape('card', 'rectangle', [40, 40, 100, 60], { text: 'Card' }).frame('sprint', 'Sprint', { around: ['card'] }).drawing()));
      const { drawing } = source.getState();
      const { y: labelY } = byId(drawing, 'card-text');
      const { suggestionId } = reader(source, AGENT).apply([...moveOps(drawing, ['sprint'], 0, 500), ...styleOps(drawing, ['card'], { strokeColor: '#e03131' }, meter)]);
      source.answerSuggestion(suggestionId, 'accept', how);
      const after = source.getState().drawing;
      const card = byId(after, 'card');
      assert.deepEqual([card.y, card.frameId, card.strokeColor, byId(after, 'card-text').y - labelY], [y, 'sprint', color, y - 40]);
    });

  it('accepted for another leaves the new shape out, with all that hangs on it', async () => {
    const { source, page, id } = await suggest();
    page.say({ t: 'review', id, answer: 'accept', only: ['login'] });
    const { drawing } = source.getState();
    assert.equal(byId(drawing, 'login').strokeColor, '#e03131');
    assert.deepEqual(['db', 'db-text', 'reads'].map(each => byId(drawing, each)), [undefined, undefined, undefined]);
    assert.equal(drawing.elements.length, flow().elements.length);
  });

  it('rejecting only the background still leaves a partial acceptance', async () => {
    const { source, page, id } = await suggest([{ op: 'background', color: '#fffce8' }]);
    page.say({ t: 'review', id, answer: 'accept', only: ['db', 'reads', 'login'] });
    page.say({ t: 'review', id, answer: 'reject' });
    const decision = await source.agent(AGENT).waitForReview(id);
    assert.deepEqual(decision, { outcome: 'accepted-in-part', unacceptedIds: [], revision: source.getState().revision });
  });

  it('accepted for all its elements leaves the background to be asked about, which no id names', async () => {
    const { source, page, id } = await suggest([{ op: 'background', color: '#fffce8' }]);
    page.say({ t: 'review', id, answer: 'accept', only: ['db', 'reads', 'login'] });
    const { drawing } = source.getState();
    assert.deepEqual([byId(drawing, 'db').id, byId(drawing, 'login').strokeColor, drawing.appState.viewBackgroundColor], ['db', '#e03131', '#ffffff']);
    assert.deepEqual(suggestionsOf(source).map(({ ops }) => ops), [[{ op: 'background', color: '#fffce8' }]]);
    page.say({ t: 'review', id, answer: 'accept' });
    assert.equal(source.getState().drawing.appState.viewBackgroundColor, '#fffce8');
  });

  it('accepted except for a new arrow puts in the shapes it would join, without it', async () => {
    const { source, page, id } = await suggest();
    page.say({ t: 'review', id, answer: 'accept', except: ['reads'] });
    const { drawing } = source.getState();
    assert.ok(byId(drawing, 'db'));
    assert.equal(byId(drawing, 'reads'), undefined);
  });

  it('accepted for something it does not change stays, and says so', async () => {
    const { source, page, id } = await suggest();
    page.say({ t: 'review', id, answer: 'accept', only: ['session-text'] });
    assert.equal(page.last('problem').problem.code, 'NO_ELEMENT');
    assert.equal(suggestionsOf(source).length, 1);
  });

  it('rejected comes back to wait with undo, from its notice too once something else was drawn', async () => {
    const { source, page, id } = await suggest();
    page.say({ t: 'review', id, answer: 'reject' });
    source.edit(plan => plan.move('session', 1, 0), { by: 'person' });
    page.say({ t: 'undo-batch', id: 'u', batch: id });
    assert.equal(xOf(source, 'session'), 401);
    assert.deepEqual(suggestionsOf(source).map(each => each.id), [id]);
    assert.deepEqual(source.agent(AGENT).read().reviews.map(({ outcome }) => outcome), ['rejected', 'reopened']);
    page.say({ t: 'review', id, answer: 'accept' });
    assert.ok(byId(source.getState().drawing, 'db'));
  });
});

describe('what a person or an agent may do at a bad moment', () => {
  it('saves while someone draws on and on', async () => {
    const all = store();
    const source = await opened({ ...all, saveMode: 'auto', save: async request => { all.saves.push(request.text); return { status: 'saved', version: String(all.saves.length + 1) }; } });
    for (let i = 0; i < 40; i++) {
      source.apply([{ op: 'update', id: 'login', set: { x: i } }]);
      await wait(100);
    }
    assert.ok(all.saves.length >= 1);
    source.close();
  });

  it('a save on the device that does not fit changes nothing there, and what fits waits as a draft', async () => {
    const storage = memory();
    const { set } = storage;
    storage.set = async (key, value) => { if (JSON.stringify(value).length > 5_000) throw new Error('too large'); return set(key, value); };
    const make = async () => { const source = createHuapingSource({ key: 'k', ...deviceSourceOptions({ ...storage }, 'board') }); await source.open(); return source; };
    const [source, other] = [await make(), await make()];
    const picture = { ...shape('pic', 'image', 0, 0, 10, 10), fileId: 'f1', status: 'saved', scale: [1, 1], crop: null };
    source.apply([{ op: 'add-files', files: { f1: { id: 'f1', mimeType: 'image/png', dataURL: `data:image/png;base64,${'A'.repeat(6_000)}`, created: 1 } } }, { op: 'add', elements: [picture, shape('after', 'rectangle', 50, 50, 40, 40)] }]);
    assert.equal((await source.close()).status, 'failed');
    assert.equal(storage.kept.has('board'), false, 'the drawing without its picture is not the drawing');
    // A crash, and another window that saved meanwhile.
    other.apply([{ op: 'add', elements: [shape('theirs', 'rectangle', 0, 0, 40, 40)] }]);
    assert.equal((await other.close()).status, 'closed');
    const again = await make();
    assert.ok(byId(again.getState().drawing, 'after'));
    assert.deepEqual(again.getState().problems.map(({ code }) => code), ['NO_PICTURE']);
    assert.equal((await again.save()).status, 'conflict', 'neither replaces the other unasked');
    // The picture goes, and the first one saves on.
    source.apply([{ op: 'delete', ids: ['pic'] }]);
    assert.equal((await source.save()).status, 'conflict');
    assert.equal((await answerConflict(source, 'mine')).status, 'settled');
  });

  it('brings words back into the frame their shape is in by then', async () => {
    const source = await opened();
    source.apply([{ op: 'add', elements: [shape('frame', 'frame', -40, -40, 300, 300, { name: 'A' })] }]);
    const label = source.getState().drawing.elements.find(({ containerId }) => containerId === 'login').id;
    source.apply([{ op: 'update', id: 'login', set: { frameId: 'frame' } }, { op: 'update', id: label, set: { frameId: 'frame' } }]);
    source.apply([{ op: 'delete', ids: [label] }], { by: 'person' });
    reader(source, AGENT).apply([{ op: 'update', id: 'login', set: { x: 900, frameId: null } }], { mode: 'direct' });
    source.undo();
    assert.equal(byId(source.getState().drawing, label).frameId, null);
    source.close();
  });

  it('wraps new words and brings labels and arrows along when an update says only the one field', async () => {
    const source = await opened();
    const at = id => byId(source.getState().drawing, id);
    const label = source.getState().drawing.elements.find(({ containerId }) => containerId === 'login').id;
    const words = 'Log in with the company account or a code';
    const { suggestionId } = reader(source, AGENT).apply([{ op: 'update', id: label, set: { originalText: words, text: words } }]);
    source.answerSuggestion(suggestionId, 'accept');
    assert.ok(at(label).text.includes('\n') && at(label).width <= at('login').width);
    const end = at('arrow').x + at('arrow').points.at(-1)[0];
    source.apply([{ op: 'update', id: 'session', set: { x: at('session').x + 200 } }]);
    assert.equal(Math.round(at('arrow').x + at('arrow').points.at(-1)[0] - end), 200);
    source.close();
  });

  it('turns a new arrow down with the new shape it was for', async () => {
    const source = await opened();
    const plan = sketch(source.getState().drawing).shape('db', 'rectangle', [600, 0, 100, 60]).arrow('to-db', 'session', 'db');
    const { suggestionId } = reader(source, AGENT).apply([...plan.ops(), { op: 'background', color: '#fffce8' }, { op: 'update', id: 'login', set: { opacity: 50 } }]);
    source.answerSuggestion(suggestionId, 'reject', { only: ['db'] });
    source.answerSuggestion(suggestionId, 'accept');
    assert.ok(!source.getState().drawing.elements.some(({ id }) => id === 'db' || id === 'to-db'));
    assert.equal(byId(source.getState().drawing, 'login').opacity, 50);
    source.close();
  });

  it('refuses a recipe that draws on a sketch of its own', async () => {
    const source = await opened();
    assert.throws(() => source.edit(() => sketch().shape('a', 'rectangle', [0, 0, 10, 10])), /sketch of its own/);
    source.close();
  });
});
