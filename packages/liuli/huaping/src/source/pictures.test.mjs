// A picture that is on its way: it is no reason to wait for a save or to stay, and one that never comes is given up.
import { describe, it } from 'node:test';
import assert from 'node:assert/strict';
import { setLx } from '@lingxia/logic/testing';
import { parseDrawing, serializeDrawing, sketch } from '../schema/index.ts';
import { channel } from '../testing/make.mjs';
import { device, pass, server, takeOverTime } from '../testing/world.mjs';
import { createHuapingSources } from './index.ts';

takeOverTime();

async function board(more = {}, disk = device()) {
  const store = server();
  const sources = createHuapingSources(() => ({ storage: disk.handle(), load: store.load, save: store.save, ...more }));
  const page = channel();
  sources.serve({ drawing: 'board', role: 'editor' }, page);
  await pass(10);
  const source = await sources.open('board');
  return { store, sources, source, page, pictures: () => source.getState().drawing.elements.filter(({ type }) => type === 'image').length };
}
const draw = source => source.edit(plan => plan.text('mine', 'mine', [0, 0]), { by: 'person' });
const files = (...names) => names.map(name => ({ path: name, name, size: 10, type: 'image/png' }));

describe('a picture', () => {
  it('that is being picked holds up neither a save nor the end of the source', async () => {
    const { source, page, store } = await board({ pickImage: () => new Promise(() => {}) });
    page.say({ t: 'pick-image', x: 0, y: 0, most: 100 });
    draw(source);
    assert.equal((await source.save()).status, 'saved');
    assert.match(store.file.text, /mine/);
    assert.equal(source.getState().unsaved, 'none', 'nothing is chosen yet');
    page.leave();
    assert.equal((await source.close()).status, 'closed');
  });

  // Naming a picture by its content takes real time.
  const real = ms => new Promise(resolve => setTimeout(resolve, ms));
  /** The system, whose answers about a picture come when a test lets them. */
  const system = () => {
    const waiting = new Map();
    setLx({
      media: { imageInfo: path => new Promise(resolve => waiting.set(path, () => resolve({ width: 40, height: 20, type: 'image/png' }))) },
      fs: { file: path => ({ bytes: async () => new TextEncoder().encode(path), base64: async () => btoa(path) }) },
    });
    return async path => { waiting.get(path)(); await real(15); await pass(1); };
  };
  const ended = async promise => { let result; promise.then(value => (result = value)); await pass(1); return result; };
  const drop = (page, ...names) => page.say({ t: 'pick-image', x: 0, y: 0, most: 100, files: files(...names) });

  it('is unsaved from the drop on, and a save waits for it', async () => {
    const read = system();
    const { source, sources, page, store } = await board();
    drop(page, 'photo');
    await pass(1_000);
    assert.deepEqual([source.getState().saveStatus, source.getState().unsaved], ['dirty', 'in-memory']);
    const saving = source.save();
    await pass(5_000);
    assert.equal(await ended(saving), undefined);
    await read('photo');
    assert.equal((await saving).status, 'saved');
    assert.match(store.file.text, /"type": ?"image"/);
    drop(page, 'other');
    await pass(1);
    const closing = source.close();
    await pass(5_000);
    assert.equal(await ended(closing), undefined);
    await read('other');
    assert.equal((await closing).status, 'closed');
    assert.equal((await sources.open('board')).getState().drawing.elements.length, 2);
  });

  it('goes on the drawing it was dropped on, though an earlier draft can be read meanwhile', async () => {
    const read = system();
    const disk = device();
    const before = (await board({}, disk)).source;
    draw(before);
    await before.close();
    disk.mode.fails = what => what === 'get';
    const opening = board({}, disk);
    await pass(1_000);
    const { source, page, pictures } = await opening;
    drop(page, 'photo');
    disk.mode.fails = () => false;
    await pass(5_000);
    const { drawing, waiting } = source.getState();
    assert.deepEqual([drawing.elements.length, waiting.map(({ kind }) => kind)], [0, ['unread-draft']]);
    await read('photo');
    await pass(60_000);
    assert.deepEqual([pictures(), source.getState().waiting.map(({ kind }) => kind)], [1, ['unread-draft']]);
  });

  it('that takes longer than ten seconds is saved later, which is said', async () => {
    const read = system();
    const { source, page, store, pictures } = await board({ saveMode: 'auto' });
    drop(page, 'photo', 'slow');
    draw(source);
    const saving = source.save();
    await pass(6_000);
    await read('photo');
    assert.equal(await ended(saving), undefined);
    await pass(5_000);
    assert.equal((await saving).status, 'saved');
    assert.match(store.file.text, /mine/);
    assert.equal(page.last('problem').problem.code, 'PICTURE_LATE');
    assert.deepEqual([source.getState().saveStatus, source.getState().unsaved], ['dirty', 'in-memory']);
    const closing = source.close();
    await pass(10_000);
    assert.deepEqual(await closing, { status: 'failed', error: 'A picture is still being read.' });
    await read('slow');
    assert.equal(pictures(), 2);
    await pass(60_000);
    assert.match(store.file.text, /"type": ?"image"/);
    assert.deepEqual([source.getState().saveStatus, source.getState().unsaved], ['saved', 'none']);
  });

  it('that comes after a copy was written keeps the drawing it is on, and the question about the other version', async () => {
    const read = system();
    const copies = [];
    const { source, page, store, pictures } = await board({ saveAs: async ({ text }) => { copies.push(text); return { status: 'saved' }; } });
    draw(source);
    Object.assign(store.file, { text: serializeDrawing(sketch().text('theirs', 'theirs', [0, 0]).drawing()), version: '7' });
    assert.equal((await source.save()).status, 'conflict');
    drop(page, 'photo');
    const [{ id }] = source.getState().waiting;
    const answering = source.answerConflict(id, 'copy');
    await pass(5_000);
    const saving = source.save();
    await pass(6_000);
    assert.equal(copies.length, 1);
    await read('photo');
    assert.deepEqual([await answering, (await saving).status], [{ status: 'refused', reason: 'edited-meanwhile' }, 'conflict']);
    assert.deepEqual([pictures(), source.getState().waiting.map(each => each.id)], [1, [id]]);
  });

  it('that never comes keeps none of the others back', async () => {
    const read = system();
    const { source, page, pictures } = await board();
    drop(page, 'good', 'hangs', 'other');
    await pass(1);
    await read('good');
    for (let i = 0; i < 7; i++) await pass(5_000);
    await read('other');
    assert.equal(pictures(), 2);
    assert.equal(page.last('problem').problem.code, 'BAD_PICTURE');
    assert.equal((await source.save()).status, 'saved');
    await pass(1_000);
    assert.equal(source.getState().unsaved, 'none');
  });
});
