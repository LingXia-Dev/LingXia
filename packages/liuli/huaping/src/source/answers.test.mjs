// The person's answers to suggestions, in whole and in part, and what the agent hears of them.
import { describe, it } from 'node:test';
import assert from 'node:assert/strict';
import { serializeDrawing, sketch, textOf } from '../schema/index.ts';
import { drawingToSvg } from '../draw/svg.ts';
import { byId, channel, flow, reader, suggestionsOf, waitingOf } from '../testing/make.mjs';
import { createHuapingSource } from './source.ts';
import { createHuapingSources } from './index.ts';

const ADA = { id: 'ada', label: 'Ada' };
const memory = (kept = new Map()) => ({ kept, get: async key => structuredClone(kept.get(key)), set: async (key, value) => void kept.set(key, structuredClone(value)), delete: async key => void kept.delete(key) });
async function opened(more = {}) {
  const file = { text: serializeDrawing(more.drawing ?? flow()), version: '1' };
  const source = createHuapingSource({ key: 'k', load: async () => ({ ...file }), save: async ({ text, baseVersion }) => (baseVersion === file.version ? (Object.assign(file, { text, version: `${file.version}+` }), { status: 'saved', version: file.version }) : { status: 'conflict' }), storage: more.storage });
  await source.open();
  const ada = reader(source, ADA);
  const at = id => byId(source.getState().drawing, id);
  /** Two new shapes with an arrow between them, a shape that was there moved, and a new background. */
  const suggest = () => ada.edit(plan => plan.shape('db', 'rectangle', [400, 300, 180, 80], { text: 'Database' }).shape('cache', 'rectangle', [0, 300, 180, 80], { text: 'Cache' }).arrow('fills', 'db', 'cache').style('login', { strokeColor: '#e03131' }), { note: 'As we said' }).suggestionId;
  return { source, file, ada, at, suggest, person: recipe => source.edit(recipe, { by: 'person' }) };
}
const has = ({ at }, ...ids) => ids.map(id => at(id) !== undefined && !at(id).isDeleted);
const waits = ({ source }) => suggestionsOf(source).map(({ id }) => id);
const isPending = async promise => (await Promise.race([promise, new Promise(resolve => setTimeout(resolve, 5, 'pending'))])) === 'pending';

describe('an answer to a part of a suggestion', () => {
  it('that accepts leaves the rest to be asked about, as the same suggestion', async () => {
    const all = await opened();
    const id = all.suggest();
    assert.equal(all.source.answerSuggestion(id, 'accept', { only: ['db'] }).status, 'applied');
    assert.deepEqual([has(all, 'db', 'cache', 'fills'), all.at('login').strokeColor, waits(all), suggestionsOf(all.source)[0].note], [[true, false, false], '#1e1e1e', [id], 'As we said']);
    assert.equal(all.source.answerSuggestion(id, 'accept').status, 'applied');
    assert.deepEqual([has(all, 'cache', 'fills'), all.at('fills').startBinding.elementId, all.at('login').strokeColor, waits(all)], [[true, true], 'db', '#e03131', []]);
  });

  it('that rejects leaves the rest too, but for an arrow to what is turned down', async () => {
    const all = await opened();
    const id = all.suggest();
    all.source.answerSuggestion(id, 'reject', { only: ['db'] });
    assert.deepEqual([has(all, 'db'), waits(all), all.ada.read().reviews.at(-1).elementIds.sort()], [[false], [id], ['db', 'fills']]);
    all.source.answerSuggestion(id, 'accept');
    assert.deepEqual([has(all, 'db', 'cache', 'fills'), all.at('login').strokeColor], [[false, true, false], '#e03131']);
  });

  it('takes no arrow without a word: one between shapes that are taken is asked about by itself', async () => {
    const all = await opened();
    const id = all.suggest();
    all.source.answerSuggestion(id, 'accept', { only: ['db', 'cache'] });
    assert.deepEqual([has(all, 'fills'), waits(all)], [[false], [id]]);
    all.source.answerSuggestion(id, 'accept', { only: ['fills'] });
    assert.deepEqual([has(all, 'fills'), all.at('login').strokeColor], [[true], '#1e1e1e']);
  });

  it('that moves a shape leaves nothing over for the arrow that follows it', async () => {
    const all = await opened();
    const { suggestionId } = all.ada.edit(plan => plan.move('login', 0, 200).setText('session', 'Signed in'));
    all.source.answerSuggestion(suggestionId, 'accept', { only: ['login'] });
    assert.deepEqual(suggestionsOf(all.source).map(({ ops }) => ops.map(({ id }) => id)), [['session-text']]);
  });

  it('answers nothing when it names nothing of it', async () => {
    const all = await opened();
    const id = all.suggest();
    const { revision } = all.source.getState();
    for (const answer of ['accept', 'reject'])
      for (const only of [[], ['session'], ['nobody'], ...(answer === 'accept' ? [['fills']] : [])]) {
        const { status, reason } = all.source.answerSuggestion(id, answer, { only });
        assert.deepEqual([status, reason], ['refused', 'not-found'], `${answer} ${only}`);
      }
    assert.deepEqual([waits(all), all.source.getState().revision, all.source.getState().canUndo], [[id], revision, false]);
  });
});

describe('undo of an answer', () => {
  it('asks again about what was accepted or rejected, whole or in part, and redo answers again', async () => {
    for (const answer of ['accept', 'reject'])
      for (const part of [undefined, { only: ['cache'] }]) {
        const all = await opened();
        const id = all.suggest();
        const [before] = suggestionsOf(all.source);
        const drawn = () => all.source.getState().drawing.elements.map(({ version, versionNonce, updated, ...element }) => element);
        const drawing = drawn();
        const say = () => (part ? all.source.answerSuggestion(id, answer, part) : all.source.answerSuggestion(id, answer));
        assert.equal(say().status, 'applied');
        const after = [drawn().length, suggestionsOf(all.source)];
        assert.equal(all.source.getState().canUndo, true);
        assert.equal(all.source.undo().status, 'applied');
        assert.deepEqual([drawn(), suggestionsOf(all.source)], [drawing, [before]], `${answer} ${part?.only}`);
        assert.equal(all.source.getState().canRedo, true);
        assert.equal(all.source.redo().status, 'applied');
        assert.deepEqual([drawn().length, suggestionsOf(all.source)], after);
        assert.deepEqual(all.ada.read().reviews.map(({ outcome }) => outcome), [`${answer}ed`, 'reopened', `${answer}ed`]);
      }
  });

  it('is one step for all of them, which wait again in their order, made in the same moment as they were', async t => {
    t.mock.timers.enable({ apis: ['Date'], now: 1_700_000_000_000 });
    for (const answer of ['accept', 'reject']) {
      const all = await opened();
      const ids = [all.suggest(), all.ada.edit(plan => plan.move('session', 40, 0)).suggestionId];
      const { batchId } = all.source.answerAllSuggestions(answer);
      assert.deepEqual(waits(all), []);
      assert.equal(all.source.undo(batchId).status, 'applied');
      assert.deepEqual([waits(all), all.at('session').x], [ids, 400]);
    }
  });

  it('of one part brings that part back beside what still waits, or alone when the rest was answered', async () => {
    for (const isRestAnswered of [false, true]) {
      const all = await opened();
      const id = all.suggest();
      const { batchId } = all.source.answerSuggestion(id, 'reject', { only: ['cache'] });
      all.source.answerSuggestion(id, 'accept', isRestAnswered ? { only: ['db', 'login'] } : { only: ['db'] });
      assert.equal(all.source.undo(batchId).status, 'applied');
      assert.deepEqual(waits(all), [id]);
      all.source.answerSuggestion(id, 'accept');
      assert.deepEqual([has(all, 'db', 'cache', 'fills'), all.at('login').strokeColor], [[true, true, true], '#e03131']);
    }
  });

  it('gives a suggestion that was turned down back in a drawing that can only be read by then', async () => {
    const all = await opened();
    const id = all.suggest();
    all.source.answerSuggestion(id, 'reject');
    all.source.edit(plan => plan, { by: 'person' });
    all.file.readOnly = true;
    await all.source.refresh();
    assert.deepEqual([all.source.getState().readOnly, all.source.getState().canUndo], [true, true]);
    all.source.undo();
    assert.deepEqual(waits(all), [id]);
  });

  it('on a page is sent as a step, with what waits again', async () => {
    const all = await opened();
    const id = all.suggest();
    const page = channel();
    all.source.serve({ role: 'editor' }, page);
    page.say({ t: 'review', id, answer: 'reject' });
    assert.deepEqual([page.last('batch').ops, page.last('batch').origin.kind, page.last('state').state.canUndo], [[], 'person', true]);
    page.say({ t: 'undo', id: 'u' });
    assert.deepEqual([page.last('turned').isDone, page.last('batch').id, page.last('suggestions').added.map(each => each.id)], [true, 'u', [id]]);
  });
});

it('nothing means more because an argument is missing', async () => {
  const all = await opened();
  const { source } = all;
  const agent = source.agent(ADA);
  const id = all.suggest();
  all.person(plan => plan.move('login', 5, 0));
  agent.edit(plan => plan.shape('hers', 'ellipse', [900, 0, 80, 80]), { mode: 'direct' });
  const sources = createHuapingSources(() => ({ load: async () => ({ text: '', version: '' }) }));
  const before = [source.getState().revision, waits(all)];
  for (const [name, call, says] of [
    ['source.undo', () => source.undo(undefined), /`undo` was given undefined where an id belongs/],
    ['agent.undo', () => agent.undo(undefined), /`undo` was given undefined where an id belongs/],
    ['an answer to nothing', () => source.answerSuggestion(undefined, 'accept'), /`answerSuggestion` was given undefined/],
    ['an answer to a part', () => source.answerSuggestion(id, 'accept', { only: undefined }), /`only` is a list of element ids, not undefined/],
    ['an answer without its part', () => source.answerSuggestion(id, 'accept', {}), /`only` is a list of element ids/],
    ['an answer with no options', () => source.answerSuggestion(id, 'reject', undefined), /undefined as its options/],
    ['an edit', () => source.edit(plan => plan.move('login', 1, 0), { base: undefined }), /`base` is the `revision`/],
    ['ops', () => source.apply([{ op: 'delete', ids: ['login'] }], { base: undefined }), /`base` is the `revision`/],
    ['words', () => textOf(source.getState().drawing, undefined), /undefined/],
    ['a picture', () => drawingToSvg(source.getState().drawing, { ids: undefined }), /`ids`/],
    ['open', () => sources.open(undefined), /`open` needs the key/],
    ['peek', () => sources.peek(undefined), /`peek` needs the key/],
    ['remove', () => sources.remove(undefined), /`remove` needs the key/],
    ['a conflict', () => source.answerConflict(undefined, 'mine'), /`answerConflict` was given undefined/],
    ['a restored draft', () => source.answerRestoredDraft(undefined, 'discard'), /`answerRestoredDraft` was given undefined/],
    ['an unread draft', () => source.answerUnreadDraft(undefined, 'discard'), /`answerUnreadDraft` was given undefined/],
    ['a review', () => agent.waitForReview(undefined), /nobody here knows a suggestion undefined/],
  ])
    await assert.rejects(async () => call(), says, name);
  assert.deepEqual([source.getState().revision, waits(all)], before);
});

describe('what an agent hears', () => {
  it('has each decision under a kind of its own, and only about its own work', async () => {
    const all = await opened();
    const { source, ada } = all;
    const bo = reader(source, { id: 'bo' });
    const { batchId } = ada.edit(plan => plan.move('login', 10, 0), { mode: 'direct' });
    source.undo(batchId);
    source.redo();
    assert.deepEqual(ada.read().reviews.map(({ revision, elementIds, ...review }) => [review, elementIds.includes('login')]), ['undone', 'redone'].map(kind => [{ kind, origin: ada.origin, batchId }, true]));
    assert.deepEqual(bo.read().reviews, []);
    all.file.version = 'other';
    assert.equal((await source.save()).status, 'conflict');
    await source.answerConflict(waitingOf(source, 'conflict')[0].id, 'mine');
    for (const agent of [ada, bo]) assert.deepEqual([agent.read().reviews.at(-1).kind, agent.read().reviews.at(-1).answer], ['conflict', 'mine']);
  });

  it('knows an accepted suggestion as the person’s, under its own id, and takes back what still waits of it', async () => {
    const all = await opened();
    const id = all.suggest();
    const [one, two] = [all.source.answerSuggestion(id, 'accept', { only: ['db'] }).batchId, all.source.answerSuggestion(id, 'accept', { only: ['cache'] }).batchId];
    assert.equal(new Set([one, two, id]).size, 3);
    assert.deepEqual(all.source.agent(ADA).undo(id), { status: 'withdrawn', suggestionId: id, revision: all.source.getState().revision, problems: [] });
    assert.equal(all.source.agent(ADA).undo(id).reason, 'not-allowed');
    assert.deepEqual(has(all, 'db', 'cache'), [true, true]);
    all.source.undo();
    assert.deepEqual([waits(all), suggestionsOf(all.source)[0].ops.flatMap(({ elements = [] }) => elements.map(each => each.id)).includes('db')], [[id], false], 'only what was answered comes back');
  });

  it('`waitForReview` ends when nothing of the suggestion waits, and says what was left out', async () => {
    for (const [name, act, expected] of [
      ['accepted', ({ source }, id) => source.answerSuggestion(id, 'accept'), { outcome: 'accepted' }],
      ['rejected', ({ source }, id) => source.answerAllSuggestions('reject') && id, { outcome: 'rejected' }],
      ['accepted in part', ({ source }, id) => { source.answerSuggestion(id, 'accept', { only: ['db'] }); source.answerSuggestion(id, 'reject'); }, { outcome: 'accepted-in-part', unacceptedIds: ['cache', 'fills', 'login'] }],
      ['rejected in part', ({ source }, id) => { source.answerSuggestion(id, 'reject', { only: ['cache'] }); source.answerSuggestion(id, 'accept'); }, { outcome: 'accepted-in-part', unacceptedIds: ['cache', 'fills'] }],
      ['taken back', ({ source }, id) => source.agent(ADA).undo(id), { outcome: 'withdrawn' }],
      ['taken back in part', ({ source }, id) => { source.answerSuggestion(id, 'accept', { only: ['db'] }); source.agent(ADA).undo(id); }, { outcome: 'accepted-in-part', unacceptedIds: ['cache', 'fills', 'login'] }],
      ['removed', ({ source }) => source.discard(), { outcome: 'canceled' }],
    ]) {
      const all = await opened();
      const agent = all.source.agent(ADA);
      const id = all.suggest();
      const waiting = agent.waitForReview(id);
      assert.ok(await isPending(waiting), name);
      await act(all, id);
      const tidy = ({ revision, unacceptedIds, ...rest }) => ({ ...rest, ...(unacceptedIds ? { unacceptedIds: [...unacceptedIds].sort() } : {}) });
      const decision = await waiting;
      assert.deepEqual(tidy(decision), expected, name);
      assert.ok(decision.revision <= all.source.getState().revision && decision.revision > 0);
      if (name !== 'removed') assert.deepEqual(await agent.waitForReview(id), decision, `${name}, asked later`);
    }
  });

  it('`waitForReview` waits on when the person takes their answer back, and ends with the signal', async () => {
    const all = await opened();
    const agent = all.source.agent(ADA);
    const id = all.suggest();
    all.source.answerSuggestion(id, 'reject');
    all.source.undo();
    const stop = new AbortController();
    const waiting = agent.waitForReview(id, stop.signal);
    assert.ok(await isPending(waiting));
    stop.abort();
    assert.equal((await waiting).outcome, 'canceled');
    assert.equal((await agent.waitForReview(id, stop.signal)).outcome, 'canceled');
    await assert.rejects(agent.waitForReview('nobody'), /nobody here knows a suggestion "nobody"/);
    await assert.rejects(all.source.agent({ id: 'bo' }).waitForReview(id), /of this agent/);
  });

  it('`waitForReview` goes on after a restart, with what was answered before it', async () => {
    const storage = memory();
    const all = await opened({ storage });
    const id = all.suggest();
    all.source.answerSuggestion(id, 'reject', { only: ['cache'] });
    await all.source.save();
    const next = await opened({ storage: memory(new Map(storage.kept)) });
    assert.deepEqual(waits(next), [id]);
    const waiting = next.source.agent(ADA).waitForReview(id);
    assert.ok(await isPending(waiting));
    next.source.answerSuggestion(id, 'accept');
    const decision = await waiting;
    assert.equal(decision.outcome, 'accepted-in-part');
    assert.deepEqual(decision.unacceptedIds.sort(), ['cache', 'fills']);
  });

  it('`waitForChange` ends with the next change or answer, at once for one that passed or an older run', async () => {
    const all = await opened();
    const agent = all.source.agent(ADA);
    for (const act of [() => all.person(plan => plan.move('login', 3, 0)), () => all.source.answerAllSuggestions('reject')]) {
      all.suggest();
      const { revision } = agent.read();
      const waiting = agent.waitForChange(revision);
      assert.ok(await isPending(waiting));
      act();
      assert.equal(await waiting, undefined);
      await agent.waitForChange(revision);
    }
    await agent.waitForChange(5);
    await agent.waitForChange(all.source.getState().revision + 1);
    const stop = new AbortController();
    const waiting = agent.waitForChange(all.source.getState().revision, stop.signal);
    stop.abort();
    await waiting;
    await assert.rejects(agent.waitForChange(undefined), TypeError);
  });
});
