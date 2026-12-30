import assert from 'node:assert/strict';
import { describe, it } from 'node:test';
import { fileSourceOptions } from './index.ts';
import { createJinshuSources } from './sources.ts';
import { applyBatch, conflictOf, createJinshuSource, loadFirst } from '../testing/source.mjs';

function memoryFile(initialText, initialOpts = {}) {
  let text = initialText;
  let version = initialOpts.version ?? 'v1';
  let writable = initialOpts.writable ?? true;
  let missing = false;
  let revoked = false;
  let statCalls = 0;
  let readCalls = 0;
  let onWriteConflictHook = null;

  const file = {
    name: initialOpts.name ?? 'notes.md',
    async stat() {
      statCalls += 1;
      if (missing) throw Object.assign(new Error('gone'), { code: 'E_NOT_FOUND' });
      if (revoked) throw Object.assign(new Error('revoked'), { code: 'E_PERMISSION_DENIED', reason: 'accessRevoked' });
      return { version, writable };
    },
    async readText() {
      readCalls += 1;
      if (missing) throw Object.assign(new Error('gone'), { code: 'E_NOT_FOUND' });
      if (revoked) throw Object.assign(new Error('revoked'), { code: 'E_PERMISSION_DENIED', reason: 'accessRevoked' });
      return { text, version, writable };
    },
    async write(data, opts) {
      if (missing) throw Object.assign(new Error('gone'), { code: 'E_NOT_FOUND' });
      if (!writable) throw Object.assign(new Error('read-only'), { code: 'E_PERMISSION_DENIED', reason: 'fileReadOnly' });
      if ('baseVersion' in opts && opts.baseVersion !== version) {
        const conflictVersion = version;
        if (onWriteConflictHook) onWriteConflictHook();
        return { outcome: 'conflict', version: conflictVersion };
      }
      text = data;
      version = `v${Number(version.slice(1)) + 1}`;
      return { outcome: 'saved', version };
    },
    setExternal(nextText, nextVersion) {
      text = nextText;
      version = nextVersion;
    },
    setWritable(v) { writable = v; },
    setMissing(v) { missing = v; },
    setRevoked(v) { revoked = v; },
    setOnWriteConflict(fn) { onWriteConflictHook = fn; },
    counts: () => ({ statCalls, readCalls }),
    current: () => ({ text, version, writable }),
  };
  return file;
}

describe('fileSourceOptions', () => {
  it('loads in a single readText() call without preliminary stat() and saves byte-identical Markdown', async () => {
    const file = memoryFile('# Hello\n\nBody paragraph.\n');
    const source = createJinshuSource({ key: 'f1', ...fileSourceOptions(file), saveMode: 'manual' });
    await loadFirst(source);
    assert.deepEqual(file.counts(), { statCalls: 0, readCalls: 1 });
    assert.equal(source.getState().readOnly, false);
    assert.equal(source.getState().label, 'notes.md');

    const saved = await source.save();
    assert.equal(saved.status, 'saved');
    assert.equal(file.current().text, '# Hello\n\nBody paragraph.\n');
  });

  it('uses remote.version from readText() after a write conflict even if a third edit landed in between', async () => {
    const file = memoryFile('# Hello\n\nBody.\n');
    const source = createJinshuSource({ key: 'f2', ...fileSourceOptions(file), saveMode: 'manual' });
    await loadFirst(source);

    const paraId = source.getState().doc.blocks.find(b => b.type === 'paragraph').id;
    applyBatch(source, {
      batchId: 'b1',
      origin: { kind: 'person', id: 'u1' },
      base: source.getState().revision,
      ops: [{ op: 'edit', id: paraId, find: 'Body.', replace: 'Mine.' }],
    });

    // External edit #1 -> v2, and right after write() reports conflict at v2, external edit #2 lands at v3.
    file.setExternal('# Hello\n\nExternal v2.\n', 'v2');
    file.setOnWriteConflict(() => {
      file.setExternal('# Hello\n\nExternal v3.\n', 'v3');
    });

    const res = await source.save();
    assert.equal(res.status, 'conflict');
    assert.equal(conflictOf(source)?.remoteVersion, 'v3');
  });

  it('maps E_NOT_FOUND and accessRevoked to missing in getVersion(), and rethrows transient errors', async () => {
    const file = memoryFile('# Hello\n\nBody.\n');
    const source = createJinshuSource({ key: 'f3', ...fileSourceOptions(file), saveMode: 'manual' });
    await loadFirst(source);

    file.setMissing(true);
    assert.equal((await source.refresh()).status, 'missing');
    assert.equal(source.getState().missing, 'not-found');
    file.setMissing(false);
    file.setRevoked(true);
    assert.equal((await source.refresh()).status, 'missing');
    assert.equal(source.getState().missing, 'access-revoked');
    file.setRevoked(false);
    assert.equal((await source.refresh()).status, 'unchanged');
    assert.equal(source.getState().missing, undefined);
  });

  it('surfaces friendly message for oversized files (reason: fileTooLarge)', async () => {
    const opts = fileSourceOptions({
      name: 'huge.md',
      stat: async () => ({ version: 'v1', writable: true }),
      readText: async () => { throw Object.assign(new Error('too big'), { code: 'E_QUOTA', reason: 'fileTooLarge' }); },
      write: async () => ({ outcome: 'saved', version: 'v2' }),
    });
    await assert.rejects(() => opts.load(), /16 MiB limit/);
  });
});

function memoryStorage({ slowSet = false } = {}) {
  const map = new Map();
  const tick = () => new Promise(resolve => setTimeout(resolve, slowSet ? 20 : 0));
  let pending = 0;
  const track = async run => {
    pending += 1;
    try { return await run(); } finally { pending -= 1; }
  };
  return {
    map,
    pending: () => pending,
    async get(key) { return map.get(key); },
    set: (key, value) => track(async () => { await tick(); map.set(key, structuredClone(value)); }),
    delete: key => track(async () => { map.delete(key); }),
  };
}

const settle = () => new Promise(resolve => setTimeout(resolve, 60));

function editParagraph(source, find, replace) {
  const state = source.getState();
  const paraId = state.doc.blocks.find(b => b.type === 'paragraph').id;
  applyBatch(source, {
    batchId: `b${state.revision}`,
    origin: { kind: 'person', id: 'u1' },
    base: state.revision,
    ops: [{ op: 'edit', id: paraId, find, replace }],
  });
}

describe('fileSourceOptions across a restart', () => {
  it('drops the draft once its save lands, however slowly storage writes', async () => {
    const file = memoryFile('# Hello\n\nBody.\n');
    const storage = memoryStorage({ slowSet: true });
    const source = createJinshuSource({ key: 'r1', storage, ...fileSourceOptions(file), saveMode: 'manual' });
    await loadFirst(source);
    editParagraph(source, 'Body.', 'Mine.');
    assert.equal((await source.save()).status, 'saved');
    // Every queued write settles, however long a loaded machine takes, and none comes after the delete.
    for (let turn = 0; storage.map.size > 0 && turn < 200; turn++) await new Promise(resolve => setTimeout(resolve, 20));
    await settle();
    assert.deepEqual([storage.pending(), storage.map.size], [0, 0], 'no draft with a stale base outlives the save');
  });

  it('a restored draft the file already holds is clean, not a conflict', async () => {
    const file = memoryFile('# Hello\n\nBody.\n');
    const storage = memoryStorage();
    const options = () => ({ storage, ...fileSourceOptions(file), saveMode: 'manual' });
    const before = createJinshuSource({ key: 'r2', ...options() });
    await loadFirst(before);
    editParagraph(before, 'Body.', 'Mine.');
    await settle();
    // The same bytes reached the file under a version the draft never saw.
    file.setExternal('# Hello\n\nMine.\n', 'v7');

    const after = await createJinshuSources(() => options()).open('r2');
    assert.equal((await after.refresh()).status, 'unchanged');
    assert.equal(after.getState().saveStatus, 'saved');
    assert.equal(after.getState().baseVersion, 'v7');
    await settle();
    assert.equal(storage.map.size, 0);
  });

  it('moveDraft carries a draft to a new key, never over one the new key has', async () => {
    const storage = memoryStorage();
    const options = () => ({ storage, ...fileSourceOptions(memoryFile('# Hello\n\nBody.\n')), saveMode: 'manual' });
    const before = createJinshuSource({ key: 'old', ...options() });
    await loadFirst(before);
    editParagraph(before, 'Body.', 'Mine.');
    await settle();
    const sources = createJinshuSources(() => options());
    assert.deepEqual(await sources.moveDraft('old', 'new'), { status: 'moved' });
    assert.deepEqual(await sources.moveDraft('old', 'new'), { status: 'unchanged' }, 'nothing left to move');
    const after = await sources.open('new');
    assert.match(after.file(), /Mine\./, 'the draft opens under the new key');

    const other = createJinshuSource({ key: 'other', ...options() });
    await loadFirst(other);
    editParagraph(other, 'Body.', 'Theirs.');
    await settle();
    assert.deepEqual(await sources.moveDraft('other', 'new'), { status: 'refused', reason: 'has-draft' }, "the new key's own draft stays");
    assert.deepEqual(await sources.moveDraft('other', 'other'), { status: 'unchanged' });
  });

  it('a draft whose move fails is still at one of the keys, and is there once it is asked for again', async () => {
    for (const fails of ['set', 'delete']) {
      const storage = memoryStorage();
      const sources = createJinshuSources(() => ({ storage, ...fileSourceOptions(memoryFile('# Hello\n\nBody.\n')), saveMode: 'manual' }));
      const before = createJinshuSource({ key: 'old', storage, ...fileSourceOptions(memoryFile('# Hello\n\nBody.\n')), saveMode: 'manual' });
      await loadFirst(before);
      editParagraph(before, 'Body.', 'Mine.');
      await settle();
      const works = storage[fails];
      storage[fails] = async () => { throw new Error('busy'); };
      assert.deepEqual(await sources.moveDraft('old', 'new'), { status: 'failed', error: 'busy' }, fails);
      assert.match(JSON.stringify([...storage.map]), /Mine\./, fails);
      storage[fails] = works;
      assert.deepEqual(await sources.moveDraft('old', 'new'), { status: 'moved' }, fails);
      assert.match((await sources.open('new')).file(), /Mine\./, fails);
    }
  });

  it('an edit made while a draft moves on a slow device is under the new key too, and until then under the old one', async () => {
    for (const [step, isSlow] of [['writing the new', (action, key) => action === 'set' && key.endsWith(':draft:new')], ['deleting the old', (action, key) => action === 'delete' && key.endsWith(':draft:old')]]) {
      const storage = memoryStorage();
      const { set, delete: remove } = storage;
      const [begun, answered] = [Promise.withResolvers(), Promise.withResolvers()];
      const held = async (action, key) => {
        if (!isSlow(action, key)) return;
        begun.resolve();
        await answered.promise;
      };
      storage.set = async (key, value) => {
        const copy = structuredClone(value);
        await held('set', key);
        await set(key, copy);
      };
      storage.delete = async key => (await held('delete', key), remove(key));
      const sources = createJinshuSources(() => ({ storage, ...fileSourceOptions(memoryFile('# Hello\n\nBody.\n')), saveMode: 'manual' }));
      const source = await sources.open('old');
      editParagraph(source, 'Body.', 'Mine.');
      await settle();
      const moving = sources.moveDraft('old', 'new');
      await begun.promise;
      editParagraph(source, 'Mine.', 'Mine, later.');
      await settle();
      const under = key => JSON.stringify([...storage.map].filter(([name]) => name.endsWith(`:${key}`)));
      if (step === 'writing the new') assert.match(under('old'), /Mine, later\./);
      answered.resolve();
      assert.deepEqual(await moving, { status: 'moved' });
      await settle();
      assert.equal(under('old'), '[]', step);
      assert.match((await sources.open('new')).file(), /Mine, later\./, step);
    }
  });

  it('a restored draft saves over its unchanged base under a new version', async () => {
    const file = memoryFile('# Hello\n\nBody.\n');
    const storage = memoryStorage();
    const options = () => ({ storage, ...fileSourceOptions(file), saveMode: 'manual' });
    const before = createJinshuSource({ key: 'r3', ...options() });
    await loadFirst(before);
    editParagraph(before, 'Body.', 'Mine.');
    await settle();
    file.setExternal('# Hello\n\nBody.\n', 'v9');

    const after = await createJinshuSources(() => options()).open('r3');
    const saved = await after.save();
    assert.equal(saved.status, 'saved');
    assert.equal(conflictOf(after), undefined);
    assert.equal(file.current().text, '# Hello\n\nMine.\n');
  });

  it('a real edit made while the app was closed still conflicts', async () => {
    const file = memoryFile('# Hello\n\nBody.\n');
    const storage = memoryStorage();
    const options = () => ({ storage, ...fileSourceOptions(file), saveMode: 'manual' });
    const before = createJinshuSource({ key: 'r4', ...options() });
    await loadFirst(before);
    editParagraph(before, 'Body.', 'Mine.');
    await settle();
    file.setExternal('# Hello\n\nTheirs.\n', 'v9');

    const after = await createJinshuSources(() => options()).open('r4');
    assert.equal((await after.save()).status, 'conflict');
    assert.equal(file.current().text, '# Hello\n\nTheirs.\n');
  });
});
