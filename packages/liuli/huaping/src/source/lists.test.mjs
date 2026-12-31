// What an app knows of drawings it does not show: in a list, after a restart, under another name, and when their file comes back.
import { after, before, it } from 'node:test';
import assert from 'node:assert/strict';
import { serializeDrawing } from '../schema/index.ts';
import { channel, flow, reader, suggestionsOf, waitingOf } from '../testing/make.mjs';
import { createHuapingSources, createHuapingTools, deviceSourceOptions, fileSourceOptions } from './index.ts';

const { timeout } = AbortSignal;
const { error } = console;
before(() => {
  console.error = () => {};
  // A second of the source's waits is ten milliseconds here.
  AbortSignal.timeout = ms => timeout.call(AbortSignal, Math.ceil(ms / 100));
});
after(() => {
  AbortSignal.timeout = timeout;
  console.error = error;
});

const wait = ms => new Promise(resolve => setTimeout(resolve, ms));
const memory = (kept = new Map()) => ({ kept, get: async key => structuredClone(kept.get(key)), set: async (key, value) => void kept.set(key, structuredClone(value)), delete: async key => void kept.delete(key) });
const move = (source, x) => source.edit(plan => plan.move('login', x, 0), { by: 'person' });
const xOf = source => source.getState().drawing.elements.find(({ id }) => id === 'login').x;

const listed = async (drawings, key = 'k') => {
  const list = createHuapingTools({ drawings, list: () => [{ key, title: 'Plan' }] }).find(({ name }) => name === 'huaping_list');
  return (await list.run({}, { caller: { appId: 'app' }, conversation: '1' })).data.drawings[0];
};

for (const [where, optionsOf] of Object.entries({
  'in a store of the app': storage => ({ storage, load: async () => ({ drawing: flow(), version: '1' }), save: async () => ({ status: 'failed', error: 'offline' }) }),
  'on the device': storage => ({ ...deviceSourceOptions(storage, 'drawings/k'), saveMode: 'manual' }),
}))
  it(`a list says after a restart what waits in a drawing ${where}, and does not load it`, async () => {
    const storage = memory();
    const run = () => createHuapingSources(key => (key === 'k' ? optionsOf(storage) : null));
    const drawings = run();
    assert.deepEqual(await drawings.overview('k'), { saved: true, suggestionCount: 0, viewers: 0 });
    const source = await drawings.open('k');
    source.edit(plan => plan.shape('mine', 'ellipse', [0, 900, 90, 90]), { by: 'person' });
    reader(source, { id: 'ada' }).edit(plan => plan.shape('hers', 'ellipse', [200, 900, 90, 90]));
    const before = { saved: false, suggestionCount: 1, viewers: 0 };
    assert.deepEqual(await drawings.overview('k'), before);
    await drawings.saveAll();
    const next = run();
    assert.deepEqual(await next.overview('k'), where === 'on the device' ? { ...before, saved: true } : before);
    assert.deepEqual([(await listed(next)).waiting, next.peek('k')], [1, undefined]);
    assert.equal(await next.overview('other'), null);
  });

it('a list leaves out a number that the device cannot tell', async () => {
  const storage = { ...memory(), get: async () => { throw new Error('locked'); } };
  const drawings = createHuapingSources(() => ({ storage }));
  await assert.rejects(drawings.overview('k'), /locked/);
  assert.deepEqual(await listed(drawings), { key: 'k', title: 'Plan', isOnScreen: false });
});

it('a list is told when what it shows of a drawing changes, and not at every line drawn', async () => {
  const drawings = createHuapingSources(() => ({ load: async () => ({ drawing: flow(), version: '1' }), save: async () => ({ status: 'saved', version: '2' }), remove: async () => {} }));
  const source = await drawings.open('k');
  const told = [];
  const stop = drawings.subscribe(key => told.push(key));
  const page = channel();
  drawings.serve({ drawing: 'k', role: 'editor' }, page);
  await wait(5);
  assert.equal((await drawings.overview('k')).viewers, 1);
  for (let x = 1; x <= 5; x++) move(source, x);
  assert.deepEqual(told, ['k', 'k'], 'a page came, and then there was something to save');
  told.length = 0;
  reader(source, { id: 'ada' }).edit(plan => plan.move('session', 5, 0));
  source.answerSuggestion(suggestionsOf(source)[0].id, 'reject');
  assert.deepEqual(told, ['k', 'k']);
  told.length = 0;
  await drawings.remove('k');
  assert.ok(told.includes('k'));
  stop();
});

it('a drawing renamed while it is open has its new name on boards, for agents and in its state', async () => {
  let name = 'Old';
  const drawings = createHuapingSources(() => ({ label: () => name, load: async () => ({ drawing: flow(), version: '1' }), save: async () => ({ status: 'saved', version: '2' }) }));
  const source = await drawings.open('k');
  const page = channel();
  drawings.serve({ drawing: 'k', role: 'editor' }, page);
  await wait(5);
  name = 'New';
  await source.refresh();
  assert.equal(source.getState().label, 'New');
  assert.equal(page.last('state').state.label, 'New');
  const edit = createHuapingTools({ drawings, list: () => [] }).find(tool => tool.name === 'huaping_edit');
  const { summary } = await edit.assess({ key: 'k', edits: [{ do: 'delete', ids: ['arrow'] }] }, { caller: { appId: 'app' }, conversation: '1', language: 'en' });
  assert.match(summary, /New/);
});

it('a file picked again under another handle goes on with the work that was not in it', async () => {
  const storage = memory();
  const disk = { text: serializeDrawing(flow()), version: '1' };
  const handle = name => ({
    name,
    stat: async () => ({ version: disk.version, writable: true }),
    readText: async () => ({ ...disk, writable: true }),
    write: async (text, { baseVersion }) => {
      if (baseVersion !== disk.version) return { outcome: 'conflict', version: disk.version };
      Object.assign(disk, { text, version: `${disk.version}+` });
      return { outcome: 'saved', version: disk.version };
    },
  });
  const run = (find, kept) => createHuapingSources(() => ({ ...fileSourceOptions(find), storage: kept }));
  const before = await run(() => ({ ...handle('plan.excalidraw'), write: async () => { throw new Error('offline'); } }), storage).open('k');
  move(before, 40);
  const mine = xOf(before);
  await wait(60);
  let file = null;
  const source = await run(() => file, memory(new Map(storage.kept))).open('k');
  assert.deepEqual([source.getState().missing, xOf(source), waitingOf(source, 'restored-draft').length], ['access-revoked', mine, 1]);
  assert.equal((await source.save()).status, 'missing');
  file = handle('plan (2).excalidraw');
  assert.deepEqual(await source.refresh(), { status: 'unchanged' });
  assert.deepEqual([source.getState().missing, source.getState().label, xOf(source)], [undefined, 'plan (2).excalidraw', mine]);
  assert.equal((await source.save()).status, 'saved');
  assert.ok(disk.text.includes(`"x": ${mine}`));
});

it('nothing opens where the file is out of reach and no draft is left', async () => {
  const drawings = createHuapingSources(() => ({ ...fileSourceOptions(() => null), storage: memory() }));
  await assert.rejects(drawings.open('k'));
  const page = channel();
  drawings.serve({ drawing: 'k', role: 'editor' }, page);
  assert.equal((await page.closed).error.data.missing, 'access-revoked');
});
