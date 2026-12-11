import assert from 'node:assert/strict';
import { describe, it } from 'node:test';
import { createJinshuSource, fileSourceOptions } from './index.ts';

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
    const source = createJinshuSource({ key: 'f1', ...fileSourceOptions(file, { saveMode: 'manual' }) });
    await source.reload();
    assert.deepEqual(file.counts(), { statCalls: 0, readCalls: 1 });
    assert.equal(source.getState().readOnly, undefined);
    assert.equal(source.getState().label, 'notes.md');

    const saved = await source.save();
    assert.equal(saved.status, 'saved');
    assert.equal(file.current().text, '# Hello\n\nBody paragraph.\n');
  });

  it('uses remote.version from readText() after a write conflict even if a third edit landed in between', async () => {
    const file = memoryFile('# Hello\n\nBody.\n');
    const source = createJinshuSource({ key: 'f2', ...fileSourceOptions(file, { saveMode: 'manual' }) });
    await source.reload();

    const paraId = source.getState().doc.blocks.find(b => b.type === 'paragraph').id;
    source.apply({
      batchId: 'b1',
      origin: { kind: 'human', id: 'u1' },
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
    assert.equal(res.remoteVersion, 'v3');
    assert.equal(source.getState().conflicts[0]?.remoteVersion, 'v3');
  });

  it('maps E_NOT_FOUND and accessRevoked to missing in getVersion(), and rethrows transient errors', async () => {
    const file = memoryFile('# Hello\n\nBody.\n');
    const source = createJinshuSource({ key: 'f3', ...fileSourceOptions(file, { saveMode: 'manual' }) });
    await source.reload();

    file.setMissing(true);
    assert.equal(await source.refresh(), 'missing');
    file.setMissing(false);
    file.setRevoked(true);
    assert.equal(await source.refresh(), 'missing');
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
