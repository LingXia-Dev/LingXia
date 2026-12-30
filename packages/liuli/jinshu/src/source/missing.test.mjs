import assert from 'node:assert/strict';
import { test } from 'node:test';
import { createDocument, paragraph, plainText } from '../schema/internal.ts';
import { wait } from '../testing/clock.mjs';
import { createJinshuSource, loadFirst, restoredOf } from '../testing/source.mjs';
import { createJinshuSources } from './index.ts';

test('a deleted file leaves its last words on the device and asks on reopening', async () => {
  const doc = createDocument({ blocks: [paragraph('Last copy')] });
  for (const format of ['json', 'markdown']) for (const how of ['load', 'reload', 'refresh', 'save']) {
    const disk = new Map();
    let gone = false;
    const options = () => ({
      format, storage: {
        get: async key => structuredClone(disk.get(key)),
        set: async (key, value) => void disk.set(key, structuredClone(value)),
        delete: async key => void disk.delete(key),
      },
      load: async () => gone ? null : { doc, version: 'v1' },
      ...(how === 'refresh' ? { getVersion: async () => ({ missing: 'not-found' }) } : {}),
      save: async () => ({ status: 'missing' }),
      remove: async () => {},
    });
    const documents = createJinshuSources(options);
    const source = how === 'load' ? createJinshuSource({ key: 'k', ...options(), defaultDoc: doc }) : await documents.open('k');
    gone = true;
    if (how === 'load') await loadFirst(source);
    else if (how === 'save') await source.save();
    else await source.refresh({ discardEdits: how === 'reload' });
    await wait(50);
    const state = source.getState();
    assert.deepEqual([state.missing, state.saveStatus, state.unsaved], ['not-found', 'dirty', 'on-device'], format + how);
    if (how !== 'load') assert.deepEqual(await documents.saveAll(), { status: 'safe' });
    const next = createJinshuSources(options);
    const opened = await next.open('k');
    assert.ok(restoredOf(opened));
    assert.equal(plainText(opened.getState().doc.blocks[0].runs), 'Last copy');
    assert.equal((await next.remove('k')).status, 'removed');
    assert.equal(opened.getState().unsaved, 'none');
    assert.equal((await next.saveAll()).status, 'safe');
    assert.equal(await next.open('k'), null);
  }
});

async function deleted(format, options = {}) {
  const disk = new Map();
  const bytes = text => format === 'json' ? JSON.stringify(createDocument({ blocks: [paragraph(text, { id: 'p' })] }), null, 2) + '\n' : text + '\n';
  const file = { text: bytes('Original'), version: '1' };
  const copies = [];
  const run = () => createJinshuSources(() => ({
    format, storage: {
      get: async key => structuredClone(disk.get(key)),
      set: async (key, value) => void disk.set(key, structuredClone(value)),
      delete: async key => void disk.delete(key),
    },
    load: async () => file.failure ?? (file.text === null ? null : { ...file }),
    getVersion: async () => file.text === null ? { missing: 'not-found' } : { version: file.version },
    save: async ({ text }) => (file.text = text, { status: 'saved', version: '2' }),
    saveAs: async ({ text }) => (copies.push(text), { status: 'saved' }),
    ...options,
  }));
  const docs = run();
  const source = await docs.open('k');
  file.text = null;
  await source.refresh();
  await wait(10);
  return { source, file, copies, bytes, reopen: () => run().open('k') };
}

const edit = source => source.apply([{ op: 'edit', id: source.getState().doc.blocks[0].id, find: 'Original', replace: 'Edited' }], { by: 'person' });
const stateOf = ({ missing, saveStatus, unsaved }) => [missing, saveStatus, unsaved];
const first = source => plainText(source.getState().doc.blocks[0].runs);

for (const format of ['json', 'markdown']) {
  test(format + ' saving a copy or giving it up settles only the words covered by the answer', async () => {
    for (const answer of ['saveAs', 'discard', 'copy', 'late']) {
      const started = Promise.withResolvers(), finish = Promise.withResolvers();
      const { source, reopen, file, bytes, copies } = await deleted(format, answer === 'late' ? { saveAs: async () => (started.resolve(), finish.promise) } : {});
      let page = source;
      if (answer === 'late') {
        const out = page.saveAs();
        await started.promise;
        edit(page);
        finish.resolve({ status: 'saved' });
        await out;
      } else {
        if (answer === 'discard') {
          page = await reopen();
          const discard = () => page.answerRestoredDraft(restoredOf(page).id, 'discard');
          for (file.failure of [{ missing: 'access-revoked' }, { invalid: true }]) {
            assert.equal((await discard()).status, 'failed');
            assert.equal(page.getState().unsaved, 'on-device');
          }
          delete file.failure;
          assert.equal((await discard()).status, 'settled');
        } else if (answer === 'copy') {
          file.text = bytes('Other');
          const conflict = await page.refresh();
          file.text = null;
          await page.refresh();
          assert.equal((await page.answerConflict(conflict.id, 'copy')).status, 'settled');
        } else await page.saveAs();
        if (answer !== 'discard') assert.deepEqual(copies, [bytes('Original')]);
        await wait(30);
        assert.deepEqual(stateOf(page.getState()), ['not-found', 'saved', 'none'], answer);
        assert.equal(first(page), 'Original');
        assert.equal(await reopen(), null);
        edit(page);
      }
      await wait(30);
      assert.deepEqual(stateOf(page.getState()), ['not-found', 'dirty', 'on-device'], answer);
      assert.equal(first(await reopen()), 'Edited');
    }
  });

  test(format + ' the only copy survives a different file at its path, even at the same version', async () => {
    for (const check of ['refresh', 'reload', 'load', 'save', 'restart']) for (const same of [false, true]) {
      const { source, file, bytes, reopen } = await deleted(format);
      if (check === 'restart') {
        edit(source);
        await wait(20);
      }
      const ours = first(source);
      const theirs = same ? ours : 'Replacement';
      file.text = bytes(theirs);
      if (check === 'reload') file.version = '2';
      if (check === 'load') await loadFirst(source);
      else if (check === 'save') await source.save();
      else if (check !== 'restart') await source.refresh({ discardEdits: check === 'reload' });
      const page = check === 'restart' ? await reopen() : source;
      assert.equal(file.text, bytes(theirs), check);
      if (same) {
        assert.deepEqual(stateOf(page.getState()), [undefined, 'saved', 'none'], check);
        assert.deepEqual(page.getState().waiting, []);
      } else if (check === 'restart') {
        assert.equal(first(page), theirs);
        assert.ok(page.getState().waiting.some(item => item.kind === 'aside-draft' && item.text.includes(ours)));
      } else {
        assert.equal(first(page), ours);
        const { waiting, saveStatus } = page.getState();
        assert.equal(saveStatus, 'conflict', check);
        await page.answerConflict(waiting.find(item => item.kind === 'conflict').id, 'theirs');
        assert.equal(first(page), theirs);
        page.undo();
        assert.equal(first(page), ours);
      }
    }
  });
}

for (const format of ['json', 'markdown']) test(format + ' a conflict the app was closed on is a conflict again, never a deleted file', async () => {
  const bytes = text => format === 'json' ? JSON.stringify(createDocument({ blocks: [paragraph(text, { id: 'p' })] })) : text + '\n';
  for (const comesBack of ['online', 'offline']) {
    const disk = new Map();
    const store = { text: bytes('Original'), version: 1, isOnline: true };
    const ask = answer => {
      if (!store.isOnline) throw new Error('No network');
      return answer();
    };
    const run = () => createJinshuSources(() => ({
      format, saveMode: 'manual',
      storage: { get: async key => structuredClone(disk.get(key)), set: async (key, value) => void disk.set(key, structuredClone(value)), delete: async key => void disk.delete(key) },
      getVersion: async () => ask(() => ({ version: `${store.version}` })),
      load: async () => ask(() => ({ text: store.text, version: `${store.version}` })),
      save: async ({ text, baseVersion }) => ask(() => {
        if (baseVersion !== `${store.version}`) return { status: 'conflict', remoteVersion: `${store.version}`, remoteText: store.text };
        Object.assign(store, { text, version: store.version + 1 });
        return { status: 'saved', version: `${store.version}` };
      }),
    }));
    const source = await run().open('k');
    Object.assign(store, { text: bytes('Theirs'), version: 2 });
    source.apply([{ op: 'edit', id: source.getState().doc.blocks[0].id, find: 'Original', replace: 'Mine' }], { by: 'person' });
    assert.equal((await source.save()).status, 'conflict');
    await wait(50);

    store.isOnline = comesBack === 'online';
    const page = await run().open('k');
    const words = () => plainText(page.getState().doc.blocks[0].runs);
    assert.equal(page.getState().missing, undefined, comesBack);
    assert.equal(words(), 'Mine');
    if (comesBack === 'offline') {
      assert.equal(page.getState().checkError, 'No network');
      store.isOnline = true;
      await page.refresh();
    }
    if (!page.getState().waiting.some(item => item.kind === 'conflict')) await page.save();
    const { id } = page.getState().waiting.find(item => item.kind === 'conflict');
    assert.equal(store.text, bytes('Theirs'), 'nothing is written over');
    await page.answerConflict(id, 'mine');
    assert.equal((await page.save()).status, page.getState().unsaved === 'none' ? 'saved' : '');
    assert.equal(words(), 'Mine');
    assert.match(store.text, /Mine/);
  }
});
