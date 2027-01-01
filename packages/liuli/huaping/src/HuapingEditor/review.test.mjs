// What the notices, the find bar and the menu do to the board itself.
import assert from 'node:assert/strict';
import { test } from 'node:test';
import { drawn } from '../testing/harness.mjs';
import { alive, broad, fileOf, keysOf, middleOf, open, press, saved, seeded, tap } from '../testing/board.mjs';
import { sketch } from '../schema/index.ts';
import { byId, reader, shape } from '../testing/make.mjs';

const has = (screen, id) => screen.queryAll(node => node.testId === id).length > 0;
const click = (screen, id) => screen.press(screen.getByTestId(id));

const conflicted = async (options = {}) => {
  const source = await seeded({ save: async () => ({ status: 'conflict', remoteVersion: '2', remoteText: fileOf([shape('theirs', 'ellipse', 0, 0, 90, 90)]) }), ...options });
  const screen = await open(source, broad);
  source.apply([{ op: 'delete', ids: ['arrow'] }]);
  await saved(screen, source);
  return { source, screen };
};

test('the drawing saved elsewhere is shown in place of the own one, to read only, and put away again', async () => {
  const { source, screen } = await conflicted();
  click(screen, 'board-conflict-show');
  await screen.settle();
  assert.ok(has(screen, 'board-theirs') && !has(screen, 'board-login'));
  tap(screen, middleOf(screen, 'theirs'));
  screen.command('Mod+D');
  await screen.settle();
  assert.equal(alive(source).length, 4, 'nothing is done to either');
  click(screen, 'board-conflict-show');
  await screen.settle();
  assert.ok(has(screen, 'board-login') && !has(screen, 'board-theirs'));
  source.close();
});

test('to look at the other version ends a line that is being clicked, keeps it, and answers nothing', async () => {
  let stored = { text: fileOf([shape('box', 'rectangle', 100, 150, 160, 80)]), version: '1' };
  const source = await seeded({ load: async () => ({ ...stored }) });
  const screen = await open(source, broad);
  keysOf(screen).letter('a');
  tap(screen, [400, 200]);
  tap(screen, [550, 250]);
  await screen.settle();
  stored = { text: fileOf([shape('theirs', 'ellipse', 0, 0, 90, 90)]), version: '2' };
  await source.refresh();
  await screen.settle();
  const [{ id }] = source.getState().waiting;
  click(screen, 'board-conflict-show');
  await screen.settle();
  assert.ok(has(screen, 'board-theirs'));
  assert.deepEqual([source.getState().waiting.map(each => each.id), alive(source).map(({ type }) => type)], [[id], ['rectangle', 'arrow']]);
  source.close();
});

test('a version saved as a copy is said to be, and one that could not be is not', async () => {
  for (const saved of [true, false]) {
    const { source, screen } = await conflicted({ saveAs: async () => ({ status: saved ? 'saved' : 'canceled' }) });
    click(screen, 'board-conflict-copy');
    await screen.settle();
    assert.equal(has(screen, 'board-copied'), saved);
    assert.equal(has(screen, 'board-conflict'), !saved);
    source.close();
  }
});

test('a suggestion is gone through change by change, and only what was kept is taken', async () => {
  const source = await seeded();
  const screen = await open(source, broad);
  reader(source, { id: 'a1', label: 'Ada' }).apply([{ op: 'add', elements: [shape('far', 'diamond', 6000, 200, 90, 60), shape('near', 'diamond', 100, 300, 90, 60)] }]);
  await screen.settle();
  click(screen, 'board-review-each');
  await screen.settle();
  assert.ok(!has(screen, 'board-login'), 'the change far away came into sight, and not as a dot beside the rest');
  click(screen, 'board-review-keep');
  click(screen, 'board-review-next');
  await screen.settle();
  assert.ok(middleOf(screen, 'login')[0] > 0);
  click(screen, 'board-review-finish');
  await screen.settle();
  assert.ok(byId(source.getState().drawing, 'near'));
  assert.equal(byId(source.getState().drawing, 'far'), undefined);
  source.close();
});

test('the menu mirrors, and gives one shape the look of another', async () => {
  const source = await seeded();
  const screen = await open(source, broad);
  const now = id => byId(source.getState().drawing, id);
  source.apply([{ op: 'update', id: 'login', set: { strokeColor: '#e03131' } }]);
  await screen.settle();
  const choose = async (id, label) => {
    tap(screen, middleOf(screen, id));
    await screen.settle();
    click(screen, 'board-selection-more');
    await screen.settle();
    press(screen, label);
    await screen.settle();
  };
  await choose('login', 'Copy style');
  await choose('session', 'Paste style');
  assert.equal(now('session').strokeColor, '#e03131');
  const keys = keysOf(screen);
  keys.selectAll();
  await screen.settle();
  const before = [now('login').x, now('session').x];
  click(screen, 'board-selection-more');
  await screen.settle();
  press(screen, 'Flip horizontally');
  await screen.settle();
  assert.deepEqual([now('login').x, now('session').x], before.reverse());
  source.close();
});

test('what is found is marked until the search ends', async () => {
  const source = await seeded();
  const screen = await open(source, broad);
  const inked = () => drawn(screen).reduce((sum, { ops }) => sum + ops.length, 0);
  screen.command('Mod+F');
  await screen.settle();
  screen.type(screen.getByTestId('board-find-words'), 'session');
  screen.key(screen.getByTestId('board-find-words'), 'Enter');
  await screen.settle();
  assert.ok(has(screen, 'board-selection'), 'the match is selected');
  const marked = inked();
  click(screen, 'board-find-close');
  await screen.settle();
  assert.ok(!has(screen, 'board-find'));
  assert.ok(inked() < marked);
  source.close();
});

test('a suggestion can be answered while saving fails', async () => {
  const source = await seeded({ save: async () => ({ status: 'failed', error: 'offline' }) });
  const screen = await open(source);
  source.apply([{ op: 'background', color: '#fffce8' }]);
  await saved(screen, source);
  assert.ok(screen.getByTestId('board-save-failed'));
  reader(source, { id: 'a1', label: 'Lingxi' }).apply([{ op: 'update', id: 'login', set: { backgroundColor: '#ffc9c9' } }]);
  await screen.settle();
  assert.ok(screen.getByTestId('board-suggestion'));
  source.close();
});

test('the person is told when what is not saved cannot be kept on the device either', async () => {
  const storage = { get: async () => null, set: async () => { throw new Error('storage is full'); }, delete: async () => {}, has: async () => false };
  const source = await seeded({ storage, save: async () => ({ status: 'saved', version: '2' }) });
  const screen = await open(source);
  source.apply([{ op: 'background', color: '#fffce8' }]);
  for (let i = 0; i < 100 && !source.getState().draftError; i++) await new Promise(resolve => setTimeout(resolve, 100));
  await screen.settle();
  assert.ok(screen.getByTestId('board-not-kept'));
  await saved(screen, source);
  assert.ok(!has(screen, 'board-not-kept'));
  source.close();
});

test('new words are said and ringed one by one, and an arrow goes with the shape it was for', async () => {
  const source = await seeded();
  const screen = await open(source, broad);
  const { drawing } = source.getState();
  const label = drawing.elements.find(({ containerId }) => containerId === 'login').id;
  reader(source, { id: 'a', label: 'Ada' }).apply([
    { op: 'update', id: label, set: { originalText: 'Sign in', text: 'Sign in' } },
    ...sketch(drawing).shape('db', 'rectangle', [600, 300, 100, 60]).arrow('to-db', 'session', 'db', { text: 'rows' }).ops(),
  ]);
  await screen.settle();
  click(screen, 'board-review-each');
  await screen.settle();
  const said = () => screen.queryAll(node => typeof node.text === 'string').map(({ text }) => text).join('\n');
  assert.match(said(), /Login → Sign in/);
  click(screen, 'board-review-next');
  await screen.settle();
  click(screen, 'board-review-keep');
  await screen.settle();
  click(screen, 'board-review-next');
  await screen.settle();
  assert.match(said(), /New arrow: rows/);
  assert.match(said(), /1 change|Accept 1/);
  click(screen, 'board-review-finish');
  await screen.settle();
  assert.ok(!alive(source).some(({ id }) => id === 'db' || id === 'to-db'));
  assert.equal(byId(source.getState().drawing, label).originalText, 'Sign in');
  source.close();
});

test('the notice and preview follow the chosen suggestion as others arrive and leave', async () => {
  const source = await seeded();
  const screen = await open(source, broad);
  const propose = name => reader(source, { id: name, label: name }).edit(plan => plan.shape(name, 'rectangle', [100, 200, 160, 80], { text: name })).suggestionId;
  const first = propose('Ada');
  propose('Bea');
  propose('Cam');
  let preview;
  const check = async (place, name) => {
    await screen.settle();
    assert.ok(screen.getByText(place));
    assert.ok(screen.getByText(name + ' suggests a change'));
    const words = drawn(screen).flatMap(drawing => drawing.texts);
    if (preview !== name) assert.ok(words.includes(name), words.join());
    preview = name;
    for (const other of ['Ada', 'Bea', 'Cam', 'Dee']) if (other !== name) assert.ok(!words.includes(other), words.join());
  };
  await check('1 of 3', 'Ada');
  click(screen, 'board-suggestion-previous');
  await check('3 of 3', 'Cam');
  click(screen, 'board-suggestion-next');
  await check('1 of 3', 'Ada');
  click(screen, 'board-suggestion-next');
  await check('2 of 3', 'Bea');
  propose('Dee');
  await check('2 of 4', 'Bea');
  source.answerSuggestion(first, 'reject');
  await check('1 of 3', 'Bea');
  source.undo();
  await check('2 of 4', 'Bea');
  click(screen, 'board-suggestion-reject');
  await check('2 of 3', 'Cam');
  click(screen, 'board-suggestion-accept');
  await screen.settle();
  assert.ok(screen.getByText('Dee suggests a change'));
  assert.ok(alive(source).some(element => element.id === 'Cam'));
  click(screen, 'board-suggestion-reject');
  await screen.settle();
  assert.ok(screen.getByText('Ada suggests a change'));
  assert.ok(!has(screen, 'board-suggestion-more') && !has(screen, 'board-suggestion-next'));
  source.close();
});

for (const answer of ['Accept', 'Reject']) test(answer + ' all in More answers the waiting suggestions in order, and one Undo brings them back', async () => {
  const source = await seeded();
  const screen = await open(source, broad);
  const names = ['Ada', 'Bea', 'Cam'];
  const agent = reader(source, { id: 'assistant' });
  const ids = names.map((id, i) => agent.edit(plan => plan.shape(id, 'rectangle', [i * 150, 200, 100, 60])).suggestionId);
  await screen.settle();
  click(screen, 'board-suggestion-next');
  await screen.settle();
  click(screen, 'board-suggestion-more');
  await screen.settle();
  press(screen, answer + ' all');
  await screen.settle();
  assert.equal(source.getState().waiting.length, 0);
  assert.deepEqual(alive(source).map(element => element.id).filter(id => names.includes(id)).sort(), answer === 'Accept' ? names : []);
  assert.deepEqual(agent.read({ since: 0 }).reviews.map(each => each.suggestionId), ids);
  click(screen, 'board-undo');
  await screen.settle();
  assert.equal(source.getState().waiting.length, 3);
  assert.deepEqual(alive(source).filter(({ id }) => names.includes(id)), []);
  source.close();
});
