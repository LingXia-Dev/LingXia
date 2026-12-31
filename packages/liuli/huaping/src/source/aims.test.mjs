// A suggestion lands where what it was aimed at is by then, and says so when it cannot; what an edit names has to be as it was read.
import { describe, it } from 'node:test';
import assert from 'node:assert/strict';
import { sketch } from '../schema/index.ts';
import { resizeOps, turnOps } from '../edit/edit.ts';
import { boundsOf, contains, holds, middleOf } from '../geometry/box.ts';
import { roughMeter } from '../geometry/text.ts';
import { byId, reader, suggestionsOf } from '../testing/make.mjs';
import { editOps } from './agentEdits.ts';
import { ghostOf } from './ghost.ts';
import { createHuapingSource } from './source.ts';

const start = () => sketch().shape('s', 'rectangle', [0, 0, 160, 80], { text: 'Todo' }).shape('other', 'rectangle', [900, 0, 160, 80]).frame('f', 'Sprint', [0, 300, 400, 300]).shape('in', 'rectangle', [20, 320, 100, 60]).drawing();
async function opened(drawing = start(), more = {}) {
  const source = createHuapingSource({ key: 'k', load: async () => ({ drawing, version: '1' }), ...more });
  await source.open();
  const ada = reader(source, { id: 'ada', label: 'Ada' });
  ada.read();
  const now = () => source.getState().drawing;
  return {
    source, ada, now,
    at: id => byId(now(), id),
    box: id => boundsOf(byId(now(), id)),
    suggest: edits => ada.apply(typeof edits === 'function' ? edits(sketch(now())).ops() : editOps(now(), edits).ops).suggestionId,
    person: recipe => assert.equal(source.edit(recipe, { by: 'person' }).status, 'applied'),
    apply: ops => assert.equal(source.apply(ops, { by: 'person' }).status, 'applied'),
  };
}
const newest = ({ now }, type = 'ellipse') => now().elements.find(each => each.type === type && !each.isDeleted);
const words = ({ now }) => now().elements.filter(each => each.type === 'text' && !each.isDeleted).map(each => each.originalText).sort();
const near = (a, b) => assert.ok(a.every((value, i) => Math.abs(value - b[i]) < 0.51), `${a} is not ${b}`);
const resized = (drawing, id, change) => resizeOps(drawing, new Set([id]), boundsOf(byId(drawing, id)), { ...boundsOf(byId(drawing, id)), ...change }, roughMeter);

describe('a suggestion lands relative to what it was aimed at', () => {
  const beside = { 'right': (a, b) => [a.x - b.x - b.width, middleOf(a)[1] - middleOf(b)[1]], 'left': (a, b) => [b.x - a.x - a.width, middleOf(a)[1] - middleOf(b)[1]], bottom: (a, b) => [a.y - b.y - b.height, middleOf(a)[0] - middleOf(b)[0]], top: (a, b) => [b.y - a.y - a.height, middleOf(a)[0] - middleOf(b)[0]] };
  for (const [side, gapOf] of Object.entries(beside))
    for (const [how, change] of [
      ['moved', all => all.person(plan => plan.move('s', 500, 700))],
      ['larger', all => all.apply(resized(all.now(), 's', { width: 300, height: 200 }))],
      ['turned', all => all.apply(turnOps(all.now(), new Set(['s']), Math.PI / 2, middleOf(all.box('s')), roughMeter))],
    ])
      for (const [by, edits] of [
        ['an edit', [{ do: 'add', type: 'ellipse', text: 'New', place: { side, of: 's' } }]],
        ['a recipe', plan => plan.shape('new', 'ellipse', { place: { side, of: 's' } }, { text: 'New' })],
      ])
        it(`${side} a shape that was ${how}, by ${by}`, async () => {
          const all = await opened();
          const id = all.suggest(edits);
          const drawn = ghostOf(all.now(), suggestionsOf(all.source)[0]).put.find(each => each.type === 'ellipse');
          const was = gapOf(boundsOf(drawn), all.box('s'));
          change(all);
          const shown = boundsOf(ghostOf(all.now(), suggestionsOf(all.source)[0]).put.find(each => each.type === 'ellipse'));
          assert.equal(all.source.answerSuggestion(id, 'accept').status, 'applied');
          const made = newest(all);
          near(gapOf(boundsOf(made), all.box('s')), was);
          near([made.x, made.y], [shown.x, shown.y]);
          const label = all.now().elements.find(each => each.containerId === made.id);
          assert.ok(contains(boundsOf(made), boundsOf(label)), 'its words go along');
        });

  for (const [how, change, place] of [
    ['moved', all => all.person(plan => plan.move('f', 600, 400)), was => [was.x + 600, was.y + 400]],
    ['larger at its left', all => all.apply(resized(all.now(), 'f', { x: -200, width: 600 })), was => [was.x, was.y]],
    ['smaller', all => all.apply(resized(all.now(), 'f', { x: 260, width: 140 })), () => null],
  ])
    it(`inside a frame that was made ${how}`, async () => {
      const all = await opened();
      const id = all.suggest([{ do: 'add', type: 'ellipse', width: 100, height: 60, place: { side: 'inside', of: 'f' } }]);
      const was = ghostOf(all.now(), suggestionsOf(all.source)[0]).put[0];
      change(all);
      assert.equal(all.source.answerSuggestion(id, 'accept').status, 'applied');
      const made = newest(all);
      assert.equal(made.frameId, 'f');
      assert.ok(holds(all.box('f'), middleOf(boundsOf(made))));
      const wanted = place(was);
      if (wanted) near([made.x, made.y], wanted);
    });

  it('that puts one thing beside another that is new, and joins them, moves all of it', async () => {
    const all = await opened();
    const id = all.suggest([{ do: 'add', as: 'a', type: 'ellipse', place: { side: 'bottom', of: 's' } }, { do: 'add', as: 'b', type: 'diamond', place: { side: 'right', of: 'a' } }, { do: 'connect', from: 'a', to: 'b' }, { do: 'connect', from: 's', to: 'a' }]);
    const gap = ([a, b]) => [b.x - a.x, b.y - a.y];
    const drawn = ghostOf(all.now(), suggestionsOf(all.source)[0]).put;
    all.person(plan => plan.move('s', 0, 900));
    all.source.answerSuggestion(id, 'accept');
    const pair = [newest(all), newest(all, 'diamond')];
    near(gap(pair), gap(['ellipse', 'diamond'].map(type => drawn.find(each => each.type === type))));
    near([pair[0].y], [drawn.find(each => each.type === 'ellipse').y + 900]);
    for (const arrow of all.now().elements.filter(each => each.type === 'arrow')) assert.ok(arrow.startBinding && arrow.endBinding && boundsOf(arrow).y >= 900, 'each arrow is where its shapes are');
  });

  it('that moves two things beside another keeps them together', async () => {
    const all = await opened();
    const id = all.suggest([{ do: 'move', ids: ['s', 'in'], place: { side: 'right', of: 'other' } }]);
    const gap = () => [all.at('in').x - all.at('s').x, all.at('in').y - all.at('s').y];
    const was = gap();
    all.person(plan => plan.move('other', 0, 5000));
    all.source.answerSuggestion(id, 'accept');
    near(gap(), was);
    assert.ok(all.at('s').y > 3000 && all.at('s').x > 1060);
  });

  it('with a frame around what was moved apart, which holds all of it', async () => {
    for (const edits of [[{ do: 'add', type: 'frame', text: 'Both', around: ['s', 'other'] }], plan => plan.frame('both', 'Both', { around: ['s', 'other'] })]) {
      const all = await opened();
      const id = all.suggest(edits);
      all.person(plan => plan.move('other', 700, 900).move('s', -50, -20));
      all.source.answerSuggestion(id, 'accept');
      const frame = all.now().elements.find(each => each.name === 'Both');
      for (const each of ['s', 'other']) assert.ok(contains(boundsOf(frame), all.box(each)) && all.at(each).frameId === frame.id, `${each} is in it`);
    }
  });

  it('moves a thing within its frame, wherever that is by then', async () => {
    const all = await opened();
    const id = all.suggest([{ do: 'move', ids: ['in'], dx: 100, dy: 0 }]);
    all.person(plan => plan.move('f', 1000, 0));
    all.source.answerSuggestion(id, 'accept');
    near([all.at('in').x, all.at('in').y], [1120, 320]);
  });

  it('turns new words with a shape that was turned', async () => {
    const all = await opened();
    const id = all.suggest(plan => plan.setText('other', 'Turned'));
    all.apply(turnOps(all.now(), new Set(['other']), Math.PI / 4, middleOf(all.box('other')), roughMeter));
    all.source.answerSuggestion(id, 'accept');
    assert.equal(all.now().elements.find(each => each.containerId === 'other').angle, all.at('other').angle);
  });

  it('in parts: what waits on lands by what was accepted, wherever that went, and undo brings it back', async () => {
    const all = await opened();
    const id = all.suggest(plan => plan.shape('a', 'ellipse', { place: { side: 'bottom', of: 's' } }).shape('b', 'diamond', { place: { side: 'bottom', of: 'a' } }));
    const drawn = ghostOf(all.now(), suggestionsOf(all.source)[0]).put;
    const gap = drawn[1].y - drawn[0].y;
    all.person(plan => plan.move('s', 200, 0));
    all.source.answerSuggestion(id, 'accept', { only: ['a'] });
    near([all.at('a').x], [drawn[0].x + 200]);
    all.person(plan => plan.move('a', 0, 800));
    all.source.answerSuggestion(id, 'accept', { only: ['b'] });
    near([all.at('b').y - all.at('a').y], [gap]);
    all.source.undo();
    all.source.undo();
    all.source.undo();
    assert.deepEqual(['a', 'b'].map(each => all.at(each) !== undefined), [false, false]);
    assert.equal(all.source.answerSuggestion(id, 'accept').status, 'applied');
    near([all.at('b').y - all.at('a').y], [gap]);
  });

  it('also after a restart', async () => {
    const kept = new Map();
    const storage = { get: async key => structuredClone(kept.get(key)), set: async (key, value) => void kept.set(key, structuredClone(value)), delete: async key => void kept.delete(key) };
    const all = await opened(start(), { storage });
    const id = all.suggest([{ do: 'add', type: 'ellipse', place: { side: 'right', of: 's' } }]);
    const [was] = ghostOf(all.now(), suggestionsOf(all.source)[0]).put;
    await all.source.close();
    const next = await opened(start(), { storage });
    next.person(plan => plan.move('s', 0, 2000));
    next.source.answerSuggestion(id, 'accept');
    near([newest(next).x, newest(next).y], [was.x, was.y + 2000]);
  });
});

describe('an accepted suggestion says what it could not do', () => {
  it('and puts its words on a shape whose own were taken off', async () => {
    const all = await opened();
    const id = all.suggest(plan => plan.setText('s', 'Done'));
    all.person(plan => plan.setText('s', ''));
    assert.ok(ghostOf(all.now(), suggestionsOf(all.source)[0]).steps.some(({ to }) => to === 'Done'), 'it is shown');
    const { status, missed } = all.source.answerSuggestion(id, 'accept');
    assert.deepEqual([status, missed, words(all), all.now().elements.find(each => each.originalText === 'Done').containerId], ['applied', undefined, ['Done'], 's']);
    all.source.undo();
    assert.deepEqual([words(all), suggestionsOf(all.source).length], [[], 1]);
    assert.equal(all.source.answerSuggestion(id, 'accept', { only: ['s'] }).status, 'applied');
    assert.deepEqual(words(all), ['Done']);
  });

  it('and leaves words that a person put there instead', async () => {
    const all = await opened();
    const id = all.suggest(plan => plan.setText('s', 'Done'));
    all.person(plan => plan.setText('s', ''));
    all.person(plan => plan.setText('s', 'Mine'));
    all.source.answerSuggestion(id, 'accept');
    assert.deepEqual(words(all), ['Done', 'Mine']);
  });

  for (const [what, edits, change, status, missed] of [
    ['new words for a shape that is gone', plan => plan.setText('s', 'Done'), plan => plan.remove('s'), 'refused'],
    ['a new look for a shape that is gone', plan => plan.style('s', { strokeColor: '#e03131' }), plan => plan.remove('s'), 'refused'],
    ['an arrow to a shape that is gone', plan => plan.arrow('to', 's', 'other'), plan => plan.remove('s'), 'applied', 'NO_ELEMENT'],
    ['two shapes, one of them gone', plan => plan.setText('s', 'Done').setText('other', 'Done too'), plan => plan.remove('s'), 'applied', 'NO_ELEMENT'],
    ['what is gone already', plan => plan.remove('s'), plan => plan.remove('s'), 'unchanged'],
    ['what a person did meanwhile', plan => plan.setText('s', 'Done'), plan => plan.setText('s', 'Done'), 'unchanged'],
  ])
    it(`${what}: ${status}${missed ? ' in part' : ''}`, async () => {
      const all = await opened();
      const id = all.suggest(edits);
      all.person(change);
      const result = all.source.answerSuggestion(id, 'accept');
      assert.deepEqual([result.status, result.missed?.code], [status, missed]);
      assert.equal(suggestionsOf(all.source).length, status === 'refused' ? 1 : 0, 'one that did nothing waits on');
      if (missed) {
        const decision = await all.ada.waitForReview(id);
        assert.equal(decision.outcome, 'accepted-in-part');
        assert.ok(decision.unacceptedIds.includes(result.missed.elementId));
      }
      if (status !== 'refused') return;
      assert.equal(result.reason, 'not-found');
      all.source.undo();
      assert.equal(all.source.answerSuggestion(id, 'accept').status, 'applied');
    });
});

it('a shape that was accepted in another window is not put there twice, though it was suggested with fewer fields', async () => {
  const all = await opened();
  const ops = [{ op: 'add', elements: [{ id: 'new', type: 'rectangle', x: 900, y: 0, width: 90, height: 60 }] }];
  const { suggestionId } = reader(all.source, { id: 'bo' }).apply(ops);
  assert.equal(all.source.apply(ops, { by: 'person' }).status, 'applied');
  const { length } = all.source.getState().drawing.elements;
  assert.equal(all.source.answerSuggestion(suggestionId, 'accept').status, 'unchanged');
  assert.deepEqual([all.source.getState().drawing.elements.length, suggestionsOf(all.source).length], [length, 0]);
});

describe('what an edit names has to be as it was read', () => {
  for (const [what, edits, change] of [
    ['beside', plan => plan.shape('new', 'ellipse', { place: { side: 'bottom', of: 's' } }), plan => plan.move('s', 0, 10)],
    ['beside, reworded', plan => plan.shape('new', 'ellipse', { place: { side: 'bottom', of: 's' } }), plan => plan.setText('s', 'Stop')],
    ['inside', plan => plan.shape('new', 'ellipse', { place: { side: 'inside', of: 'f' } }), plan => plan.move('f', 0, 10)],
    ['around', plan => plan.frame('new', 'New', { around: ['s'] }), plan => plan.move('s', 0, 10)],
    ['the shape of a label', plan => plan.setText('s', 'New'), plan => plan.style('s', { strokeColor: '#e03131' })],
    ['one end of an arrow', plan => plan.arrow('new', 'other', 's'), plan => plan.setText('s', 'Stop')],
    ['the frame of what moves', plan => plan.move('in', 10, 0), plan => plan.move('f', 0, 10)],
  ])
    for (const mode of ['direct', 'suggest'])
      for (const isBased of [false, true])
        it(`${what}: ${mode}${isBased ? ' with `base`' : ''}`, async () => {
          const all = await opened();
          const agent = all.source.agent({ id: 'bo' });
          const { revision: base } = agent.read();
          const given = edits(sketch(all.now())).ops();
          all.person(change);
          const result = agent.apply(given, { mode, ...(isBased ? { base } : {}) });
          assert.deepEqual([result.status, result.reason], ['refused', 'changed-since']);
        });
});
