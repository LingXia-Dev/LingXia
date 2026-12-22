import assert from 'node:assert/strict';
import { describe, it } from 'node:test';
import { createJinshuSource, createJinshuSources, fileSourceOptions } from './index.ts';

describe('JinshuSource refresh, getVersion and saveAs', () => {
  it('refresh() returns current when version matches or bytes are unchanged (cloud metadata touch)', async () => {
    let text = '# Note\n\nHello\n';
    let version = 'v1';
    const source = createJinshuSource({
      key: 'local',
      format: 'markdown',
      label: 'notes.md',
      load: async () => ({ text, version }),
      getVersion: async () => ({ version }),
    });
    await source.reload();
    assert.equal(await source.refresh(), 'current');

    // Cloud metadata touch: version bumps, bytes stay identical -> current even when dirty
    const id = source.getState().doc.blocks[0].id;
    source.apply({
      batchId: 'b1',
      origin: { kind: 'human', id: 'u1' },
      base: source.getState().revision,
      ops: [{ op: 'edit', id, find: 'Hello', replace: 'Dirty' }],
    });
    version = 'v2';
    assert.equal(await source.refresh(), 'current');
    assert.equal(source.getState().baseVersion, 'v2');
    assert.equal(source.getState().conflicts.length, 0);
  });

  it('refresh() reloads cleanly preserving block ids, or records conflict when dirty', async () => {
    let text = '# Note\n\nFirst\n';
    let version = 'v1';
    const source = createJinshuSource({
      key: 'local',
      format: 'markdown',
      label: 'notes.md',
      load: async () => ({ text, version }),
      getVersion: async () => ({ version }),
    });
    await source.reload();
    const paraId = source.getState().doc.blocks.find(b => b.type === 'paragraph').id;

    // External edit while clean -> reloads preserving block id
    text = '# Note\n\nUpdated outside\n';
    version = 'v2';
    assert.equal(await source.refresh(), 'reloaded');
    assert.equal(source.getState().doc.blocks.find(b => b.type === 'paragraph').id, paraId);
    assert.equal(source.getState().baseVersion, 'v2');

    // Make dirty, then edit outside -> conflict with remoteDoc populated
    const edited = source.apply({
      batchId: 'b2',
      origin: { kind: 'human', id: 'u1' },
      base: source.getState().revision,
      ops: [{ op: 'edit', id: paraId, find: 'Updated outside', replace: 'Local draft' }],
    });
    assert.equal(edited.problems.length, 0);
    text = '# Note\n\nExternal v3\n';
    version = 'v3';
    assert.equal(await source.refresh(), 'conflict');
    assert.equal(source.getState().saveStatus, 'conflict');
    assert.ok(source.getState().conflicts[0]?.remoteDoc);
    assert.equal(source.getState().conflicts[0]?.remoteVersion, 'v3');
  });

  it('refresh() handles missing, readOnly flip, and transient probe errors without throwing', async () => {
    let probe = async () => ({ version: 'v1', readOnly: false });
    const source = createJinshuSource({
      key: 'local',
      format: 'markdown',
      label: 'notes.md',
      load: async () => ({ text: '# Note\n\nHi\n', version: 'v1', readOnly: false }),
      getVersion: () => probe(),
    });
    await source.reload();

    probe = async () => ({ version: 'v1', readOnly: true });
    assert.equal(await source.refresh(), 'current');
    assert.equal(source.getState().readOnly, true);

    probe = async () => ({ missing: true });
    assert.equal(await source.refresh(), 'missing');
    assert.equal(source.getState().missing, true);
    assert.equal(source.getState().saveStatus, 'saved', 'nothing was unsaved when the file went');

    probe = async () => { throw new Error('offline iCloud'); };
    assert.equal(await source.refresh(), 'failed');
    assert.equal(source.getState().saveError, 'offline iCloud');
  });

  it('resolveConflict(copy) refuses without saveAs, keeps conflict on cancel, settles on save', async () => {
    let savedAsText = '';
    let shouldSave = false;
    const withoutSaveAs = createJinshuSource({
      key: 'no-sa',
      format: 'markdown',
      defaultText: '# A\n\nOne\n',
      save: async () => ({ status: 'conflict', remoteText: '# A\n\nTwo\n', remoteVersion: 'v2' }),
    });
    await withoutSaveAs.save();
    assert.equal(withoutSaveAs.getState().conflicts.length, 1);
    assert.equal(await withoutSaveAs.resolveConflict('copy'), null);
    assert.equal(withoutSaveAs.getState().conflicts.length, 1);

    const withSaveAs = createJinshuSource({
      key: 'with-sa',
      format: 'markdown',
      defaultText: '# A\n\nOne\n',
      save: async () => ({ status: 'conflict', remoteText: '# A\n\nTwo\n', remoteVersion: 'v2' }),
      saveAs: async ({ text }) => {
        savedAsText = text;
        return { saved: shouldSave };
      },
    });
    await withSaveAs.save();
    // Cancel leaves conflict untouched
    shouldSave = false;
    assert.equal(await withSaveAs.resolveConflict('copy'), null);
    assert.equal(withSaveAs.getState().conflicts.length, 1);
    // Confirm saves copy and settles original to theirs
    shouldSave = true;
    const settled = await withSaveAs.resolveConflict('copy');
    assert.equal(settled?.status, 'saved');
    assert.match(savedAsText, /One/);
    assert.equal(withSaveAs.getState().conflicts.length, 0);
  });

  it('sources.bind watches page.focused false -> true and triggers refresh()', async () => {
    let probes = 0;
    const sources = createJinshuSources(() => ({
      format: 'markdown',
      load: async () => ({ text: '# T\n\nBody\n', version: 'v1' }),
      getVersion: async () => {
        probes += 1;
        return { version: 'v1' };
      },
    }));
    let focusCb = null;
    const ac = new AbortController();
    const binding = sources.bind(
      {
        update() {},
        signal: ac.signal,
        visible: { watch(cb) { cb(true); return () => {}; } },
        focused: { watch(cb) { focusCb = cb; cb(true); return () => {}; } },
      },
      () => {},
    );
    await binding.show('k1');
    assert.equal(probes, 0);
    focusCb(false);
    assert.equal(probes, 0);
    focusCb(true);
    await Promise.resolve();
    assert.equal(probes, 1);
    ac.abort();
  });

  it('a page opening a document already open checks its file once, so a change while no page showed it loads', async () => {
    let stored = { text: '# T\n\nOne\n', version: 'v1' };
    let probes = 0;
    const sources = createJinshuSources(() => ({
      format: 'markdown',
      load: async () => stored,
      getVersion: async () => { probes += 1; return { version: stored.version }; },
    }));
    const page = signal => ({ update() {}, signal, visible: { watch(cb) { cb(true); return () => {}; } } });
    const first = new AbortController();
    await sources.bind(page(first.signal), () => {}).show('k2');
    first.abort();
    assert.equal(probes, 0, 'a first open loads; it needs no check');

    stored = { text: '# T\n\nTwo\n', version: 'v2' };
    const second = new AbortController();
    const source = await sources.bind(page(second.signal), () => {}).show('k2');
    await wait(0);
    await wait(0);
    assert.equal(probes, 1);
    assert.match(JSON.stringify(source.getState().doc), /Two/);
    assert.equal(source.getState().conflicts.length, 0);
    second.abort();
  });
});

const HUMAN = { kind: 'human', id: 'u1' };
const wait = ms => new Promise(resolve => setTimeout(resolve, ms));
const edit = (source, find, replace) => {
  const id = source.getState().doc.blocks.find(b => b.type === 'paragraph').id;
  return source.apply({ batchId: `e-${replace}`, origin: HUMAN, base: source.getState().revision, ops: [{ op: 'edit', id, find, replace }] });
};

describe('refresh around saving', () => {
  it('waits for an in-flight save, so the version it wrote is not taken for an outside change', async () => {
    let stored = { text: '# T\n\nOne\n', version: 'v1' };
    let land;
    let probes = 0;
    const source = createJinshuSource({
      key: 'r1',
      format: 'markdown',
      load: async () => stored,
      getVersion: async () => { probes += 1; return { version: stored.version }; },
      save: ({ text }) => new Promise(resolve => {
        land = () => { stored = { text, version: 'v2' }; resolve({ status: 'saved', version: 'v2' }); };
      }),
    });
    await source.reload();
    edit(source, 'One', 'Two');
    const saving = source.save();
    const refreshing = source.refresh();
    await wait(0);
    assert.equal(probes, 0, 'no probe while the write is in flight');
    land();
    await saving;
    assert.equal(await refreshing, 'current');
    assert.equal(source.getState().conflicts.length, 0);
    assert.equal(source.getState().saveStatus, 'saved');
  });

  it("'mine' writes against the version it saw, so a further outside change conflicts again", async () => {
    let stored = { text: '# T\n\nOne\n', version: 'v1' };
    const source = createJinshuSource({
      key: 'r2',
      format: 'markdown',
      load: async () => stored,
      getVersion: async () => ({ version: stored.version }),
      save: async ({ text, baseVersion }) => {
        if (baseVersion !== stored.version) return { status: 'conflict', remoteText: stored.text, remoteVersion: stored.version };
        stored = { text, version: `${stored.version}+` };
        return { status: 'saved', version: stored.version };
      },
    });
    await source.reload();
    edit(source, 'One', 'Mine');
    stored = { text: '# T\n\nTheirs\n', version: 'v2' };
    assert.equal(await source.refresh(), 'conflict');
    stored = { text: '# T\n\nThird\n', version: 'v3' };
    const res = await source.resolveConflict('mine');
    assert.equal(res?.status, 'conflict');
    assert.equal(stored.text, '# T\n\nThird\n', 'the third write is not overwritten');
    assert.equal(source.getState().conflicts[0]?.remoteVersion, 'v3');
  });

  it('a failed save checks the file at once; a missing file pauses auto-save until saveAs succeeds', async () => {
    let gone = false;
    let savedElsewhere = false;
    let writes = 0;
    const source = createJinshuSource({
      key: 'r3',
      format: 'markdown',
      saveMode: 'auto',
      load: async () => ({ text: '# T\n\nOne\n', version: 'v1' }),
      getVersion: async () => (gone ? { missing: true } : { version: 'v1' }),
      save: async () => {
        writes += 1;
        return savedElsewhere ? { status: 'saved', version: 'n1' } : { status: 'failed', error: 'write failed' };
      },
      saveAs: async () => { savedElsewhere = true; return { saved: true }; },
    });
    await source.reload();
    gone = true;
    edit(source, 'One', 'Two');
    await source.save();
    await wait(0);
    assert.equal(source.getState().missing, true, 'classed missing without waiting for focus');
    assert.equal(source.getState().saveStatus, 'dirty');

    edit(source, 'Two', 'Three');
    await wait(1700);
    assert.equal(writes, 1, 'no auto-save against a missing file');

    assert.deepEqual(await source.saveAs(), { saved: true });
    assert.equal(source.getState().missing, undefined);
    edit(source, 'Three', 'Four');
    await wait(1700);
    assert.equal(writes, 2, 'auto-save runs again');
    assert.equal(source.getState().saveStatus, 'saved');
  });

  it('a write failing E_NOT_FOUND through fileSourceOptions marks the file missing', async () => {
    const file = {
      name: 'notes.md',
      async stat() { return { version: 'v1', writable: true }; },
      async readText() { return { text: '# T\n\nOne\n', version: 'v1', writable: true }; },
      async write() { throw Object.assign(new Error('gone'), { code: 'E_NOT_FOUND' }); },
    };
    const source = createJinshuSource({ key: 'r4', ...fileSourceOptions(file, { saveMode: 'manual' }) });
    await source.reload();
    edit(source, 'One', 'Two');
    const res = await source.save();
    assert.equal(res.status === 'failed' && res.code, 'E_NOT_FOUND');
    assert.equal(source.getState().missing, true);
    assert.equal(source.getState().missingReason, 'not-found');
  });

  it('a write refused for lost access marks the file missing for that reason', async () => {
    const file = {
      name: 'notes.md',
      async stat() { return { version: 'v1', writable: true }; },
      async readText() { return { text: '# T\n\nOne\n', version: 'v1', writable: true }; },
      async write() { throw Object.assign(new Error('revoked'), { code: 'E_PERMISSION_DENIED', reason: 'accessRevoked' }); },
    };
    const source = createJinshuSource({ key: 'r4b', ...fileSourceOptions(file, { saveMode: 'manual' }) });
    await source.reload();
    edit(source, 'One', 'Two');
    await source.save();
    assert.equal(source.getState().missingReason, 'access-revoked');
    assert.equal(source.getState().saveError, undefined, 'the reason speaks, not an error');
    assert.equal(source.getState().saveStatus, 'dirty');
  });

  it("a good check clears a failed check's error, but not a failed save's", async () => {
    let offline = true;
    const source = createJinshuSource({
      key: 'r5',
      format: 'markdown',
      load: async () => ({ text: '# T\n\nOne\n', version: 'v1' }),
      getVersion: async () => {
        if (offline) throw new Error('offline');
        return { version: 'v1' };
      },
      save: async () => ({ status: 'failed', error: 'disk full' }),
    });
    await source.reload();
    assert.equal(await source.refresh(), 'failed');
    assert.equal(source.getState().saveStatus, 'failed');
    offline = false;
    assert.equal(await source.refresh(), 'current');
    assert.equal(source.getState().saveError, undefined);
    assert.equal(source.getState().saveStatus, 'saved');

    edit(source, 'One', 'Two');
    await source.save();
    assert.equal(await source.refresh(), 'current');
    assert.equal(source.getState().saveError, 'disk full');
  });

  it('a read-only file takes no edits and does not auto-save', async () => {
    let writable = false;
    let writes = 0;
    const source = createJinshuSource({
      key: 'r6',
      format: 'markdown',
      saveMode: 'auto',
      load: async () => ({ text: '# T\n\nOne\n', version: 'v1', readOnly: !writable }),
      getVersion: async () => ({ version: 'v1', readOnly: !writable }),
      save: async () => { writes += 1; return { status: 'saved', version: 'v2' }; },
    });
    await source.reload();
    const refused = edit(source, 'One', 'Two');
    assert.equal(refused.problems[0]?.code, 'REJECTED');
    assert.equal(source.getState().saveStatus, 'saved');

    writable = true;
    assert.equal(await source.refresh(), 'current');
    assert.equal(edit(source, 'One', 'Two').problems.length, 0);
    writable = false;
    assert.equal(await source.refresh(), 'current');
    await wait(1700);
    assert.equal(writes, 0, 'turning read-only stops the pending auto-save');
  });
});
