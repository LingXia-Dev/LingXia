import { describe, it } from 'node:test';
import assert from 'node:assert/strict';

import { callout, codeBlock, createRegistry, defineBlock, createDocument, diffDocuments, fileBlock, findBlockById, heading, image, list, listItem, mathBlock, paragraph, plainText, quote, table, tableRow, video } from './schema/internal.ts';
import { opsOf } from './schema/suggestions.ts';
import { createJinshuSources, deviceSourceOptions, formatHistoryEntry } from './source/index.ts';
import { toolsOver } from './testing/agent.mjs';
import { sendTo } from './internal/messages.ts';
import { wait } from './testing/clock.mjs';
import { applyDocDelta } from './source/delta.ts';
import { internals } from './source/internal.ts';
import { agentAs, answerAside, applyBatch, asideOf, conflictOf, createJinshuSource, fakeChannel, isSafe, loadFirst, restoredOf, serveOn, settleConflict, suggestionsOf, wouldDropOf } from './testing/source.mjs';

const lesson = () =>
  createDocument({
    title: 'Week 3',
    blocks: [heading(1, 'Week 3', { id: 'h' }), paragraph('First paragraph.', { id: 'p1' }), paragraph('Second paragraph.', { id: 'p2' })],
  });

const PERSON = { kind: 'person', id: 'editor' };

const agentEdit = (source, id, find, replace) =>
  toolsOver({ w3: source }).edit({ key: 'w3', ops: [{ op: 'edit', id, find, replace }], mode: 'direct' });
const batchesIn = ch => ch.sent.filter(m => m.t === 'agent-batches').flatMap(m => m.batches);

describe('changed while away: the editor takes it with undo, a reader is told once', () => {
  it('a reader opening first is told, and still leaves the away batches for the editor', async () => {
    const source = createJinshuSource({ key: 'w3', defaultDoc: lesson() });
    await agentEdit(source, 'p1', 'First', 'Away');
    const reader = fakeChannel();
    serveOn(source, { doc: 'w3', role: 'reader' }, reader);
    const [told] = batchesIn(reader);
    assert.equal(told.away, true);
    assert.deepEqual(told.blockIds, ['p1']);
    // Once: the next reader does not hear it again.
    const nextReader = fakeChannel();
    serveOn(source, { doc: 'w3', role: 'reader' }, nextReader);
    assert.equal(batchesIn(nextReader).length, 0);
    const editor = fakeChannel();
    serveOn(source, { doc: 'w3', role: 'editor' }, editor);
    const [away] = batchesIn(editor);
    assert.equal(away.away, true);
    assert.deepEqual(away.blockIds, ['p1']);
    // Delivered once: a second editor does not see it again.
    const second = fakeChannel();
    serveOn(source, { doc: 'w3', role: 'editor' }, second);
    assert.equal(batchesIn(second).length, 0);
  });

  it('a change while only a reader shows the document goes to it live, and waits for an editor, not marked away', async () => {
    const source = createJinshuSource({ key: 'w3', defaultDoc: lesson() });
    const reader = fakeChannel();
    serveOn(source, { role: 'reader' }, reader);
    await agentEdit(source, 'p2', 'Second', 'Later');
    const [live] = batchesIn(reader);
    assert.deepEqual(live.blockIds, ['p2']);
    assert.equal(live.away, undefined);
    const editor = fakeChannel();
    serveOn(source, undefined, editor);
    editor.emit({ t: 'open', doc: 'w3', role: 'editor' });
    const [held] = batchesIn(editor);
    assert.deepEqual(held.blockIds, ['p2']);
    assert.equal(held.away, undefined);
  });

  it('with an editor open, a change goes out live', async () => {
    const source = createJinshuSource({ key: 'w3', defaultDoc: lesson() });
    const editor = fakeChannel();
    serveOn(source, { role: 'editor' }, editor);
    await agentEdit(source, 'p1', 'First', 'Live');
    assert.equal(batchesIn(editor).length, 1);
    await editor.close();
    await agentEdit(source, 'p2', 'Second', 'Then');
    const next = fakeChannel();
    serveOn(source, { role: 'editor' }, next);
    assert.deepEqual(batchesIn(next).map(b => b.blockIds[0]), ['p2']);
  });

  it('a reader is not told of a change undone meanwhile, nor of one an editor showed first', async () => {
    const source = createJinshuSource({ key: 'w3', defaultDoc: lesson() });
    const undone = await agentEdit(source, 'p1', 'First', 'Gone');
    source.undo(undone.data.batchId);
    await agentEdit(source, 'p2', 'Second', 'Kept');
    const reader = fakeChannel();
    serveOn(source, { role: 'reader' }, reader);
    assert.deepEqual(batchesIn(reader).map(b => b.blockIds[0]), ['p2']);
    await reader.close();

    await agentEdit(source, 'p2', 'Kept', 'Again');
    serveOn(source, { role: 'editor' }, fakeChannel());
    const late = fakeChannel();
    serveOn(source, { role: 'reader' }, late);
    assert.equal(batchesIn(late).length, 0);
  });
});

describe('reading progress through the source', () => {
  it('a reader gets the kept progress and its observations are kept', async () => {
    const kept = new Map([['w3', { position: { blockId: 'p1', offset: 0 }, seenSeq: { s0: 3 } }]]);
    const saves = [];
    const store = { load: async key => kept.get(key), save: (key, progress) => (kept.set(key, progress), saves.push(key)) };
    const source = createJinshuSource({ key: 'w3', defaultDoc: lesson(), progress: store });
    const reader = fakeChannel();
    serveOn(source, { doc: 'w3', role: 'reader' }, reader);
    await wait(0);
    assert.deepEqual(reader.sent.find(m => m.t === 'progress').progress.position, { blockId: 'p1', offset: 0 });
    // A scroll reports many times a second; the store hears of it once in a while and when reading ends.
    for (let seq = 1; seq <= 50; seq++) reader.emit({ t: 'observe', events: [{ kind: 'position', blockId: 'p2', offset: seq, seq, sessionId: 's1' }] });
    assert.deepEqual(saves, []);
    const editor = fakeChannel();
    serveOn(source, { doc: 'w3', role: 'editor' }, editor);
    await reader.close();
    await wait(0);
    assert.deepEqual(saves, ['w3']);
    assert.deepEqual(kept.get('w3').position, { blockId: 'p2', offset: 50 });
    assert.equal(editor.sent.some(m => m.t === 'progress'), false, 'an editor is not a reader');
  });

  it('without a store a reader is sent no progress and observations are dropped', async () => {
    const source = createJinshuSource({ key: 'w3', defaultDoc: lesson() });
    const reader = fakeChannel();
    serveOn(source, { doc: 'w3', role: 'reader' }, reader);
    await wait(0);
    assert.equal(reader.sent.some(m => m.t === 'progress'), false);
    assert.doesNotThrow(() => reader.emit({ t: 'observe', events: [{ kind: 'position', blockId: 'p2', offset: 0, seq: 1, sessionId: 's1' }] }));
  });
});

describe("saveMode: 'auto'", () => {
  it('saves once edits stop, whoever made them', async () => {
    const saves = [];
    const source = createJinshuSource({
      key: 'w3',
      defaultDoc: lesson(),
      saveMode: 'auto',
      save: async ({ doc }) => {
        saves.push(plainText(doc.blocks[1].runs));
        return { status: 'saved', version: `v${saves.length + 1}` };
      },
    });
    await agentEdit(source, 'p2', 'Second', 'Agent');
    assert.deepEqual([source.getState().saveStatus, source.getState().savePlanned], ['dirty', true]);
    await wait(1700);
    assert.deepEqual(saves.splice(0), ['First paragraph.']);
    applyBatch(source, { batchId: 'a', origin: PERSON, base: source.getState().revision, ops: [{ op: 'edit', id: 'p1', find: 'First', replace: 'One' }] });
    await wait(700);
    applyBatch(source, { batchId: 'b', origin: PERSON, base: source.getState().revision, ops: [{ op: 'edit', id: 'p1', find: 'One', replace: 'Two' }] });
    await wait(1000);
    assert.equal(saves.length, 0, 'still typing');
    await wait(700);
    assert.deepEqual(saves, ['Two paragraph.']);
    assert.equal(source.getState().saveStatus, 'saved');
  });

  it('leaves a draft of an earlier run unsaved until the person says to keep it, or edits it', async () => {
    const edit = (source, find, replace) => applyBatch(source, { batchId: `e${replace}`, origin: PERSON, base: source.getState().revision, ops: [{ op: 'edit', id: 'p1', find, replace }] });
    for (const [what, answer] of [
      ['kept', source => source.answerRestoredDraft(restoredOf(source).id, 'keep')],
      ['edited', source => edit(source, 'Mine', 'Yours')],
    ]) {
      const device = new Map();
      const storage = { get: async key => structuredClone(device.get(key)), set: async (key, value) => void device.set(key, structuredClone(value)), delete: async key => void device.delete(key) };
      const saves = [];
      const config = { storage, load: async () => ({ doc: lesson(), version: 'v1' }), saveMode: 'auto', save: async ({ doc }) => (saves.push(plainText(doc.blocks[1].runs)), { status: 'saved', version: `v${saves.length + 1}` }) };
      const run = save => createJinshuSources(() => ({ ...config, save })).open('w3');
      const first = await run(() => new Promise(() => {}));
      edit(first, 'First', 'Mine');
      await wait(100);
      const source = await run(config.save);
      const where = () => [saves.length, source.getState().saveStatus, source.getState().savePlanned];
      await wait(5_000);
      assert.deepEqual(where(), [0, 'dirty', false], what);
      await answer(source);
      assert.deepEqual(where(), [0, 'dirty', true], what);
      await wait(1_700);
      assert.deepEqual(where(), [1, 'saved', false], what);
    }
  });

  it('waits out an open conflict, and retries a failed save on the next edit', async () => {
    let attempt = 0;
    const source = createJinshuSource({
      key: 'w3',
      defaultDoc: lesson(),
      saveMode: 'auto',
      save: async () => {
        attempt += 1;
        if (attempt === 1) return { status: 'failed', error: 'offline' };
        if (attempt === 2) return { status: 'conflict', remoteDoc: lesson(), remoteVersion: 'v9' };
        return { status: 'saved', version: `v${attempt}` };
      },
    });
    const edit = (find, replace) =>
      applyBatch(source, { batchId: `e${replace}`, origin: PERSON, base: source.getState().revision, ops: [{ op: 'edit', id: 'p1', find, replace }] });
    edit('First', 'One');
    await wait(1700);
    assert.equal(source.getState().saveStatus, 'failed');
    assert.equal(attempt, 1);
    edit('One', 'Two');
    await wait(1700);
    assert.equal(attempt, 2);
    assert.equal(conflictOf(source) !== undefined, true);
    edit('Two', 'Three');
    await wait(1700);
    assert.equal(attempt, 2, 'no save while the conflict is open');
    await settleConflict(source, 'mine');
    assert.equal(attempt, 3);
    assert.equal(source.getState().saveStatus, 'saved');
  });
});

describe("saveMode: 'auto' and leaving", () => {
  const edit = (source, find, replace) =>
    applyBatch(source, { batchId: `e${replace}`, origin: PERSON, base: source.getState().revision, ops: [{ op: 'edit', id: 'p1', find, replace }] });

  it('a change during a save waits for it, then saves once more; two saves never run at once', async () => {
    const saved = [];
    let running = 0;
    let most = 0;
    const source = createJinshuSource({
      key: 'w3',
      defaultDoc: lesson(),
      saveMode: 'auto',
      save: async ({ doc }) => {
        running += 1;
        most = Math.max(most, running);
        await wait(2000);
        running -= 1;
        saved.push(plainText(doc.blocks[1].runs));
        return { status: 'saved', version: `v${saved.length + 1}` };
      },
    });
    edit(source, 'First', 'One');
    await wait(1700);
    assert.equal(source.getState().saveStatus, 'saving');
    edit(source, 'One', 'Two');
    await wait(1700);
    assert.equal(running, 1, 'the second waits while the first runs');
    await wait(2000);
    assert.deepEqual(saved, ['One paragraph.']);
    assert.notEqual(source.getState().saveStatus, 'saved');
    await wait(3800);
    assert.deepEqual(saved, ['One paragraph.', 'Two paragraph.']);
    assert.equal(most, 1);
    assert.equal(source.getState().saveStatus, 'saved');
  });

  it('a failed save keeps the draft dirty', async () => {
    const source = createJinshuSource({ key: 'w3', defaultDoc: lesson(), saveMode: 'auto', save: async () => ({ status: 'failed', error: 'offline' }) });
    edit(source, 'First', 'One');
    await wait(1700);
    assert.equal(source.getState().saveStatus, 'failed');
    assert.notEqual(source.getState().saveStatus, 'saved');
    assert.equal(source.getState().saveError, 'offline');
  });

  it('an editor closing saves a dirty draft at once, without the pause', async () => {
    let saves = 0;
    const source = createJinshuSource({ key: 'w3', defaultDoc: lesson(), saveMode: 'auto', save: async () => ({ status: 'saved', version: `v${++saves + 1}` }) });
    const editor = fakeChannel();
    serveOn(source, { doc: 'w3', role: 'editor' }, editor);
    edit(source, 'First', 'One');
    await editor.close();
    await wait(0);
    assert.equal(saves, 1);
    assert.equal(source.getState().saveStatus, 'saved');
    await wait(1700);
    assert.equal(saves, 1, 'the pending pause does not save again');
  });

  it('closing the app saves every open document, words being typed included, and names those whose work would go', async () => {
    const memory = isBroken => {
      const store = new Map();
      return { store, get: async key => structuredClone(store.get(key)), set: async (key, value) => { if (isBroken) throw new Error('full'); store.set(key, structuredClone(value)); }, delete: async key => void store.delete(key) };
    };
    const never = () => new Promise(() => {});
    const offline = async () => { throw new Error('offline'); };
    /** What a page does once it is asked for its words. */
    const pages = {
      idle: page => page.emit({ t: 'flushed', ask: page.ask }),
      typing: page => {
        page.emit({ t: 'ops', batch: { batchId: 'typed', origin: PERSON, base: page.revision, ops: [{ op: 'text', target: { blockId: 'p1' }, from: 0, to: 0, insert: [{ text: 'Typed. ' }] }] } });
        pages.idle(page);
      },
      silent: () => {},
    };
    for (const [what, options, { page: kind = 'typing', isListed = false, saved, worst = 'none', longest = 5_000 }] of [
      ['nothing to do', {}, { page: 'idle' }],
      ['all is well', {}, { saved: 'Typed. First paragraph.' }],
      ['a page that never answers', {}, { page: 'silent', isListed: true }],
      ['no `save`, and the device', { save: undefined }, { worst: 'on-device' }],
      ['no `save` and no device', { save: undefined, storage: undefined }, { isListed: true, worst: 'in-memory' }],
      ['a store that is away, and the device', { save: offline }, { worst: 'on-device' }],
      ['a store and a device that are away', { save: offline, storage: memory(true) }, { isListed: true, worst: 'in-memory' }],
      ['a store that never answers', { save: never }, { worst: 'on-device', longest: 26_000 }],
      ['a device that never answers', { storage: { ...memory(), set: never } }, { saved: 'Typed. First paragraph.', longest: 26_000 }],
      ['a store with other words', { save: async () => ({ status: 'conflict', remoteVersion: 'v9', remoteDoc: createDocument({ blocks: [paragraph('Theirs', { id: 'p1' })] }) }) }, { worst: 'on-device' }],
    ]) {
      const saves = [];
      const documents = createJinshuSources(() => ({ storage: memory(), load: async () => ({ doc: lesson(), version: 'v1' }), save: async ({ doc }) => (saves.push(plainText(doc.blocks[1].runs)), { status: 'saved', version: 'v2' }), ...options }));
      const source = await documents.open('w3');
      await documents.open('another');
      const page = fakeChannel();
      page.revision = source.getState().revision;
      documents.serve({ doc: 'w3', role: 'editor' }, { ...page, send: msg => msg.t === 'flush' && queueMicrotask(() => pages[kind](Object.assign(page, { ask: msg.ask }))) });
      await wait(0);
      const closing = documents.saveAll();
      assert.equal(await Promise.race([closing.then(() => true), wait(longest).then(() => false)]), true, `${what}: answers in time`);
      assert.deepEqual([await closing, saves.at(-1), documents.unsaved], [isListed ? { status: 'would-lose', keys: ['w3'] } : { status: 'safe' }, saved, worst], what);
    }
  });

  it('a page hiding asks its editors for their open text, then saves it at once', async () => {
    const saved = [];
    let stored = lesson();
    const sources = createJinshuSources(key => key === 'w3' ? {
      load: async () => ({ doc: stored, version: `v${saved.length + 1}` }),
      saveMode: 'auto',
      save: async ({ doc }) => (saved.push(plainText((stored = doc).blocks[1].runs)), { status: 'saved', version: `v${saved.length + 1}` }),
    } : null);
    const watchers = [];
    const visible = { watch: fn => (watchers.push(fn), fn(true), () => {}) };
    const source = await sources.bind({ update: recipe => recipe({}), signal: new AbortController().signal, visible }, () => {}).show('w3');
    const editor = fakeChannel();
    sources.serve({ doc: 'w3', role: 'editor' }, editor);
    await wait(0);
    edit(source, 'First', 'One');
    watchers.forEach(fn => fn(false));
    assert.ok(editor.sent.some(m => m.t === 'flush'), 'the editor is asked for its field');
    editor.emit({ t: 'ops', batch: { batchId: 'typed', origin: PERSON, base: source.getState().revision, ops: [{ op: 'edit', id: 'p1', find: 'One', replace: 'Typed' }] } });
    await wait(0);
    assert.deepEqual(saved, ['Typed paragraph.']);
    // An editor with nothing new answers nothing: the draft saves a moment later anyway.
    edit(source, 'Typed', 'Again');
    watchers.forEach(fn => fn(true));
    watchers.forEach(fn => fn(false));
    await wait(400);
    assert.deepEqual(saved, ['Typed paragraph.', 'Again paragraph.']);
  });

  it('manual saving: leaving saves nothing', async () => {
    let saves = 0;
    const source = createJinshuSource({ key: 'w3', defaultDoc: lesson(), save: async () => ({ status: 'saved', version: `v${++saves + 1}` }) });
    const editor = fakeChannel();
    serveOn(source, { doc: 'w3', role: 'editor' }, editor);
    edit(source, 'First', 'One');
    internals(source).saveOnLeave();
    await editor.close();
    await wait(400);
    assert.equal(saves, 0);
    assert.notEqual(source.getState().saveStatus, 'saved');
  });
});

describe("saveMode: 'auto' and uploads", () => {
  it('holds a save while an upload runs; it goes on once that ends, its block is gone, or nothing was heard of it for long, which is asked about', async () => {
    const file = { path: 'lx://temp/a.png', name: 'a.png', size: 10, type: 'image/png' };
    const online = 'https://cdn.example/a.png';
    const cases = {
      'it ends': [({ land }) => land({ src: online }), online, false],
      'its block is gone': [({ source }) => applyBatch(source, { batchId: 'x', origin: PERSON, base: source.getState().revision, ops: [{ op: 'replace', id: source.getState().doc.blocks[3].id, blocks: [paragraph('No picture.')] }] }), undefined, false],
      'nothing is heard of it': [() => wait(12_000), file.path, true],
    };
    for (const saveMode of ['auto', 'manual']) {
      for (const [when, [act, src, isAsked]] of Object.entries(cases)) {
        const [saved, upload] = [[], {}];
        const source = createJinshuSource({
          key: 'w3',
          defaultDoc: lesson(),
          saveMode,
          save: async ({ doc }) => (saved.push(doc), { status: 'saved', version: `v${saved.length}` }),
          media: { pick: async () => ({ file }), upload: (_, onProgress) => new Promise(resolve => Object.assign(upload, { land: resolve, onProgress })) },
        });
        const page = fakeChannel();
        serveOn(source, { role: 'editor' }, page);
        page.emit({ t: 'media', action: 'pick', kind: 'image', at: { after: 'p2' } });
        await wait(0);
        if (saveMode === 'manual') void source.save();
        for (const ratio of [0.1, 0.2, 0.3]) {
          await wait(6_000);
          upload.onProgress(ratio);
        }
        assert.equal(saved.length, 0, `${saveMode}: not while it goes on`);
        await act({ source, land: upload.land });
        await wait(1_700);
        const asked = () => source.getState().waiting.filter(({ kind }) => kind === 'failed-upload').length > 0;
        assert.deepEqual([saved.length, saved[0]?.blocks.find(({ type }) => type === 'image')?.src, asked()], [1, src, isAsked], `${saveMode}: ${when}`);
        if (!isAsked) continue;
        upload.land({ src: online });
        await wait(1_700);
        assert.deepEqual([asked(), source.getState().doc.blocks[3].src, saved.length], [false, online, saveMode === 'auto' ? 2 : 1], `${saveMode}: it came after all`);
      }
    }
  });
});

describe('one file format per document', () => {
  const MD = '# Week 3\n\nFirst **paragraph**.\n\n- one\n- two\n';

  it('json: loads the file text and saves canonical JSON with a trailing newline', async () => {
    const files = [];
    const source = createJinshuSource({
      key: 'w3',
      load: async () => ({ text: JSON.stringify(lesson()), version: 'v2' }),
      save: async ({ doc, baseVersion: base, text }) => {
        files.push(text);
        return { status: 'saved', version: 'v3' };
      },
    });
    await internals(source).load();
    assert.equal(source.format, 'json');
    assert.equal(source.getState().doc.blocks[1].id, 'p1');
    await source.save();
    assert.ok(files[0].endsWith('}\n'));
    assert.match(files[0], /\n  "blocks": \[/);
    assert.equal(JSON.parse(files[0]).blocks[1].id, 'p1');
  });

  it('json: a file that is not JSON is refused and keeps the draft', async () => {
    const source = createJinshuSource({ key: 'w3', defaultDoc: lesson(), load: async () => ({ text: '{ nope', version: 'v2' }) });
    await assert.rejects(loadFirst(source), /not JSON/);
    assert.equal(source.getState().doc.blocks.length, 3);
  });

  it('markdown: reads, refuses what Markdown cannot hold, saves Markdown, and keeps ids on reload', async () => {
    const files = [];
    let stored = MD;
    const source = createJinshuSource({
      key: 'w3',
      format: 'markdown',
      defaultText: MD,
      load: async () => ({ text: stored, version: 'v2' }),
      save: async ({ doc, baseVersion: base, text }) => {
        files.push(text);
        return { status: 'saved', version: 'v3' };
      },
    });
    const state = source.getState();
    assert.equal(state.doc.title, undefined, 'the leading heading stays a heading');
    assert.deepEqual(state.doc.blocks.map(b => b.type), ['heading', 'paragraph', 'list']);
    const ids = state.doc.blocks.map(b => b.id);

    const refused = applyBatch(source, { batchId: 'v', origin: PERSON, base: state.revision, ops: [{ op: 'insert', at: { end: 'doc' }, markup: '<details><summary>More</summary><p>x</p></details>' }] });
    assert.ok(refused.problems.some(p => p.code === 'FORMAT' && p.severity === 'error'));
    const marked = applyBatch(source, { batchId: 'u', origin: PERSON, base: state.revision, ops: [{ op: 'edit', id: ids[1], find: 'First', replace: '<u>First</u>' }] });
    assert.ok(marked.problems.some(p => p.code === 'FORMAT'));

    applyBatch(source, { batchId: 'e', origin: PERSON, base: state.revision, ops: [{ op: 'edit', id: ids[1], find: 'First', replace: 'Opening' }] });
    await source.save();
    assert.match(files[0], /^# Week 3\n/);
    assert.match(files[0], /Opening \*\*paragraph\*\*\./);

    stored = `${MD}\nA new paragraph.\n`;
    await internals(source).load();
    const after = source.getState().doc.blocks;
    assert.equal(after.length, 4);
    assert.equal(after[2].id, ids[2], 'the unchanged list keeps its id');
  });

  it('markdown: saving keeps the bytes of blocks that did not change, across saves', async () => {
    const odd = '# Week 3\n\nFirst  *paragraph*.\n\n* one\n* two\n\nLast.\n';
    const files = [];
    const source = createJinshuSource({ key: 'w3', format: 'markdown', defaultText: odd, save: async ({ text }) => (files.push(text), { status: 'saved', version: 'v3' }) });
    const last = () => source.getState().doc.blocks.at(-1).id;
    applyBatch(source, { batchId: 'a', origin: PERSON, base: source.getState().revision, ops: [{ op: 'edit', id: last(), find: 'Last', replace: 'End' }] });
    await source.save();
    assert.equal(files[0], odd.replace('Last.', 'End.'));
    applyBatch(source, { batchId: 'b', origin: PERSON, base: source.getState().revision, ops: [{ op: 'edit', id: last(), find: 'End', replace: 'Fin' }] });
    await source.save();
    assert.equal(files[1], odd.replace('Last.', 'Fin.'));
  });

  it('file() is what save would write', () => {
    const md = '# T\n\nSoft\nwrap.\n';
    const source = createJinshuSource({ key: 'w3', format: 'markdown', defaultText: md });
    assert.equal(source.file(), md);
    const json = createJinshuSource({ key: 'j', defaultDoc: lesson() });
    assert.deepEqual(JSON.parse(json.file()).blocks[1].id, 'p1');
  });

  it('markdown: the page hears the format, media pick offers images only and drops what Markdown cannot say', async () => {
    const kinds = [];
    const source = createJinshuSource({
      key: 'w3',
      format: 'markdown',
      defaultText: MD,
      media: {
        pick: async ({ kind }) => {
          kinds.push(kind);
          return { src: 'https://cdn.example/a.png', width: 640, height: 480 };
        },
      },
    });
    const ch = fakeChannel();
    serveOn(source, { role: 'editor' }, ch);
    assert.equal(ch.sent.find(m => m.t === 'snapshot').policy.format, 'markdown');
    ch.emit({ t: 'media', action: 'pick', kind: 'video' });
    ch.emit({ t: 'media', action: 'pick', kind: 'image' });
    await wait(0);
    assert.deepEqual(kinds, ['image']);
    const img = source.getState().doc.blocks.at(-1);
    assert.equal(img.type, 'image');
    assert.equal(img.width, undefined);
    assert.equal(source.getState().problems.filter(p => p.severity === 'error').length, 0);
  });

  it('markdown: a conflict carrying the remote file text is read in the format', async () => {
    const source = createJinshuSource({
      key: 'w3',
      format: 'markdown',
      defaultText: MD,
      save: async () => ({ status: 'conflict', remoteText: '# Theirs\n\nTheir text.\n', remoteVersion: 'v9' }),
    });
    applyBatch(source, { batchId: 'e', origin: PERSON, base: source.getState().revision, ops: [{ op: 'edit', id: source.getState().doc.blocks[1].id, find: 'First', replace: 'Mine' }] });
    await source.save();
    await settleConflict(source, 'theirs');
    assert.equal(plainText(source.getState().doc.blocks[0].runs), 'Theirs');
  });

  it('jinshu_read names the format, and for Markdown says what is accepted', async () => {
    const md = createJinshuSource({ key: 'w3', format: 'markdown', defaultText: MD });
    const read = await toolsOver({ w3: md }).call('jinshu_read', { key: 'w3' });
    assert.equal(read.data.format, 'markdown');
    assert.match(read.data.formatNote, /Markdown/);
    const json = await toolsOver({ w3: createJinshuSource({ key: 'w3', defaultDoc: lesson() }) }).call('jinshu_read', { key: 'w3' });
    assert.equal(json.data.format, 'json');
    assert.equal(json.data.formatNote, undefined);
  });
});

describe('format problems as words a person reads', () => {
  it('names each lost thing once, in the reader\'s language, without the document id', async () => {
    const { audio, columns, checkMarkdownProfile, documentToMarkdown } = await import('./schema/internal.ts');
    const { formatProblemWords } = await import('./source/index.ts');
    const doc = createDocument({
      id: 'doc-1',
      lang: 'zh',
      blocks: [
        paragraph([{ text: 'a', highlight: 'warning' }, { text: 'b', highlight: 'success' }], { id: 'p' }),
        audio('https://cdn.example/a.m4a', { id: 'a' }),
        columns([[paragraph('x', { id: 'c1' })], [paragraph('y', { id: 'c2' })]], { id: 'cols' }),
      ],
    });
    const problems = checkMarkdownProfile(doc);
    assert.ok(problems.some(p => p.subject && 'field' in p.subject && p.subject.field === 'id'), 'the id stays a problem');
    assert.ok(problems.every(p => p.subject), 'every FORMAT problem has a subject');
    assert.deepEqual(formatProblemWords(problems, 'zh-CN'), ['语言', '高亮', '音频', '分栏']);
    assert.deepEqual(formatProblemWords(problems, 'en'), ['Language', 'Highlight', 'Audio', 'Columns']);
    assert.match(documentToMarkdown(doc).problems[0].message, /^Markdown cannot hold/, 'agents keep the English message');
  });

  it('has a sentence for every problem of a refused edit: the app\'s own where it gave one', async () => {
    const { formatProblemWords } = await import('./source/index.ts');
    const source = createJinshuSource({
      key: 'w3', defaultDoc: createDocument({ blocks: ['a', 'b', 'c', 'd'].map(id => paragraph('Words', { id })) }),
      beforeApply: op => (op.id === 'a' ? { accept: false, message: 'Clause 1 is locked.', notice: '第一条不能改' } : op.id === 'b' ? { accept: false, message: 'Clause 2 is locked.' } : op.id === 'c' ? {} : { accept: true }),
    });
    for (const [op, zh, en] of [
      [{ op: 'delete', id: 'a' }, '第一条不能改', '第一条不能改'],
      [{ op: 'delete', id: 'b' }, '这里不能修改。', "This can't be changed here."],
      [{ op: 'delete', id: 'c' }, '这里不能修改。', "This can't be changed here."],
      [{ op: 'delete', id: 'gone' }, '文档里已经没有这部分内容。', 'This is no longer in the document.'],
      [{ op: 'edit', id: 'd', find: 'Words', replace: 'x'.repeat(50_001) }, '一个块最多 50,000 个字符。', 'One block holds at most 50,000 characters.'],
      [{ op: 'retitle', title: 'x' }, '未能完成这次修改。', "This change couldn't be made."],
    ]) {
      const { problems } = source.apply([op]);
      assert.deepEqual([formatProblemWords(problems, 'zh-CN'), formatProblemWords(problems, 'en')], [[zh], [en]], JSON.stringify(op).slice(0, 60));
    }
    assert.match(source.apply([{ op: 'retitle' }]).problems[0].message, /no op "retitle"\. There are insert, replace, edit/);
  });

  it('words what reading a Markdown file changed', async () => {
    const { markdownToDocument } = await import('./schema/index.ts');
    const { formatProblemWords } = await import('./source/index.ts');
    const read = markdownToDocument('# T\n\nA <u>b</u> c.\n\n<div>x</div>\n\n###### Deep\n');
    assert.deepEqual(formatProblemWords(read.problems, 'zh'), ['HTML 保留为文字', '五、六级标题改为四级']);
  });
});

describe('stale batches', () => {
  const replaceP1 = (base, text) => ({ t: 'ops', batch: { batchId: `b${text}`, origin: PERSON, base, mode: 'direct', ops: [{ op: 'replace', id: 'p1', blocks: [paragraph(text, { id: 'p1' })] }] } });
  const insertAfterP1 = base => ({ t: 'ops', batch: { batchId: 'bi', origin: PERSON, base, mode: 'direct', ops: [{ op: 'insert', at: { after: 'p1' }, blocks: [paragraph('Next', { id: 'n' })] }] } });

  it("an editor's own earlier batch never makes its next one stale", () => {
    const source = createJinshuSource({ key: 'w3', defaultDoc: lesson() });
    const editor = fakeChannel();
    serveOn(source, { doc: 'w3', role: 'editor' }, editor);
    const base = source.getState().revision;
    editor.emit(replaceP1(base, 'Saved'));
    editor.emit(insertAfterP1(base));
    assert.deepEqual(editor.sent.filter(m => m.t === 'reject'), []);
    assert.deepEqual(source.getState().doc.blocks.map(b => b.id), ['h', 'p1', 'n', 'p2']);
  });

  it("another editor's change to the block still does", () => {
    const source = createJinshuSource({ key: 'w3', defaultDoc: lesson() });
    const one = fakeChannel();
    const two = fakeChannel();
    serveOn(source, { doc: 'w3', role: 'editor' }, one);
    serveOn(source, { doc: 'w3', role: 'editor' }, two);
    const base = source.getState().revision;
    one.emit(replaceP1(base, 'Mine'));
    two.emit(insertAfterP1(base));
    assert.equal(two.sent.filter(m => m.t === 'reject')[0]?.problems[0].code, 'CHANGED_SINCE');
  });
});

describe('history replays what happened', () => {
  const AGENT = { kind: 'agent', id: 'codex', label: 'Codex' };

  it('undoing an earlier unrelated batch keeps the ids later batches minted and built on', () => {
    const source = createJinshuSource({ key: 'w3', defaultDoc: lesson(), largeAgentEdits: 'direct' });
    const rev = () => source.getState().revision;
    applyBatch(source, { batchId: 'h1', origin: PERSON, base: rev(), ops: [{ op: 'edit', id: 'p1', find: 'First', replace: 'Opening' }] });
    applyBatch(source, { batchId: 'a1', origin: AGENT, base: rev(), ops: [{ op: 'insert', at: { after: 'p2' }, markup: '<p>Agent line.</p>' }] });
    const added = source.getState().doc.blocks.at(-1).id;
    applyBatch(source, { batchId: 'h2', origin: PERSON, base: rev(), ops: [{ op: 'edit', id: added, find: 'Agent', replace: 'Kept' }] });
    const res = source.undo('h1');
    assert.deepEqual(res.problems, []);
    const blocks = source.getState().doc.blocks;
    assert.equal(blocks.at(-1).id, added);
    assert.equal(plainText(blocks.at(-1).runs), 'Kept line.');
    assert.equal(plainText(blocks[1].runs), 'First paragraph.');
  });

  it('redo restores the same ids, rows included', () => {
    const source = createJinshuSource({ key: 'w3', defaultDoc: lesson() });
    applyBatch(source, { batchId: 'i', origin: PERSON, base: source.getState().revision, ops: [{ op: 'insert', at: { after: 'p2' }, markup: '<table id="t"><tr><td>a</td></tr></table>' }] });
    applyBatch(source, { batchId: 'r', origin: PERSON, base: source.getState().revision, ops: [{ op: 'table-row', id: 't', action: 'insert' }] });
    const before = source.getState().doc;
    source.undo();
    source.undo();
    source.redo();
    source.redo();
    assert.deepEqual(source.getState().doc, before);
  });
});

describe('an upload finishing never brings back the local file', () => {
  const uploading = () => {
    let finish;
    const source = createJinshuSource({
      key: 'w3',
      defaultDoc: lesson(),
      media: {
        pick: async () => ({ file: { path: 'lx://temp/a.png', name: 'a.png', size: 10, type: 'image/png' } }),
        upload: () => new Promise(resolve => (finish = resolve)),
      },
    });
    const ch = fakeChannel();
    serveOn(source, { role: 'editor' }, ch);
    return { source, ch, done: src => finish({ src, width: 4, height: 3 }) };
  };
  const srcs = source => source.getState().doc.blocks.filter(b => b.type === 'image').map(b => b.src);

  it('the open page gets the new address, and undo then redo restores it', async () => {
    const { source, ch, done } = uploading();
    ch.emit({ t: 'media', action: 'pick', kind: 'image', at: { after: 'p2' } });
    await wait(0);
    done('https://cdn.example/a.png');
    await wait(0);
    const shown = ch.sent.reduce((doc, m) => (m.t === 'snapshot' ? m.doc : m.t === 'delta' ? applyDocDelta(doc, m) : doc), undefined);
    assert.deepEqual(shown.blocks, source.getState().doc.blocks);
    const later = fakeChannel();
    serveOn(source, { role: 'editor' }, later);
    assert.ok(!later.sent.some(m => m.t === 'upload-progress'), 'a page opened after it sees no upload going on');
    assert.deepEqual(srcs(source), ['https://cdn.example/a.png']);
    source.undo();
    source.redo();
    assert.deepEqual(srcs(source), ['https://cdn.example/a.png']);
  });

  for (const [what, write] of [
    // As Source mode leaves: each changed block written back from the text it showed, the local src included.
    ['a block replace', img => ({ op: 'replace', id: img.id, blocks: [{ ...img, alt: 'A' }] })],
    ['a rewrite', img => ({ op: 'rewrite', markup: `<h1 id="h">Week 3</h1><p id="p1">First paragraph.</p><p id="p2">Second paragraph.</p><image id="${img.id}" src="${img.src}" alt="A"/>` })],
  ]) {
    it(`${what} written before the upload landed is not stale for it, and keeps the uploaded src`, async () => {
      const { source, ch, done } = uploading();
      ch.emit({ t: 'media', action: 'pick', kind: 'image', at: { after: 'p2' } });
      await wait(0);
      const before = source.getState();
      const img = before.doc.blocks.find(b => b.type === 'image');
      done('https://cdn.example/a.png');
      await wait(0);
      const res = applyBatch(source, { batchId: 'w', origin: PERSON, base: before.revision, ops: [write(img)] });
      assert.deepEqual(res.problems.filter(p => p.severity === 'error'), []);
      assert.deepEqual(srcs(source), ['https://cdn.example/a.png']);
      assert.equal(source.getState().doc.blocks.find(b => b.type === 'image').alt, 'A');
    });
  }

  it('undoing an earlier batch replays the uploaded src', async () => {
    const { source, ch, done } = uploading();
    applyBatch(source, { batchId: 'e', origin: PERSON, base: source.getState().revision, ops: [{ op: 'edit', id: 'p1', find: 'First', replace: 'Opening' }] });
    ch.emit({ t: 'media', action: 'pick', kind: 'image', at: { after: 'p2' } });
    await wait(0);
    done('https://cdn.example/a.png');
    await wait(0);
    assert.deepEqual(source.undo('e').problems, []);
    assert.deepEqual(srcs(source), ['https://cdn.example/a.png']);
  });
});

describe('replacing a media file keeps the block', () => {
  const withMedia = (blocks, media) => {
    const source = createJinshuSource({ key: 'w3', defaultDoc: createDocument({ blocks: [paragraph('Intro', { id: 'p' }), ...blocks] }), media });
    const ch = fakeChannel();
    serveOn(source, { role: 'editor' }, ch);
    return { source, ch, block: id => findBlockById(source.getState().doc, id), progress: () => ch.sent.filter(m => m.t === 'upload-progress') };
  };
  const steps = source => source.getState().history.filter(e => !e.undone).length;

  it('an image keeps its id, alt, caption and width, takes the new shape, and is one undo step', async () => {
    const { source, ch, block } = withMedia(
      [image('https://cdn.example/old.png', { id: 'img', alt: 'A chart', caption: 'Sales', size: 'md', width: 800, height: 600 })],
      { pick: async () => ({ src: 'https://cdn.example/new.png', width: 400, height: 300 }), upload: async file => ({ src: `https://cdn.example/${file.name}` }) },
    );
    const before = steps(source);
    ch.emit({ t: 'media', action: 'pick', kind: 'image', replacingId: 'img' });
    await wait(0);
    const img = block('img');
    assert.equal(img.src, 'https://cdn.example/new.png');
    assert.deepEqual([img.alt, plainText(img.caption), img.size, img.width, img.height], ['A chart', 'Sales', 'md', 400, 300]);
    assert.equal(steps(source), before + 1);
    source.undo();
    assert.deepEqual([block('img').src, block('img').height], ['https://cdn.example/old.png', 600]);
    // A file that gives no shape clears the old one, which would distort it.
    ch.emit({ t: 'media', action: 'files', replacingId: 'img', files: [{ path: 'lx://temp/x', type: 'image/png', name: 'x.png', size: 3 }] });
    await wait(0);
    assert.deepEqual([block('img').src, block('img').width, block('img').height], ['https://cdn.example/x.png', undefined, undefined]);
  });

  it('a video keeps its caption and policy, clears what the new file does not say, and keeps only chapters within its length', async () => {
    const { block, ch } = withMedia(
      [video('https://cdn.example/old.mp4', { id: 'v', poster: 'https://cdn.example/old.jpg', durationMs: 90000, caption: 'Lecture', seek: 'played-only', maxRate: 1.5, chapters: [{ atMs: 0, title: 'Start' }, { atMs: 30000, title: 'Middle' }, { atMs: 70000, title: 'End' }] })],
      { pick: async () => ({ src: 'https://cdn.example/new.mp4', durationMs: 60000 }) },
    );
    ch.emit({ t: 'media', action: 'pick', kind: 'video', replacingId: 'v' });
    await wait(0);
    const v = block('v');
    assert.deepEqual([v.src, v.poster, v.durationMs, plainText(v.caption), v.seek, v.maxRate], ['https://cdn.example/new.mp4', undefined, 60000, 'Lecture', 'played-only', 1.5]);
    assert.deepEqual(v.chapters.map(c => c.title), ['Start', 'Middle']);
  });

  it('a file keeps its description and display and takes the new name and facts', async () => {
    const { block, ch } = withMedia(
      [fileBlock('https://cdn.example/a.pdf', 'a.pdf', { id: 'f', description: 'Week 3 notes', display: 'inline', pageCount: 12, sizeBytes: 9000 })],
      { pick: async () => ({ src: 'https://cdn.example/b.pdf', name: 'b.pdf', mimeType: 'application/pdf' }) },
    );
    ch.emit({ t: 'media', action: 'pick', kind: 'file', replacingId: 'f' });
    await wait(0);
    const f = block('f');
    assert.deepEqual([f.src, f.name, f.mimeType, f.sizeBytes, f.pageCount, f.description, f.display], ['https://cdn.example/b.pdf', 'b.pdf', 'application/pdf', undefined, undefined, 'Week 3 notes', 'inline']);
  });

  it('a canceled pick changes nothing and says nothing', async () => {
    const { source, ch, progress } = withMedia([image('https://cdn.example/old.png', { id: 'img' })], { pick: async () => null, upload: async () => ({ src: 'x' }) });
    const before = source.getState().revision;
    ch.emit({ t: 'media', action: 'pick', kind: 'image', replacingId: 'img' });
    await wait(0);
    assert.equal(source.getState().revision, before);
    assert.deepEqual(progress(), []);
  });

  it('a local file uploads first: the document keeps the old file, the page sees the new one, and it lands as one step', async () => {
    let finish;
    const { source, ch, block, progress } = withMedia([image('https://cdn.example/old.png', { id: 'img', alt: 'A chart' })], {
      pick: async () => ({ file: { path: 'lx://temp/new.png', name: 'new.png', size: 10, type: 'image/png' } }),
      upload: (file, onProgress) => new Promise(resolve => { onProgress(0.5); finish = resolve; }),
    });
    const before = steps(source);
    ch.emit({ t: 'media', action: 'pick', kind: 'image', replacingId: 'img' });
    await wait(0);
    assert.equal(block('img').src, 'https://cdn.example/old.png', 'no local path in the document');
    assert.deepEqual(progress().at(-1), { t: 'upload-progress', blockId: 'img', ratio: 0.5, previewSrc: 'lx://temp/new.png' });
    const late = fakeChannel();
    serveOn(source, { role: 'editor' }, late);
    assert.ok(late.sent.some(m => m.t === 'upload-progress' && m.previewSrc === 'lx://temp/new.png'), 'a page opened meanwhile hears it');
    finish({ src: 'https://cdn.example/new.png', width: 4, height: 3 });
    await wait(0);
    assert.deepEqual([block('img').src, block('img').alt, block('img').width], ['https://cdn.example/new.png', 'A chart', 4]);
    assert.deepEqual(progress().at(-1), { t: 'upload-progress', blockId: 'img', ratio: 1 });
    assert.equal(steps(source), before + 1);
    source.undo();
    assert.equal(block('img').src, 'https://cdn.example/old.png');
  });

  it('a failed upload keeps the old file and waits: retry uploads again, dismiss gives it up', async () => {
    let attempt = 0;
    const { ch, block, progress } = withMedia([image('https://cdn.example/old.png', { id: 'img' })], {
      pick: async () => ({ file: { path: 'lx://temp/new.png', name: 'new.png', size: 10, type: 'image/png' } }),
      upload: async () => {
        attempt += 1;
        if (attempt < 3) throw new Error('offline');
        return { src: 'https://cdn.example/new.png' };
      },
    });
    ch.emit({ t: 'media', action: 'pick', kind: 'image', replacingId: 'img' });
    await wait(0);
    assert.equal(block('img').src, 'https://cdn.example/old.png');
    assert.equal(progress().at(-1).failed, true);
    ch.emit({ t: 'answer', kind: 'failed-upload', id: 'img', answer: 'retry' });
    await wait(0);
    assert.equal(progress().at(-1).failed, true, 'failed again');
    ch.emit({ t: 'answer', kind: 'failed-upload', id: 'img', answer: 'retry' });
    await wait(0);
    assert.equal(block('img').src, 'https://cdn.example/new.png');
    assert.equal(attempt, 3);

    const gaveUp = withMedia([image('https://cdn.example/old.png', { id: 'img' })], {
      pick: async () => ({ file: { path: 'lx://temp/new.png', name: 'new.png', size: 10, type: 'image/png' } }),
      upload: async () => { throw new Error('offline'); },
    });
    gaveUp.ch.emit({ t: 'media', action: 'pick', kind: 'image', replacingId: 'img' });
    await wait(0);
    gaveUp.ch.emit({ t: 'answer', kind: 'failed-upload', id: 'img', answer: 'leave-out' });
    assert.deepEqual(gaveUp.progress().at(-1), { t: 'upload-progress', blockId: 'img', ratio: 1 });
    assert.equal(gaveUp.block('img').src, 'https://cdn.example/old.png');
  });

  it('a new block whose upload failed says so, and giving it up removes the block with its local path', async () => {
    const { source, ch, progress } = withMedia([], {
      pick: async () => ({ file: { path: 'lx://temp/a.png', name: 'a.png', size: 10, type: 'image/png' } }),
      upload: async () => { throw new Error('offline'); },
    });
    ch.emit({ t: 'media', action: 'pick', kind: 'image', at: { after: 'p' } });
    await wait(0);
    const temp = source.getState().doc.blocks.find(b => b.type === 'image');
    assert.equal(progress().at(-1).failed, true);
    assert.equal(progress().at(-1).blockId, temp.id);
    ch.emit({ t: 'answer', kind: 'failed-upload', id: temp.id, answer: 'leave-out' });
    assert.deepEqual(source.getState().doc.blocks.map(b => b.type), ['paragraph']);
  });

  it('one dropped file of the selected block\'s kind replaces it; another kind goes in after it', async () => {
    const { source, ch, block } = withMedia([image('https://cdn.example/old.png', { id: 'img', caption: 'Kept' })], {
      pick: async () => null,
      upload: async file => ({ src: `https://cdn.example/${file.name}` }),
    });
    ch.emit({ t: 'media', action: 'files', replacingId: 'img', at: { after: 'img' }, files: [{ path: 'lx://temp/1', type: 'image/png', name: 'shot.png', size: 5 }] });
    await wait(0);
    assert.deepEqual([block('img').src, plainText(block('img').caption)], ['https://cdn.example/shot.png', 'Kept']);
    ch.emit({ t: 'media', action: 'files', replacingId: 'img', at: { after: 'img' }, files: [{ path: 'lx://temp/2', type: 'application/pdf', name: 'notes.pdf', size: 5 }] });
    await wait(0);
    assert.deepEqual(source.getState().doc.blocks.map(b => b.type), ['paragraph', 'image', 'file']);
    assert.equal(block('img').src, 'https://cdn.example/shot.png');
  });
});

describe('a file that comes when its block is not what it was', () => {
  const [OLD, NEW, OTHER] = ['old', 'new', 'other'].map(name => `https://cdn.example/${name}.png`);
  const LOCAL = 'lx://temp/new.png';
  const file = type => ({ path: LOCAL, name: 'new.png', size: 10, type });
  /** A document with `blocks` whose next upload ends with `land`; `stored` is what the app's store has. */
  const upload = async (blocks, type, target) => {
    const uploaded = Promise.withResolvers();
    const store = { doc: createDocument({ blocks: [paragraph('Intro', { id: 'p' }), ...blocks] }), version: 'v1' };
    const device = new Map();
    const source = await createJinshuSources(() => ({
      storage: { get: async k => device.get(k), set: async (k, v) => void device.set(k, structuredClone(v)), delete: async k => void device.delete(k) },
      load: async () => ({ ...store }),
      save: async ({ baseVersion }) => (baseVersion === store.version ? { status: 'saved', version: 'v3' } : { status: 'conflict' }),
      saveAs: async ({ doc }) => ((store.copy = doc), { status: 'saved' }),
      media: { pick: async () => ({ file: file(type) }), upload: () => uploaded.promise },
    })).open('w3');
    const ch = fakeChannel();
    serveOn(source, { role: 'editor' }, ch);
    ch.emit({ t: 'media', action: 'files', at: { end: 'doc' }, files: [file(type)], ...(target ? { replacingId: target } : {}) });
    await wait(0);
    const put = op => assert.equal(source.apply([op], { by: 'person' }).status, 'applied');
    return { source, put, store, device, ch, waits: () => source.getState().waiting.map(({ kind, id }) => [kind, id]), block: id => findBlockById(source.getState().doc, id), land: async answer => (uploaded.resolve(answer), await wait(0)), fail: async () => (uploaded.reject(new Error('offline')), await wait(0)) };
  };

  it('another address given to a picture meanwhile stands, and the new file waits beside it; as it was, it takes the new file', async () => {
    const change = { op: 'update', id: 'img', attributes: { src: OTHER } };
    const others = (it, blocks) => Object.assign(it.store, { doc: createDocument({ blocks: [paragraph('Intro', { id: 'p' }), ...blocks] }), version: 'v2' });
    const theirs = async (it, blocks) => {
      it.put({ op: 'edit', id: 'p', find: 'Intro', replace: 'Mine' });
      others(it, blocks);
      await it.source.refresh();
      assert.equal((await settleConflict(it.source, 'theirs')).status, 'settled');
    };
    for (const [how, act, src, isBeside] of [
      ['given by the person', it => it.put(change), OTHER, true],
      ['given and taken back', it => (it.put(change), it.source.undo()), NEW, false],
      ['loaded', async it => (others(it, [image(OTHER, { id: 'img' })]), assert.equal((await it.source.refresh()).status, 'reloaded')), OTHER, true],
      ['taken with theirs', it => theirs(it, [image(OTHER, { id: 'img' })]), OTHER, true],
      ['gone with theirs', it => theirs(it, []), undefined, true],
      ['other words around it', it => it.put({ op: 'update', id: 'img', attributes: { alt: 'A map' } }), NEW, false],
    ]) {
      const it = await upload([image(OLD, { id: 'img', alt: 'City' })], 'image/png', 'img');
      await act(it);
      await it.land({ src: NEW });
      const { waiting } = it.source.getState();
      assert.deepEqual([it.block('img')?.src, waiting.map(({ kind, doc }) => [kind, doc.blocks[0].src, doc.blocks[0].alt])], [src, isBeside ? [['displaced-edit', NEW, 'City']] : []], how);
      if (!isBeside) continue;
      assert.equal((await it.source.answerDisplacedEdit(waiting[0].id, 'insert')).status, 'settled', how);
      const shown = it.source.getState().doc.blocks.filter(b => b.type === 'image');
      assert.deepEqual([shown.map(b => b.src), new Set(shown.map(b => b.id)).size], [src ? [src, NEW] : [NEW], shown.length], how);
    }
  });

  it('a copy asked for before another version took the draft’s place has the picture the draft had', async () => {
    for (const [given, src] of [[undefined, NEW], [OTHER, OTHER]]) {
      const it = await upload([image(OLD, { id: 'img' })], 'image/png', 'img');
      it.put(given ? { op: 'update', id: 'img', attributes: { src: given } } : { op: 'edit', id: 'p', find: 'Intro', replace: 'Mine' });
      const copied = it.source.saveAs();
      Object.assign(it.store, { doc: createDocument({ blocks: [paragraph('Theirs', { id: 'q' })] }), version: 'v2' });
      await it.source.refresh();
      assert.equal((await settleConflict(it.source, 'theirs')).status, 'settled');
      await it.land({ src: NEW });
      await copied;
      assert.equal(findBlockById(it.store.copy, 'img').src, src);
    }
  });

  it('the name and the poster given to a file meanwhile stay; what the file itself says comes with it', async () => {
    for (const target of [undefined, 'f']) {
      const it = await upload(target ? [fileBlock('https://cdn.example/a.pdf', 'a.pdf', { id: 'f' })] : [], 'application/pdf', target);
      const id = target ?? it.source.getState().doc.blocks.at(-1).id;
      it.put({ op: 'update', id, attributes: { name: 'Plan' } });
      await it.land({ src: 'https://cdn.example/b.pdf', name: 'b.pdf', sizeBytes: 12 });
      const { src, name, sizeBytes } = it.block(id);
      assert.deepEqual([src, name, sizeBytes], ['https://cdn.example/b.pdf', 'Plan', 12]);
      if (target) continue; // there the new file is a step of its own
      it.source.undo();
      assert.equal(it.block(id).name, 'b.pdf', 'undo takes back the person’s name alone');
      it.source.redo();
      assert.equal(it.block(id).name, 'Plan');
    }
    const it = await upload([video('https://cdn.example/a.mp4', { id: 'v' })], 'video/mp4', 'v');
    it.put({ op: 'update', id: 'v', attributes: { poster: OLD } });
    await it.land({ src: 'https://cdn.example/b.mp4', poster: OTHER, durationMs: 9000 });
    assert.deepEqual([it.block('v').src, it.block('v').poster, it.block('v').durationMs], ['https://cdn.example/b.mp4', OLD, 9000]);
  });

  it('a picture the person took out is no question until they bring it back, and one taken out while they chose a file says so', async () => {
    const it = await upload([image(OLD, { id: 'img' })], 'image/png', 'img');
    it.put({ op: 'delete', id: 'img' });
    await it.land({ src: NEW });
    assert.deepEqual(it.waits(), []);
    it.source.undo();
    assert.deepEqual([it.waits(), it.block('img').src], [[['failed-upload', 'img']], OLD]);
    it.ch.emit({ t: 'media', action: 'pick', kind: 'image', replacingId: 'img' });
    it.put({ op: 'delete', id: 'img' });
    await wait(0);
    assert.ok(it.ch.sent.some(m => m.t === 'refused' && m.action === 'pick'), 'the person hears that the file they chose has no place');
  });

  it('a file that failed is asked about only while its picture still shows it, on the page too', async () => {
    const it = await upload([], 'image/png');
    const { id } = it.source.getState().doc.blocks.at(-1);
    const shown = () => it.ch.sent.findLast(m => m.t === 'upload-progress' && m.blockId === id);
    await it.fail();
    assert.deepEqual([it.waits(), shown().failed], [[['failed-upload', id]], true]);
    it.put({ op: 'update', id, attributes: { src: OTHER } });
    assert.deepEqual([it.waits(), shown().failed], [[], undefined]);
    it.source.undo();
    assert.deepEqual([it.waits(), shown().failed], [[['failed-upload', id]], true]);
  });

  it('what a page could not put in is kept with the address its picture got, whichever came first, also when the app ends before the page', async () => {
    const kept = source => source.getState().waiting.filter(({ kind }) => kind === 'displaced-edit').map(({ doc }) => doc.blocks.map(({ src }) => src));
    for (const order of [['lost', 'left', 'landed'], ['lost', 'landed', 'ends', 'left'], ['landed', 'lost', 'ends', 'left']]) {
      const it = await upload([], 'image/png');
      const steps = {
        lost: () => it.ch.emit({ t: 'lost', id: 'b1', text: { blocks: [paragraph('Mine', { id: 'm' }), image(LOCAL, { id: 'own' })], after: 'p' } }),
        landed: () => it.land({ src: NEW }),
        left: () => it.ch.close(),
        ends: async () => {
          await wait(5);
          const device = structuredClone(it.device);
          const next = await createJinshuSources(() => ({ storage: { get: async k => device.get(k), set: async () => {}, delete: async () => {} }, load: async () => ({ ...it.store }) })).open('w3');
          assert.deepEqual(kept(next), [[undefined, NEW]], `the next run, ${order}`);
        },
      };
      for (const step of order) await steps[step]();
      assert.deepEqual(kept(it.source), [[undefined, NEW]], String(order));
    }
  });

  it('words suggested for a picture wait as outdated once it shows another one, and its size does not', async () => {
    const source = createJinshuSource({ key: 'w3', defaultDoc: createDocument({ blocks: [image(OLD, { id: 'img' })] }) });
    const agent = agentAs(source, { kind: 'agent', id: 'helper' });
    agent.read();
    for (const attributes of [{ alt: 'A city at night' }, { size: 'md' }]) assert.equal(agent.apply([{ op: 'update', id: 'img', attributes }]).status, 'suggested');
    source.apply([{ op: 'update', id: 'img', attributes: { src: OTHER } }], { by: 'person' });
    assert.deepEqual(suggestionsOf(source).map(s => s.status), ['outdated', 'pending']);
    source.undo();
    assert.deepEqual(suggestionsOf(source).map(s => s.status), ['pending', 'pending']);
  });
});

describe('what someone is typing counts for whoever writes beside it', () => {
  const start = () => createDocument({ title: 'Pay', blocks: [heading(1, 'Private', { id: 'prv' }), paragraph('Here', { id: 'at' }), heading(1, 'Other', { id: 'oth' }), paragraph('There', { id: 'far' })] });
  const text = (id, to, insert) => ({ op: 'text', target: { blockId: id }, from: 0, to, insert: [{ text: insert }] });
  const typed = op => (page, base) => page.emit({ t: 'typing', typed: { base, ops: [op] } });
  const inMarkdown = page => {
    page.emit({ t: 'source', action: 'open' });
    const { session, sections } = page.sent.findLast(m => m.t === 'source');
    page.emit({ t: 'source', action: 'write', session, sections: sections.filter(s => s.text.includes('Private')).map(s => ({ ...s, text: s.text.replace('Private', 'Public') })) });
  };
  const cases = [
    ['nothing typed', () => {}, []],
    ['the heading renamed', typed(text('prv', 7, 'Public')), ['stream', 'insert', 'move']],
    ['the heading renamed, and no word told yet', page => (page.emit({ t: 'focus', blockIds: ['prv'] }), page.emit({ t: 'typing' })), ['stream', 'insert', 'move']],
    ['the heading renamed in Markdown', inMarkdown, ['stream', 'insert', 'move']],
    ['another heading renamed', typed(text('oth', 5, 'Next')), []],
    ['the words it edits', typed(text('at', 4, 'Where')), ['stream', 'insert', 'edit']],
    ['the title', typed({ op: 'set-meta', title: 'Pay 2' }), ['title']],
  ];
  const edits = {
    insert: [{ op: 'insert', at: { after: 'at' }, blocks: [paragraph('Salary')] }],
    move: [{ op: 'move', id: 'far', to: { after: 'at' } }],
    edit: [{ op: 'edit', id: 'at', find: 'Here', replace: 'Now' }],
    title: [{ op: 'set-meta', title: 'Wages' }],
  };
  const open = async type => {
    const source = await createJinshuSources(() => ({ load: async () => ({ doc: start(), version: 'v1' }) })).open('w3');
    const page = fakeChannel();
    serveOn(source, { role: 'editor' }, page);
    const agent = source.agent({ id: 'helper', label: 'Helper' });
    agent.read();
    const stream = agent.stream({ at: { after: 'at' }, mode: 'direct' });
    stream.push('<p>Salary</p>');
    const base = source.getState().revision;
    type(page, base);
    return { source, agent, stream, base };
  };

  it('an agent’s direct edit there waits as a suggestion, and the app’s edit for an older revision is refused', async () => {
    for (const [what, type, held] of cases) {
      const answers = { stream: (await open(type)).stream.finish().status };
      const strict = {};
      for (const [name, ops] of Object.entries(edits)) {
        const { agent } = await open(type);
        const { status, downgraded } = agent.apply(ops, { mode: 'direct' });
        answers[name] = status;
        assert.equal(downgraded, status === 'suggested' ? 'focus' : undefined, `${what}: ${name}`);
        const { source, base } = await open(type);
        const { status: answer, reason } = source.apply(ops, { base });
        strict[name] = reason ?? answer;
        if (reason) assert.equal(source.apply(ops).status, 'applied', 'without a base the app means the document as it is');
      }
      const all = ['stream', ...Object.keys(edits)];
      assert.deepEqual([all.filter(name => answers[name] === 'suggested'), Object.keys(edits).filter(name => strict[name] === 'changed-since')], [held, held.filter(name => name !== 'stream')], `${what}: ${JSON.stringify([answers, strict])}`);
    }
  });
});

describe('a message too large for the channel', () => {
  /** The page's end: it refuses what the real one does. */
  const narrow = channel => ({
    send(message) {
      const text = JSON.stringify(message);
      if (Buffer.byteLength(text) > 65_536) throw Error('VIEW_LIMIT: channel payload too large');
      channel.emit(JSON.parse(text));
    },
  });
  const opened = () => {
    const source = createJinshuSource({ key: 'w3', defaultDoc: lesson() });
    const editor = fakeChannel();
    serveOn(source, { doc: 'w3', role: 'editor' }, editor);
    editor.sent.length = 0;
    const insert = text => ({ t: 'ops', batch: { batchId: 'big', origin: PERSON, base: source.getState().revision, mode: 'direct', ops: [{ op: 'insert', at: { end: 'doc' }, blocks: text.map((t, i) => paragraph(t, { id: `n${i}` })) }] } });
    return { source, editor, insert, text: () => source.getState().doc.blocks.slice(-10).map(b => plainText(b.runs)) };
  };

  it('goes in pieces and lands as one step', () => {
    for (const unit of ['words "quoted" \\ and more ', '极限描述函数的走向', 'a😀b']) {
      const { source, editor, insert, text } = opened();
      const words = Array.from({ length: 10 }, (_, i) => `${i}${unit.repeat(Math.ceil(24_000 / unit.length))}`);
      assert.equal(sendTo(narrow(editor), insert(words)), true);
      assert.deepEqual(text(), words);
      assert.deepEqual(editor.sent.filter(m => m.t === 'ack').map(m => m.batchId), ['big']);
      source.undo();
      assert.equal(source.getState().doc.blocks.length, lesson().blocks.length);
    }
  });

  it('says so when it cannot go, and the next message is not mixed with what went', () => {
    const { source, editor, insert } = opened();
    let left = 1;
    const failing = { send: message => { if (message.t === 'piece' && left-- <= 0) throw Error('VIEW_LIMIT: too many pending channel frames'); narrow(editor).send(message); } };
    assert.equal(sendTo(failing, insert(['x'.repeat(40_000), 'y'.repeat(40_000)])), false);
    assert.equal(source.getState().doc.blocks.length, lesson().blocks.length);
    assert.equal(sendTo({ send() { throw Error('Channel is closed'); } }, { t: 'typing' }), false);
    assert.equal(sendTo(narrow(editor), insert(Array.from({ length: 10 }, () => 'z'.repeat(9_000)))), true);
    assert.equal(source.getState().doc.blocks.length, lesson().blocks.length + 10);
  });
});

describe('replacing every match', () => {
  const open = blocks => {
    const source = createJinshuSource({ key: 'w3', defaultDoc: createDocument({ blocks }) });
    const editor = fakeChannel();
    serveOn(source, { role: 'editor' }, editor);
    editor.sent.length = 0;
    return { source, editor, texts: () => source.getState().doc.blocks.map(b => b.latex ?? b.code ?? plainText(b.runs)) };
  };

  it('is one step, answered with the count once the change is on its way', () => {
    const { source, editor, texts } = open([paragraph('one cat, two cats'), paragraph('no match'), paragraph('Cat')]);
    editor.emit({ t: 'replace', query: 'cat', replacement: 'dog' });
    assert.deepEqual(texts(), ['one dog, two dogs', 'no match', 'dog']);
    assert.deepEqual(editor.sent.map(m => m.t).filter(t => t === 'delta' || t === 'replaced'), ['delta', 'replaced']);
    assert.deepEqual(editor.sent.at(-1), { t: 'replaced', count: 3 });
    const { history } = source.getState();
    assert.deepEqual([history.length, ...['en', 'zh-CN'].map(language => formatHistoryEntry(history[0], language))], [1, 'Replaced “cat”: “dog, two dogs”', '替换“cat”：“dog, two dogs”']);
    source.undo();
    assert.deepEqual(texts(), ['one cat, two cats', 'no match', 'Cat']);
  });

  it('keeps to the case and the expression asked for', () => {
    const { editor, texts } = open([paragraph('Cat cat c1 c2')]);
    editor.emit({ t: 'replace', query: 'Cat', matchCase: true, replacement: 'dog' });
    editor.emit({ t: 'replace', query: 'c(\\d)', regex: true, replacement: 'n$1' });
    editor.emit({ t: 'replace', query: 'c(', regex: true, replacement: 'x' });
    assert.deepEqual(texts(), ['dog cat n1 n2']);
    assert.deepEqual(editor.sent.filter(m => m.t === 'replaced').map(m => m.count), [1, 2, 0]);
  });

  it('reaches equations and code, skipping an unknown block', () => {
    const { editor, texts } = open([mathBlock('cat^2'), codeBlock('cat()'), { id: 'x', type: 'x-acme-note', version: 1, attributes: {}, fallback: '', runs: [{ text: 'a cat' }] }]);
    editor.emit({ t: 'replace', query: 'cat', replacement: 'dog' });
    assert.deepEqual(texts(), ['dog^2', 'dog()', 'a cat']);
  });

  it('changes the rest when some places cannot take the text, and says how many', () => {
    const full = 'x'.repeat(30_000);
    const { source, editor, texts } = open([paragraph('x here'), paragraph(full), paragraph('and x')]);
    editor.emit({ t: 'replace', query: 'x', replacement: 'yy' });
    assert.deepEqual(texts(), ['yy here', full, 'and yy']);
    assert.deepEqual(editor.sent.at(-1), { t: 'replaced', count: 2, skipped: 30_000 });
    assert.equal(source.getState().history.length, 1);
  });
});

describe('an agent writing as it thinks', () => {
  const AGENT = { kind: 'agent', id: 'a' };
  const applied = (page, m) => (m.t === 'stream' && m.status === 'streaming' ? [...page.slice(0, m.from), ...m.blocks] : page);
  const streamed = (paragraphs, during = () => {}) => {
    const source = createJinshuSource({ key: 'w3', defaultDoc: lesson() });
    const editor = fakeChannel();
    serveOn(source, { doc: 'w3', role: 'editor' }, editor);
    const writer = agentAs(source, AGENT);
    writer.read();
    const stream = writer.stream({ at: { end: 'doc' }, mode: 'direct' });
    const now = Date.now;
    let clock = now();
    Date.now = () => (clock += 100);
    let last;
    try {
      for (let p = 0; p < paragraphs; p++) {
        for (const piece of [`<p>Paragraph ${p} `, 'comes in <b>three</b> ', 'pieces.</p>\n']) last = stream.push(piece);
        during(p, source, last);
      }
    } finally {
      Date.now = now;
    }
    const messages = editor.sent.filter(m => m.t === 'stream');
    return { source, stream, messages, last };
  };

  it('a page hears of what changed only, and has all of it', () => {
    const { messages, last, stream, source } = streamed(40);
    assert.equal(messages.length, 120);
    assert.ok(messages.every(m => m.blocks.length <= 1), 'never what it already has');
    assert.deepEqual(messages.reduce(applied, []), last.blocks);
    assert.deepEqual(stream.finish().problems, []);
    assert.deepEqual(source.getState().doc.blocks.slice(-40), last.blocks, 'the same blocks, by the ids the page showed them with');
  });

  it('pieces that come at once are one message, and the rest follows', async () => {
    const source = createJinshuSource({ key: 'w3', defaultDoc: lesson() });
    const editor = fakeChannel();
    serveOn(source, { doc: 'w3', role: 'editor' }, editor);
    const writer = agentAs(source, AGENT);
    writer.read();
    const stream = writer.stream({ at: { end: 'doc' }, mode: 'direct' });
    for (let i = 0; i < 30; i++) stream.push(`<p>${i}</p>`);
    const messages = () => editor.sent.filter(m => m.t === 'stream');
    assert.equal(messages().length, 1);
    await wait(200);
    assert.equal(messages().length, 2);
    assert.equal(messages().reduce(applied, []).length, 30);
  });

  it('a page that opens meanwhile starts with what is there', () => {
    let late;
    const { last } = streamed(6, (p, source) => {
      if (p !== 3) return;
      late = fakeChannel();
      serveOn(source, { doc: 'w3', role: 'editor' }, late);
    });
    assert.deepEqual(late.sent.reduce(applied, []), last.blocks);
  });
});

describe('replacing the draft', () => {
  const MD = '# Week 3\n\nFirst **paragraph**.\n\n- one\n- two\n';
  it("'theirs' is one step: undo brings the draft back over the newer file, and redo goes to the file again", async () => {
    const saves = [];
    const theirs = createDocument({ title: 'Theirs', blocks: [paragraph('Their text.', { id: 'p1' })] });
    const source = createJinshuSource({
      key: 'w3',
      defaultDoc: lesson(),
      save: async req => {
        saves.push(req);
        return req.baseVersion === 'v9' ? { status: 'saved', version: 'v10' } : { status: 'conflict', remoteDoc: theirs, remoteVersion: 'v9' };
      },
    });
    applyBatch(source, { batchId: 'e', origin: PERSON, base: source.getState().revision, ops: [{ op: 'edit', id: 'p1', find: 'First', replace: 'Mine' }] });
    const mine = source.getState().doc;
    await source.save();
    await settleConflict(source, 'theirs');
    assert.deepEqual([source.getState().doc.title, source.getState().saveStatus], ['Theirs', 'saved']);
    source.undo();
    assert.deepEqual(source.getState().doc, mine);
    assert.equal(source.getState().saveStatus, 'dirty', 'the file still holds the other version');
    source.redo();
    assert.deepEqual([source.getState().doc.title, source.getState().saveStatus], ['Theirs', 'saved']);
    source.undo();
    source.undo();
    assert.equal(plainText(findBlockById(source.getState().doc, 'p1').runs), 'First paragraph.', 'the edits before it are still steps');
    source.redo();
    await source.save();
    assert.equal(saves.at(-1).baseVersion, 'v9');
    assert.equal(source.getState().saveStatus, 'saved');
  });

  it('the editor can ask what taking theirs would change, and is told when that is unknown', async () => {
    const theirs = createDocument({ title: 'Theirs', blocks: [paragraph('Their text.', { id: 'p1' })] });
    const source = createJinshuSource({ key: 'w3', defaultDoc: lesson(), save: async () => ({ status: 'conflict', remoteDoc: theirs, remoteVersion: 'v9' }) });
    const editor = fakeChannel();
    serveOn(source, { doc: 'w3', role: 'editor' }, editor);
    const compare = () => {
      editor.emit({ t: 'compare' });
      return editor.sent.findLast(m => m.t === 'comparison');
    };
    assert.deepEqual(compare(), { t: 'comparison' });
    applyBatch(source, { batchId: 'e', origin: PERSON, base: source.getState().revision, ops: [{ op: 'edit', id: 'p1', find: 'First', replace: 'Mine' }] });
    await source.save();
    assert.deepEqual(compare().diff, diffDocuments(source.getState().doc, theirs));
  });

  it('a batch based before a load is stale', async () => {
    const source = createJinshuSource({ key: 'w3', defaultDoc: lesson(), load: async () => ({ doc: lesson(), version: 'v2' }) });
    const base = source.getState().revision;
    await internals(source).load();
    const res = applyBatch(source, { batchId: 'x', origin: PERSON, base, ops: [{ op: 'edit', id: 'p1', find: 'First', replace: 'Late' }] });
    assert.equal(res.problems[0]?.code, 'CHANGED_SINCE');
  });

  it('so is one based before the app started again, though the clock was set back since', async () => {
    const first = createJinshuSource({ key: 'w3', defaultDoc: lesson() });
    const base = first.getState().revision;
    const { now } = Date;
    try {
      Date.now = () => now() - 3_600_000;
      const again = await import('./source/source.ts?after-a-restart');
      const source = again.createJinshuSource({ key: 'w3' }, { doc: lesson(), version: 'v1' });
      const add = { op: 'insert', at: { end: 'doc' }, blocks: [paragraph('Late')] };
      for (const [origin, op, code] of [[PERSON, { op: 'edit', id: 'p1', find: 'First', replace: 'Late' }, 'CHANGED_SINCE'], [{ kind: 'agent', id: 'a' }, add, 'CHANGED_SINCE'], [PERSON, add]]) {
        const res = applyBatch(source, { batchId: 'x', origin, base, ops: [op] });
        assert.equal(res.problems[0]?.code, code, `${op.op} of the ${origin.kind}`);
      }
    } finally {
      Date.now = now;
    }
  });

  it("markdown: 'theirs' keeps the remote file's bytes for what did not change", async () => {
    const remote = '# Theirs\n\nTheir __text__.\n\n* one\n* two\n';
    const source = createJinshuSource({
      key: 'w3',
      format: 'markdown',
      defaultText: MD,
      save: async () => ({ status: 'conflict', remoteText: remote, remoteVersion: 'v9' }),
    });
    applyBatch(source, { batchId: 'e', origin: PERSON, base: source.getState().revision, ops: [{ op: 'edit', id: source.getState().doc.blocks[0].id, find: 'First', replace: 'Mine' }] });
    await source.save();
    await settleConflict(source, 'theirs');
    assert.equal(source.file(), remote);
  });

  it('markdown: a restored draft keeps the bytes of the file it was based on', async () => {
    const odd = '# Week 3\n\nFirst __paragraph__.\n\n* one\n\nLast.\n';
    const store = new Map();
    const storage = { get: async k => store.get(k), set: async (k, v) => void store.set(k, v), delete: async k => void store.delete(k) };
    const first = createJinshuSource({ key: 'w3', format: 'markdown', defaultText: odd, storage });
    const last = first.getState().doc.blocks.at(-1).id;
    applyBatch(first, { batchId: 'a', origin: PERSON, base: first.getState().revision, ops: [{ op: 'edit', id: last, find: 'Last', replace: 'End' }] });
    await wait(0);
    const second = createJinshuSource({ key: 'w3', format: 'markdown', storage });
    assert.equal(await internals(second).restoreDraft(), true);
    assert.equal(second.file(), odd.replace('Last.', 'End.'));
    assert.equal(second.getState().canUndo, false);
  });
});

describe('save state reaches the page over the channel', () => {
  it('sends dirty and saving as they change', async () => {
    let finish;
    const source = createJinshuSource({ key: 'w3', defaultDoc: lesson(), save: () => new Promise(r => (finish = r)) });
    const ch = fakeChannel();
    serveOn(source, { role: 'editor' }, ch);
    const states = () => ch.sent.filter(m => m.t === 'save-state');
    assert.deepEqual(states().at(-1), { t: 'save-state', saveStatus: 'saved', unsaved: 'none' });
    ch.emit({ t: 'ops', batch: { batchId: 'b', origin: PERSON, base: source.getState().revision, ops: [{ op: 'edit', id: 'p1', find: 'First', replace: 'New' }] } });
    assert.deepEqual(states().at(-1), { t: 'save-state', saveStatus: 'dirty', unsaved: 'in-memory' });
    ch.emit({ t: 'save', action: 'save', requestId: 'q1' });
    await wait(0);
    assert.equal(states().at(-1).saveStatus, 'saving');
    finish({ status: 'saved', version: 'v2' });
    await wait(0);
    assert.deepEqual(states().at(-1), { t: 'save-state', saveStatus: 'saved', unsaved: 'none' });
    assert.deepEqual(ch.sent.find(m => m.t === 'save-result'), { t: 'save-result', requestId: 'q1', ok: true });
    const count = states().length;
    internals(source).setFocus(['p1']);
    assert.equal(states().length, count, 'unchanged state is not resent');
  });

  it('a page may leave once all that an open form holds is in the file, and not when some of it is not', async () => {
    const link = { op: 'text', target: { blockId: 'p1' }, from: 0, to: 5, insert: [{ text: 'Linked' }] };
    for (const [form, ok, file] of [[{ typed: { ops: [link] } }, true, /Linked paragraph/], [{}, false, /First paragraph/], [{ typed: { ops: [{ ...link, target: { blockId: 'gone' } }] } }, false, /First paragraph/]]) {
      const saved = [];
      const source = createJinshuSource({ key: 'w3', defaultDoc: lesson(), save: async ({ text }) => (saved.push(text), { status: 'saved', version: 'v2' }) });
      const ch = fakeChannel();
      const { send } = ch;
      ch.send = msg => (send(msg), msg.t === 'flush' && setImmediate(() => ch.emit({ t: 'flushed', ask: msg.ask, isOpen: true })));
      serveOn(source, { role: 'editor' }, ch);
      const base = source.getState().revision;
      agentAs(source, { kind: 'agent', id: 'a' }).apply([{ op: 'edit', id: 'p2', find: 'Second', replace: 'Next' }], { base, mode: 'direct' });
      ch.emit({ t: 'typing', ...(form.typed ? { typed: { ...form.typed, base } } : {}) });
      ch.emit({ t: 'save', action: 'save', requestId: 'q1' });
      for (let i = 0; i < 40; i++) await wait(250);
      assert.equal(ch.sent.find(m => m.t === 'save-result')?.ok, ok);
      for (const text of saved) assert.match(text, file);
    }
  });

  it('a save that meets a conflict answers not ok', async () => {
    const source = createJinshuSource({ key: 'w3', defaultDoc: lesson(), save: async () => ({ status: 'conflict', remoteDoc: lesson(), remoteVersion: 'v9' }) });
    const ch = fakeChannel();
    serveOn(source, { role: 'editor' }, ch);
    ch.emit({ t: 'ops', batch: { batchId: 'b', origin: PERSON, base: source.getState().revision, ops: [{ op: 'edit', id: 'p1', find: 'First', replace: 'New' }] } });
    ch.emit({ t: 'save', action: 'save', requestId: 'q1' });
    await wait(0);
    assert.deepEqual(ch.sent.find(m => m.t === 'save-result'), { t: 'save-result', requestId: 'q1', ok: false });
  });
});

describe('what a save says it saved', () => {
  const typing = (source, text) => ({ t: 'typing', typed: { base: source.getState().revision, ops: [{ op: 'text', target: { blockId: 'p1' }, from: 0, to: 0, insert: [{ text }] }] } });

  it('is every word on a page or nothing: a silent page, or words that were refused, stop it until it is told to go on', async () => {
    const answers = (ch, answer) => {
      const { send } = ch;
      ch.send = msg => (send(msg), msg.t === 'flush' && queueMicrotask(() => answer(msg.ask)));
    };
    const cases = [
      ['nothing is typed', () => {}, false, 'First paragraph.'],
      ['the field sends its words', (ch, typed) => {
        ch.emit({ t: 'typing', typed });
        answers(ch, ask => {
          ch.emit({ t: 'ops', batch: { batchId: 'b', origin: PERSON, ...typed } });
          ch.emit({ t: 'flushed', ask });
        });
      }, false, 'NOT the First paragraph.'],
      ['the page is gone, its words are in', async (ch, typed) => {
        ch.emit({ t: 'typing', typed });
        await ch.close();
      }, false, 'NOT the First paragraph.'],
      ['the page is silent', (ch, typed) => ch.emit({ t: 'typing', typed }), true, 'NOT the First paragraph.'],
      ['the page is silent, and only said that something is typed', ch => ch.emit({ t: 'typing' }), true, 'First paragraph.'],
      ['the page holds them back', (ch, typed) => {
        ch.emit({ t: 'typing', typed });
        answers(ch, ask => ch.emit({ t: 'flushed', ask, isHeld: true }));
      }, true, 'NOT the First paragraph.'],
      ['they are refused as it saves', (ch, typed) => {
        ch.emit({ t: 'typing', typed });
        answers(ch, ask => {
          ch.emit({ t: 'ops', batch: { batchId: 'b', origin: PERSON, ...typed, ops: [{ ...typed.ops[0], target: { blockId: 'p2' } }] } });
          ch.emit({ t: 'flushed', ask });
        });
      }, true, 'First paragraph.'],
    ];
    for (const [action, ask] of [
      ['a save', (source, options) => source.save(options)],
      ['a copy', (source, options) => source.saveAs(options)],
      ['the answer to a conflict', (source, options) => settleConflict(source, 'mine', options)],
    ]) for (const [what, prepare, isStopped, inFile] of cases) {
      const written = [];
      const theirs = { status: 'conflict', remoteVersion: 'v9', remoteDoc: createDocument({ blocks: [paragraph('Theirs.')] }) };
      const source = createJinshuSource({
        key: 'w3',
        defaultDoc: lesson(),
        beforeApply: op => (op.op === 'text' && op.target.blockId === 'p2' ? { accept: false, message: 'Locked' } : { accept: true }),
        save: async ({ doc, baseVersion }) => (action.includes('conflict') && baseVersion !== 'v9' ? theirs : (written.push(plainText(doc.blocks[1].runs)), { status: 'saved', version: 'v10' })),
        saveAs: async ({ doc }) => (written.push(plainText(doc.blocks[1].runs)), { status: 'saved' }),
      });
      if (action.includes('conflict')) await source.save();
      const ch = fakeChannel();
      serveOn(source, { doc: 'w3', role: 'editor' }, ch);
      await prepare(ch, typing(source, 'NOT the ').typed);
      const res = await ask(source, {});
      const about = `${action}, ${what}`;
      assert.deepEqual([res.reason, written], isStopped ? ['unfinished-text', []] : [undefined, [inFile]], about);
      if (!isStopped) continue;
      assert.ok(ch.sent.some(m => m.t === 'refused'), `${about}: the page is told`);
      assert.deepEqual([(await ask(source, { skipUnfinishedText: true })).reason, written], [undefined, [inFile]], `${about}, told to go on`);
    }
  });

  it('has the words of a field that does not answer in time once it is told to go on; the field then sends them once', async () => {
    const saved = [];
    const source = createJinshuSource({ key: 'w3', defaultDoc: lesson(), save: async ({ doc }) => (saved.push(plainText(doc.blocks[1].runs)), { status: 'saved', version: 'v2' }) });
    const ch = fakeChannel();
    serveOn(source, { doc: 'w3', role: 'editor' }, ch);
    const { typed } = typing(source, 'NOT the ');
    ch.emit({ t: 'typing', typed });
    assert.equal((await source.save({ skipUnfinishedText: true })).status, 'saved');
    assert.deepEqual(saved, ['NOT the First paragraph.']);
    assert.equal(source.getState().unsaved, 'in-memory', 'the document has them only once the field sends them');
    ch.emit({ t: 'ops', batch: { batchId: 'b', origin: PERSON, base: typed.base, ops: typed.ops } });
    assert.deepEqual([plainText(source.getState().doc.blocks[1].runs), source.getState().saveStatus, source.getState().unsaved], ['NOT the First paragraph.', 'saved', 'none']);
  });

  it('is no save while two windows typed in one place, one of them silent: neither text is given up', async () => {
    const saved = [];
    const source = createJinshuSource({ key: 'w3', defaultDoc: lesson(), save: async ({ text }) => (saved.push(text), { status: 'saved', version: 'v2' }) });
    for (const words of ['One ', 'Two ']) {
      const ch = fakeChannel();
      serveOn(source, { doc: 'w3', role: 'editor' }, ch);
      const { typed } = typing(source, words);
      ch.emit({ t: 'typing', typed: { ...typed, ops: [{ ...typed.ops[0], to: 5 }] } });
    }
    assert.deepEqual([await source.save(), saved], [{ status: 'refused', reason: 'unfinished-text' }, []]);
  });

  it('is told to who leaves only with what came while it was under way', async () => {
    const [saved, gates] = [[], []];
    const source = createJinshuSource({ key: 'w3', defaultDoc: lesson(), save: async ({ doc }) => {
      saved.push(plainText(doc.blocks[1].runs));
      await new Promise(resolve => gates.push(resolve));
      return { status: 'saved', version: `v${saved.length + 1}` };
    } });
    const ch = fakeChannel();
    serveOn(source, { doc: 'w3', role: 'editor' }, ch);
    const edit = (find, replace) => applyBatch(source, { batchId: replace, origin: PERSON, base: source.getState().revision, ops: [{ op: 'edit', id: 'p1', find, replace }] });
    edit('First', 'One');
    ch.emit({ t: 'save', action: 'save', requestId: 'leave' });
    await wait(0);
    edit('One', 'NOT One');
    gates.shift()();
    await wait(400);
    assert.equal(ch.sent.find(m => m.t === 'save-result'), undefined);
    gates.shift()();
    await wait(0);
    assert.deepEqual([ch.sent.find(m => m.t === 'save-result').ok, saved.at(-1)], [true, 'NOT One paragraph.']);
  });
});

describe('what is unsaved, and what was given up, over runs', () => {
  /** A stored lesson and a device, which every `open` starts a run on; `file` is the first paragraph as stored. */
  const shop = (more = {}) => {
    const [it, device] = [{ doc: lesson(), version: 1, writes: [] }, new Map()];
    const storage = { get: async k => structuredClone(device.get(k)), set: async (k, v) => void device.set(k, structuredClone(v)), delete: async k => void device.delete(k) };
    const options = {
      storage,
      load: async () => ({ doc: it.doc, version: String(it.version) }),
      save: async ({ doc }) => {
        it.doc = doc;
        it.writes.push(first(doc));
        return { status: 'saved', version: String(++it.version) };
      },
      ...more,
    };
    it.open = async (own = {}) => {
      const source = await createJinshuSources(() => ({ ...options, ...own })).open('w3');
      await wait(10);
      return source;
    };
    return it;
  };
  const first = doc => plainText(findBlockById(doc, 'p1').runs);
  const said = source => first(source.getState().doc);
  const put = (source, text) => source.apply([{ op: 'text', target: { blockId: 'p1' }, from: 0, to: 0, insert: [{ text }] }], { by: 'person' });
  const typed = (source, text) => ({ t: 'typing', typed: { base: source.getState().revision, ops: [{ op: 'text', target: { blockId: 'p1' }, from: 0, to: 0, insert: [{ text }] }] } });
  const pageOn = source => {
    const page = fakeChannel();
    serveOn(source, { doc: 'w3', role: 'editor' }, page);
    return page;
  };
  /** The page's Markdown with `text` in front of the first paragraph; the same again takes it back. */
  const markdownOn = page => {
    page.emit({ t: 'source', action: 'open' });
    const { session, sections } = page.sent.findLast(m => m.answer === 'open');
    return text => page.emit({ t: 'source', action: 'write', session, sections: sections.filter(s => s.text.includes('First')).map(s => ({ ...s, text: s.text.replace('First', `${text}First`) })) });
  };

  it('words in a field or in Markdown are unsaved from the first letter on, also without a device, and no more once taken back', () => {
    for (const [where, type, takeBack] of [
      ['a field', (page, source) => page.emit(typed(source, 'NOT ')), page => page.emit({ t: 'flushed' })],
      ['a field that did not say what', page => page.emit({ t: 'typing' }), page => page.emit({ t: 'flushed' })],
      ['Markdown', page => (page.write = markdownOn(page))('NOT '), page => page.write('')],
    ]) {
      const source = createJinshuSource({ key: 'w3', defaultDoc: lesson(), save: async () => ({ status: 'saved', version: '2' }) });
      const page = pageOn(source);
      let told;
      source.subscribe(state => (told = [state.saveStatus, state.unsaved]));
      type(page, source);
      assert.deepEqual(told, ['dirty', 'in-memory'], where);
      takeBack(page);
      assert.deepEqual(told, ['saved', 'none'], `${where}, taken back`);
    }
  });

  it('a save that ends before the device has the same text is told as safe once it has', async () => {
    const device = new Map();
    let [written, isSlow] = [undefined, false];
    const storage = {
      get: async k => structuredClone(device.get(k)),
      set: async (k, v) => {
        if (isSlow) await new Promise(resolve => (written = resolve));
        device.set(k, structuredClone(v));
      },
      delete: async k => (isSlow ? new Promise(() => {}) : void device.delete(k)),
    };
    const source = await shop({ storage }).open();
    put(source, 'Old ');
    await wait(1000);
    isSlow = true;
    put(source, 'New ');
    await wait(1000);
    let told;
    source.subscribe(state => (told = state.unsaved));
    assert.equal((await source.save()).status, 'saved');
    assert.equal(told, 'in-memory', 'a restart would open the old draft');
    written();
    await wait(10);
    assert.deepEqual([told, source.getState().unsaved], ['none', 'none']);
  });

  it('a save that waited its turn meets what the one before it met, and writes nothing', async () => {
    const newer = { doc: { version: 2, blocks: [{ type: 'paragraph', id: 'p', runs: [] }] }, version: '9' };
    for (const [answer, options, text] of [
      [{ status: 'missing', reason: 'not-found' }, {}, 'NOT '],
      [{ status: 'conflict' }, {}, 'NOT '],
      [{ status: 'refused', reason: 'read-only' }, { load: async () => newer }, ''],
    ]) {
      const source = await shop({ save: async () => answer, ...options }).open();
      if (text) put(source, text);
      const both = await Promise.all([source.save(), source.save()]);
      assert.deepEqual(both.map(res => res.status), [answer.status, answer.status]);
    }
  });

  it('while a conflict waits nothing is written, and it stays the same question', async () => {
    let asked = 0;
    const source = await shop({ save: async () => (asked++, { status: 'conflict', remoteDoc: createDocument({ blocks: [paragraph('Theirs.')] }), remoteVersion: '9' }) }).open();
    put(source, 'NOT ');
    await source.save();
    const { id } = conflictOf(source);
    put(source, 'Still ');
    await Promise.all([source.save(), source.save({ skipUnfinishedText: true })]);
    assert.deepEqual([conflictOf(source).id, asked], [id, 1]);
  });

  it('a save by itself never writes typed words the rules refuse, and does not call them saved', async () => {
    const it = shop({ saveMode: 'auto', beforeApply: op => (op.op === 'text' ? { accept: false, message: 'Locked' } : { accept: true }) });
    const source = await it.open();
    pageOn(source).emit(typed(source, 'private '));
    source.apply([{ op: 'edit', id: 'p2', find: 'Second', replace: 'Next' }], { by: 'app' });
    await wait(10_000);
    assert.deepEqual([it.writes, source.getState().unsaved === 'none'], [['First paragraph.'], false]);
  });

  it('a newer stored version is a conflict with words still in a field, not loaded over them', async () => {
    const it = shop();
    const source = await it.open();
    pageOn(source).emit(typed(source, 'NOT '));
    [it.doc, it.version] = [createDocument({ blocks: [paragraph('Theirs.', { id: 'p1' })] }), 5];
    assert.equal((await source.refresh()).status, 'conflict');
    assert.equal(said(source), 'First paragraph.');
  });

  it('words saved while their page is silent are no draft to ask about in the next run', async () => {
    const it = shop();
    const source = await it.open();
    pageOn(source).emit(typed(source, 'NOT '));
    await wait(600);
    assert.equal((await source.save({ skipUnfinishedText: true })).status, 'saved');
    await wait(500);
    const next = await it.open();
    assert.deepEqual([said(next), restoredOf(next)], ['NOT First paragraph.', undefined]);
  });

  it('neither an agent that is stopped nor a copy approves a restored draft', async () => {
    for (const [what, act] of [
      ['an agent is stopped', async source => {
        source.agent({ id: 'helper' }).activity('reading');
        source.stopAgent('helper');
      }],
      ['a copy that takes its unfinished Markdown in', async source => assert.equal((await source.saveAs()).status, 'saved')],
    ]) {
      const it = shop({ saveAs: async () => ({ status: 'saved' }) });
      const left = await it.open();
      put(left, 'NOT ');
      markdownOn(pageOn(left))('Half ');
      await wait(600);
      const next = await it.open({ saveMode: 'auto' });
      assert.ok(restoredOf(next));
      await act(next);
      await wait(10_000);
      assert.deepEqual([it.writes, Boolean(restoredOf(next))], [[], true], `${what}: the person has not answered`);
    }
  });

  it('a save that failed is no failure any more once the words it was for are taken back', async () => {
    const source = await shop({ saveMode: 'auto', save: async () => ({ status: 'failed', error: 'offline' }) }).open();
    const page = pageOn(source);
    page.emit(typed(source, 'NOT '));
    await wait(6_000);
    assert.equal(source.getState().saveStatus, 'failed');
    page.emit({ t: 'flushed' });
    await wait(30_000);
    assert.deepEqual([source.getState().saveStatus, source.getState().unsaved], ['saved', 'none']);
  });

  it('what replaces the whole is a step of its own: undo takes back what was typed after it, then the replacement, with the Markdown a discard took', async () => {
    for (const [how, replace] of [
      ['back to the stored document', async (it, source) => source.answerRestoredDraft(restoredOf(source).id, 'discard')],
      ['loaded over it', async (it, source) => source.refresh({ discardEdits: true })],
      ['their version', async (it, source) => {
        [it.doc, it.version] = [createDocument({ blocks: [paragraph('First paragraph.', { id: 'p1' }), paragraph('Theirs.', { id: 'p9' })] }), 7];
        await source.refresh();
        return settleConflict(source, 'theirs');
      }],
    ]) {
      const it = shop();
      const left = await it.open();
      put(left, 'Draft: ');
      const writer = pageOn(left);
      markdownOn(writer)('Half ');
      await wait(600);
      const source = await it.open();
      const page = pageOn(source);
      assert.equal(page.sent.findLast(m => m.t === 'source')?.unfinished, true, how);
      const res = await replace(it, source);
      assert.ok(['settled', 'reloaded'].includes(res.status), how);
      put(source, 'Quick ');
      source.undo();
      assert.equal(said(source), 'First paragraph.', how);
      source.undo();
      assert.equal(said(source), 'Draft: First paragraph.', how);
      assert.match(JSON.stringify(page.sent.findLast(m => m.answer === 'open')), /Half /, `${how}: the Markdown is there`);
    }
  });

  it('Markdown shown and not typed in follows what replaces the document', async () => {
    const it = shop();
    const left = await it.open();
    put(left, 'Draft: ');
    await wait(100);
    const source = await it.open();
    const page = pageOn(source);
    const write = markdownOn(page);
    await source.answerRestoredDraft(restoredOf(source).id, 'discard');
    const shown = page.sent.findLast(m => m.t === 'source');
    assert.match(shown.sections.map(s => s.text).join(), /^(?!.*Draft: )/s);
    // Typed before that arrived, it is a change of the text shown before: nothing of the draft comes back by itself.
    write('NOT ');
    page.emit({ t: 'source', action: 'apply', ask: 1 });
    assert.equal(page.sent.findLast(m => m.t === 'source').stopped?.reason, 'stale');
    assert.equal(said(source), 'First paragraph.');
  });

  it('a restored draft is no question once its unfinished Markdown is given up and nothing else of it is unsaved', async () => {
    const it = shop();
    const cut = fakeChannel();
    serveOn(await it.open(), { doc: 'w3', role: 'editor' }, cut);
    cut.emit({ t: 'source', action: 'open' });
    const { session, sections } = cut.sent.findLast(m => m.t === 'source');
    cut.emit({ t: 'source', action: 'write', session, sections: [{ ...sections[0], text: `${sections[0].text}\n~~~\nhalf` }] });
    await wait(1000);
    const next = await it.open();
    assert.ok(restoredOf(next));
    const page = fakeChannel();
    serveOn(next, { doc: 'w3', role: 'editor' }, page);
    page.emit({ t: 'source', action: 'open' });
    page.emit({ t: 'source', action: 'close' });
    await wait(10);
    assert.deepEqual([next.getState().waiting, next.getState().unsaved], [[], 'none']);
  });

  it('typing that goes on with the last step joins it; with any other it is a step of its own', async () => {
    const at = (blockId, text) => ({ op: 'text', target: { blockId }, from: 0, to: 0, insert: [{ text }] });
    const goesOn = { goesOn: 'b1' };
    for (const [what, between, second, left] of [
      ['typing on', () => {}, [[at('p1', 'B')], goesOn], 'First paragraph.'],
      ['a step of its own', () => {}, [[at('p1', 'B')]], 'AFirst paragraph.'],
      ['another window wrote between', send => send([[at('p2', 'C')]], 3), [[at('p1', 'B')], goesOn], 'AFirst paragraph.'],
    ]) {
      const source = createJinshuSource({ key: 'w3', defaultDoc: lesson() });
      const page = fakeChannel();
      serveOn(source, { role: 'editor' }, page);
      const send = ([ops, more], i) => page.emit({ t: 'ops', batch: { batchId: `b${i}`, origin: PERSON, base: source.getState().revision, ops }, ...more });
      send([[at('p1', 'A')]], 1);
      between(send);
      send(second, 2);
      const both = source.getState().doc;
      const text = () => plainText(findBlockById(source.getState().doc, 'p1').runs);
      page.emit({ t: 'history', action: 'undo' });
      assert.equal(text(), left, what);
      page.emit({ t: 'history', action: 'redo' });
      assert.deepEqual(source.getState().doc, both, `${what}, undone and redone`);
    }
  });
});

describe('focus belongs to each editor', () => {
  const AGENT = { kind: 'agent', id: 'codex' };
  const agentOp = (source, id) => applyBatch(source, { batchId: `a${id}${source.getState().revision}`, origin: AGENT, base: source.getState().revision, ops: [{ op: 'edit', id, find: 'paragraph', replace: 'para' }] });

  it("one editor blurring keeps another's focus, and a closed editor's focus goes", async () => {
    const source = createJinshuSource({ key: 'w3', defaultDoc: lesson() });
    const one = fakeChannel();
    const two = fakeChannel();
    serveOn(source, { role: 'editor' }, one);
    serveOn(source, { role: 'editor' }, two);
    one.emit({ t: 'focus', blockIds: ['p1'] });
    two.emit({ t: 'focus', blockIds: ['p2'] });
    two.emit({ t: 'focus', blockIds: [] });
    assert.deepEqual(source.getState().focusIds, ['p1']);
    assert.ok(agentOp(source, 'p1').suggestionId, 'still downgraded on the focused block');
    const joined = agentAs(source, AGENT).apply([{ op: 'merge', id: 'p2' }], { base: source.getState().revision, mode: 'direct' });
    assert.ok(joined.suggestionId, 'and so is text that would join it');
    await one.close();
    assert.deepEqual(source.getState().focusIds, []);
    assert.equal(agentOp(source, 'p1').suggestionId, undefined);
  });
});

describe('a draft edited back to what was saved is clean', () => {
  it('undo to the saved content clears dirty; redo makes it dirty again', () => {
    const source = createJinshuSource({ key: 'w3', defaultDoc: lesson() });
    applyBatch(source, { batchId: 'e', origin: PERSON, base: source.getState().revision, ops: [{ op: 'text', target: { blockId: 'p1' }, from: 0, to: 5, insert: [{ text: 'Only' }] }] });
    assert.notEqual(source.getState().saveStatus, 'saved');
    source.undo();
    assert.equal(source.getState().saveStatus, 'saved');
    assert.equal(source.getState().saveStatus, 'saved');
    source.redo();
    assert.notEqual(source.getState().saveStatus, 'saved');
  });

  it('retyping the saved text by hand is clean too', () => {
    const source = createJinshuSource({ key: 'w3', defaultDoc: lesson() });
    applyBatch(source, { batchId: 'a', origin: PERSON, base: source.getState().revision, ops: [{ op: 'text', target: { blockId: 'p1' }, from: 0, to: 5, insert: [{ text: 'Only' }] }] });
    applyBatch(source, { batchId: 'b', origin: PERSON, base: source.getState().revision, ops: [{ op: 'text', target: { blockId: 'p1' }, from: 0, to: 4, insert: [{ text: 'First' }] }] });
    assert.equal(source.getState().saveStatus, 'saved');
  });
});

describe('concurrent edits: rewrite, undo, redo and nesting see each other', () => {
  const AGENT = { kind: 'agent', id: 'bot' };
  let n = 0;
  const batch = (origin, base, ops, mode) => ({ batchId: `cc${++n}`, origin, base, ops, mode });
  const two = (a = 'Hello world', b = 'x') => createDocument({ blocks: [paragraph(a, { id: 'p' }), paragraph(b, { id: 'q' })] });
  const text = (source, id) => {
    let found;
    const walk = blocks => blocks.forEach(b => {
      if (b.id === id) found = b.runs;
      if (b.items) b.items.forEach(i => { if (i.id === id) found = i.runs; });
      if (b.blocks) walk(b.blocks);
    });
    walk(source.getState().doc.blocks);
    return plainText(found);
  };

  it('a move or an insert is refused once the place it goes to, or a heading over it, changed: it would go under another heading than was read; one that waits is outdated while it would', () => {
    const doc = createDocument({ blocks: [heading(1, 'Public', { id: 'a' }), paragraph('Summary', { id: 'intro' }), heading(1, 'Private', { id: 'b' }), heading(2, 'Pay', { id: 'c' }), paragraph('Notes', { id: 'place' }), quote([paragraph('In', { id: 'in' })], { id: 'q' }), paragraph('Salary', { id: 'salary' })] });
    const beside = { after: 'place' };
    for (const [what, change, to, isRefused = true] of [
      ['the place moved', { op: 'move', id: 'place', to: { before: 'b' } }, beside],
      ['a heading came over it', { op: 'insert', at: { before: 'c' }, blocks: [heading(1, 'Open', { id: 'n' })] }, beside],
      ['the heading over it was renamed', { op: 'edit', id: 'c', find: 'Pay', replace: 'Prices' }, beside, 'at once'],
      ['the one over that was', { op: 'edit', id: 'b', find: 'Private', replace: 'Open' }, { before: 'in' }, 'at once'],
      ['the last part is another', { op: 'insert', at: { end: 'doc' }, blocks: [heading(1, 'Open', { id: 'n' })] }, { end: 'doc' }],
      ['another part changed', { op: 'edit', id: 'a', find: 'Public', replace: 'Open' }, beside, false],
    ]) for (const who of ['agent', 'another window', 'an insert of an agent', 'a move that waits', 'an insert that waits']) {
      const source = createJinshuSource({ key: 'w3', defaultDoc: doc });
      const base = source.getState().revision;
      const ch = fakeChannel();
      serveOn(source, { role: 'editor' }, ch);
      const ops = who.includes('insert') ? [{ op: 'insert', at: to, blocks: [paragraph('Bonus')] }] : [{ op: 'move', id: 'salary', to }];
      const id = who.endsWith('waits') ? agentAs(source, AGENT).apply(ops, { base, mode: 'suggest' }).suggestionId : undefined;
      applyBatch(source, batch(PERSON, source.getState().revision, [change]));
      const changed = source.getState().doc;
      if (id) {
        const { status } = suggestionsOf(source)[0];
        const answered = source.answerSuggestion(id, 'accept').status;
        assert.deepEqual([status, answered, source.getState().doc === changed], isRefused === true ? ['outdated', 'refused', true] : ['pending', 'applied', false], `${what}, ${who}`);
        if (isRefused === true) assert.deepEqual([source.undo().status, suggestionsOf(source)[0].status], ['applied', 'pending'], `${what}, taken back, ${who}`);
        continue;
      }
      const codes = who !== 'another window' ? agentAs(source, AGENT).apply(ops, { base, mode: 'direct' }).problems.map(p => p.code) : (ch.emit({ t: 'ops', batch: batch(PERSON, base, ops) }), ch.sent.filter(m => m.t === 'reject').flatMap(m => m.problems.map(p => p.code)));
      assert.deepEqual([codes, source.getState().doc === changed], isRefused ? [['CHANGED_SINCE'], true] : [[], false], `${what}, ${who}`);
    }
  });

  it('a rewrite based before a later edit is refused, even on a one-block document', () => {
    const source = createJinshuSource({ key: 'rw1', defaultDoc: createDocument({ blocks: [paragraph('Draft', { id: 'p' })] }) });
    const agentBase = source.getState().revision;
    applyBatch(source, batch(PERSON, agentBase, [{ op: 'text', target: { blockId: 'p' }, from: 5, to: 5, insert: [{ text: ' with my edits' }] }]));
    const res = applyBatch(source, batch(AGENT, agentBase, [{ op: 'rewrite', markup: '<p id="p">Agent version</p>' }]));
    assert.ok(res.problems.some(p => p.severity === 'error'));
    assert.equal(text(source, 'p'), 'Draft with my edits');
  });

  it('a rewrite touches every block it replaces: history names them, and a later edit to one is stale', () => {
    const source = createJinshuSource({ key: 'rw2', largeAgentEdits: 'direct', defaultDoc: two('One', 'Two') });
    const before = source.getState().revision;
    applyBatch(source, batch(AGENT, before, [{ op: 'rewrite', markup: '<p id="p">One!</p><p id="q">Two</p>' }]));
    assert.deepEqual([...source.getState().history.at(-1).blockIds].sort(), ['p', 'q']);
    const stale = applyBatch(source, batch(PERSON, before, [{ op: 'text', target: { blockId: 'q' }, from: 3, to: 3, insert: [{ text: '?' }] }]));
    assert.ok(stale.problems.some(p => p.severity === 'error'));
    assert.equal(text(source, 'q'), 'Two');
  });

  it('a suggested rewrite goes stale when any block changes after it', () => {
    const source = createJinshuSource({ key: 'rw3', defaultDoc: two('One', 'Two') });
    applyBatch(source, batch(AGENT, source.getState().revision, [{ op: 'rewrite', markup: '<p id="p">One!</p><p id="q">Two!</p>' }], 'suggest'));
    applyBatch(source, batch(PERSON, source.getState().revision, [{ op: 'text', target: { blockId: 'q' }, from: 3, to: 3, insert: [{ text: ' mine' }] }]));
    assert.deepEqual(suggestionsOf(source).map(s => s.status), ['outdated']);
    source.answerAllSuggestions('accept');
    assert.equal(text(source, 'q'), 'Two mine');
  });

  it('undo moves text under a pending suggestion, and the suggestion moves with it', () => {
    const source = createJinshuSource({ key: 'un1', defaultDoc: two() });
    applyBatch(source, batch(PERSON, source.getState().revision, [{ op: 'text', target: { blockId: 'p' }, from: 0, to: 0, insert: [{ text: 'Well, ' }] }]));
    applyBatch(source, batch(AGENT, source.getState().revision, [{ op: 'edit', id: 'p', find: 'world', replace: 'there' }], 'suggest'));
    source.undo();
    assert.equal(text(source, 'p'), 'Hello world');
    source.answerAllSuggestions('accept');
    assert.equal(text(source, 'p'), 'Hello there');
  });

  it('redo over a later change by someone else is refused, not replayed at old positions', () => {
    const source = createJinshuSource({ key: 'un2', defaultDoc: two() });
    applyBatch(source, batch(PERSON, source.getState().revision, [{ op: 'text', target: { blockId: 'p' }, from: 5, to: 5, insert: [{ text: ', dear' }] }]));
    source.undo();
    applyBatch(source, batch(AGENT, source.getState().revision, [{ op: 'edit', id: 'p', find: 'Hello world', replace: 'Goodbye' }]));
    const res = source.redo();
    assert.deepEqual([res.status, res.reason, res.changedBy], ['refused', 'changed-since', [AGENT]]);
    assert.equal(text(source, 'p'), 'Goodbye');
  });

  it('an edit inside a list or quote based before a change to its container is refused', () => {
    const doc = createDocument({ blocks: [
      { id: 'l', type: 'list', style: 'bullet', items: [{ id: 'li1', runs: [{ text: 'Buy milk' }] }] },
      { id: 'qt', type: 'quote', blocks: [paragraph('Quoted text', { id: 'p1' })] },
      paragraph('z', { id: 'z' }),
    ] });
    const source = createJinshuSource({ key: 'nest1', defaultDoc: doc });
    const base = source.getState().revision;
    applyBatch(source, batch(AGENT, base, [
      { op: 'replace', id: 'l', markup: '<list id="l" style="bullet"><li id="li1">Buy oat milk and bread</li></list>' },
      { op: 'replace', id: 'qt', markup: '<quote id="qt"><p id="p1">A</p></quote>' },
    ]));
    const res = applyBatch(source, batch(PERSON, base, [
      { op: 'text', target: { blockId: 'li1' }, from: 8, to: 8, insert: [{ text: '!' }] },
      { op: 'text', target: { blockId: 'p1' }, from: 11, to: 11, insert: [{ text: '!' }] },
    ]));
    assert.ok(res.problems.some(p => p.severity === 'error'));
    assert.equal(text(source, 'li1'), 'Buy oat milk and bread');
    assert.equal(text(source, 'p1'), 'A');
  });

  it('an agent edit inside a focused list or quote becomes a suggestion; a block outside the focus does not', () => {
    const doc = createDocument({ blocks: [
      { id: 'l', type: 'list', style: 'bullet', items: [{ id: 'li1', runs: [{ text: 'Buy milk' }] }, { id: 'li2', runs: [{ text: 'x' }] }] },
      { id: 'qt', type: 'quote', blocks: [paragraph('Quoted', { id: 'p1' })] },
      paragraph('Plain', { id: 'p' }),
    ] });
    const source = createJinshuSource({ key: 'nest2', defaultDoc: doc });
    internals(source).setFocus(['l', 'qt']);
    const edit = (id, find) => applyBatch(source, batch(AGENT, source.getState().revision, [{ op: 'edit', id, find, replace: 'CHANGED' }]));
    assert.ok(edit('li1', 'milk').suggestionId);
    assert.ok(edit('p1', 'Quoted').suggestionId);
    assert.equal(edit('p', 'Plain').suggestionId, undefined);
    assert.equal(text(source, 'p'), 'CHANGED');
  });

  it("an editor's own undo is its own change: its next edit based before it is not stale", () => {
    const source = createJinshuSource({ key: 'w3', defaultDoc: two('One', 'Two') });
    const editor = fakeChannel();
    serveOn(source, { doc: 'w3', role: 'editor' }, editor);
    const opened = source.getState().revision;
    editor.emit({ t: 'ops', batch: batch(PERSON, opened, [{ op: 'text', target: { blockId: 'q' }, from: 3, to: 3, insert: [{ text: '!' }] }]) });
    editor.emit({ t: 'history', action: 'undo' });
    assert.equal(text(source, 'q'), 'Two');
    editor.emit({ t: 'ops', batch: batch(PERSON, opened, [{ op: 'text', target: { blockId: 'q' }, from: 0, to: 3, insert: [{ text: 'Three' }] }]) });
    assert.equal(text(source, 'q'), 'Three');
    // Another editor still sees the undo as a change it has not read.
    const stale = applyBatch(source, batch(PERSON, opened, [{ op: 'text', target: { blockId: 'q' }, from: 0, to: 0, insert: [{ text: 'y' }] }]));
    assert.ok(stale.problems.some(p => p.severity === 'error'));
  });

  it('undo of an earlier step leaves what came after in its place, where the two do not meet', () => {
    const shown = source => source.getState().doc.blocks.map(b => b.runs.map(run => (run.bold ? `[${run.text}]` : run.text)).join(''));
    const cases = {
      'words in front': [[{ op: 'text', target: { blockId: 'p' }, from: 0, to: 0, insert: [{ text: 'Oh: ' }] }], ['Oh: The quick fox', 'z']],
      'a mark behind': [[{ op: 'mark', target: { blockId: 'p' }, from: 21, to: 24, add: { bold: true } }], ['The quick [fox]', 'z']],
      'words behind, sent with the whole text as a field does': [[{ op: 'text', target: { blockId: 'p' }, from: 0, to: 24, insert: [{ text: 'The very quick brown fox runs' }] }], ['The quick fox runs', 'z']],
      'the whole text written again': [[{ op: 'replace', id: 'p', markup: '<p>The very quick brown fox runs</p>' }], ['The quick fox runs', 'z']],
      'a block cut in two': [[{ op: 'split', id: 'p', at: 21, newId: 'p2' }], ['The quick ', 'fox', 'z']],
      'another kind of block': [[{ op: 'set-type', id: 'p', type: 'heading', level: 2 }], ['The quick fox', 'z']],
      'a new block after it, and one gone': [[{ op: 'insert', at: { after: 'p' }, markup: '<p>new</p>' }, { op: 'delete', id: 'q' }], ['The quick fox', 'new']],
    };
    for (const [name, [ops, left]] of Object.entries(cases)) {
      const source = createJinshuSource({ key: `so1-${name}`, defaultDoc: two('The quick fox', 'z') });
      const { batchId } = applyBatch(source, batch(AGENT, source.getState().revision, [{ op: 'edit', id: 'p', find: 'quick', replace: 'very quick brown' }]));
      applyBatch(source, batch(PERSON, source.getState().revision, ops));
      const before = source.getState().doc;
      assert.deepEqual(source.undo(batchId).problems, [], name);
      assert.deepEqual(shown(source), left, name);
      assert.deepEqual(source.redo().problems, [], name);
      assert.deepEqual(source.getState().doc, before, name);
    }
  });

  it('forced, an undo or redo gives up what someone wrote over its words, and only that, until it is taken back', () => {
    const source = createJinshuSource({ key: 'so2', defaultDoc: two('The quick fox', 'z') });
    const edit = (origin, find, replace) => applyBatch(source, batch(origin, source.getState().revision, [{ op: 'edit', id: 'p', find, replace }])).batchId;
    const texts = () => [text(source, 'p'), text(source, 'q')];
    const undone = () => source.getState().history.filter(h => h.undone).map(h => h.batchId);
    const first = edit(AGENT, 'quick', 'very quick brown');
    const over = edit(PERSON, 'quick brown', 'slow');
    applyBatch(source, batch(PERSON, source.getState().revision, [{ op: 'edit', id: 'p', find: 'fox', replace: 'cat' }, { op: 'edit', id: 'q', find: 'z', replace: 'zz' }]));
    assert.deepEqual(source.undo(first).changedBy, [PERSON]);
    assert.deepEqual(texts(), ['The very slow cat', 'zz']);
    assert.deepEqual(source.undo(first, { includeLaterEdits: true }).problems, []);
    assert.deepEqual(texts(), ['The quick cat', 'zz']);
    assert.deepEqual(undone(), [first, over]);
    assert.deepEqual(source.redo().problems, []);
    assert.deepEqual(texts(), ['The very slow cat', 'zz']);
    assert.deepEqual(undone(), []);

    // The same the other way: written over while the step was undone.
    source.undo(first, { includeLaterEdits: true });
    const since = edit(AGENT, 'quick', 'lazy');
    assert.deepEqual(source.redo().changedBy, [AGENT]);
    assert.deepEqual(source.redo({ includeLaterEdits: true }).problems, []);
    assert.deepEqual(texts(), ['The very slow cat', 'zz']);
    assert.deepEqual(undone(), [since]);
    assert.deepEqual(source.undo(first, { includeLaterEdits: true }).problems, []);
    assert.deepEqual(texts(), ['The lazy cat', 'zz']);
  });

  it('a read since a revision older than the kept history still shows every block changed since', () => {
    const source = createJinshuSource({ key: 'since', defaultDoc: createDocument({ blocks: [paragraph('Early', { id: 'p' }), paragraph('', { id: 'q' }), paragraph('', { id: 'r' })] }) });
    const since = source.getState().revision;
    applyBatch(source, batch(PERSON, since, [{ op: 'text', target: { blockId: 'p' }, from: 5, to: 5, insert: [{ text: '!' }] }]));
    for (let i = 0; i < 220; i++) {
      const id = i % 2 ? 'q' : 'r';
      const at = Math.floor(i / 2);
      applyBatch(source, batch(PERSON, source.getState().revision, [{ op: 'text', target: { blockId: id }, from: at, to: at, insert: [{ text: 'a' }] }]));
    }
    assert.ok(!source.getState().history.some(h => h.blockIds.includes('p')), 'the first batch left the history');
    assert.match(agentAs(source, { kind: 'agent', id: 'reader' }).read({ since }).markup, /Early!/);
  });

  it('history keeps the latest batches only, and undo still works after the cap', () => {
    const source = createJinshuSource({ key: 'cap', defaultDoc: two('', '') });
    // Alternating blocks keeps typing from coalescing into one batch.
    for (let i = 0; i < 260; i++) {
      const id = i % 2 ? 'q' : 'p';
      const at = Math.floor(i / 2);
      applyBatch(source, batch(PERSON, source.getState().revision, [{ op: 'text', target: { blockId: id }, from: at, to: at, insert: [{ text: 'a' }] }]));
    }
    let undone = 0;
    while (source.getState().canUndo && undone < 400) {
      source.undo();
      undone++;
    }
    assert.ok(undone >= 100 && undone < 260, `undid ${undone}`);
    assert.equal(text(source, 'p').length + text(source, 'q').length, 260 - undone);
  });
});

describe('calls from plain JavaScript', () => {
  const agent = { kind: 'agent', id: 'helper', label: 'Helper' };
  const open = () => createJinshuSource({ key: 'w3', defaultDoc: lesson() });

  it('a call with a missing or wrong argument throws and changes nothing: it never means more than was asked for', async () => {
    const source = open();
    const helper = source.agent({ id: 'helper' });
    const now = () => source.getState().revision;
    applyBatch(source, { batchId: 'mine', origin: PERSON, base: now(), ops: [{ op: 'edit', id: 'p1', find: 'First', replace: 'Mine' }] });
    applyBatch(source, { batchId: 'theirs', origin: agent, base: now(), ops: [{ op: 'edit', id: 'p1', find: 'Mine', replace: 'Theirs' }] });
    const { suggestionId } = helper.apply([{ op: 'delete', id: 'p1' }, { op: 'insert', at: { end: 'doc' }, markup: '<p>New</p>' }], { base: now() });
    const [before, waiting] = [source.getState().doc, source.getState().waiting];
    for (const [call, says] of [
      [() => source.undo(undefined), /`undo` was given nothing where an id belongs/],
      [() => source.undo(undefined, { includeLaterEdits: true }), /`undo\(\)` for the last step/],
      [() => source.undo({ batchId: 'mine' }), /an object where an id/],
      [() => source.undo('mine', true), /\{ includeLaterEdits: true \} or nothing, not a boolean/],
      [() => source.undo('mine', { force: true }), /no option "force"/],
      [() => source.redo({ includeLaterEdits: 1 }), /true or false, not a number/],
      [() => helper.undo(undefined), /your latest work/],
      [() => source.answerAllSuggestions(), /'accept' or 'reject' and nothing else/],
      [() => source.answerAllSuggestions('accept', suggestionId), /answerSuggestion\(id, answer\)/],
      [() => source.answerSuggestion(undefined, 'accept'), /`answerSuggestion` takes the `id`/],
      [() => source.answerSuggestion(suggestionId), /'accept' or 'reject'/],
      [() => source.answerSuggestion(suggestionId, 'approve'), /'accept' or 'reject'/],
      [() => source.answerSuggestion(suggestionId, 'accept', undefined), /Leave the options out/],
      [() => source.answerSuggestion(suggestionId, 'accept', [0]), /\{ only: \[change\.id\] \}/],
      [() => source.answerSuggestion(suggestionId, 'accept', { only: undefined }), /by their `id`/],
      [() => source.answerSuggestion(suggestionId, 'accept', { ops: [0] }), /no option "ops"/],
      [() => source.apply([{ op: 'delete', id: 'p1' }], { base: undefined }), /`base` is the `revision`/],
      [() => source.apply({ op: 'delete', id: 'p1' }), /`apply` takes a list of ops/],
      [() => helper.apply([], { mode: 'propose' }), /'suggest' or 'direct', not "propose"/],
      [() => helper.apply([], { force: true }), /no option "force"/],
      [() => helper.stream({ at: 'end' }), /`at` of `agent\.stream` is .*\{ end: 'doc' \}, not "end"/],
      [() => helper.stream({ at: { end: 'doc' }, mode: 'propose' }), /agent\.stream/],
      [() => helper.read({ sinse: 1 }), /no option "sinse"/],
      [() => source.stopAgent(undefined), /`stopAgent` was given nothing/],
    ]) assert.throws(call, says);
    for (const [call, says] of [
      [() => source.save({ force: true }), /no option "force"/],
      [() => source.saveAs({ skipUnfinishedText: 'yes' }), /true or false/],
      [() => source.refresh(true), /\{ discardEdits: true \} or nothing/],
      [() => source.answerConflict(undefined, 'mine'), /`answerConflict` takes the `id`/],
      [() => source.answerAsideDraft('x', 'insert'), /'save-as' or 'discard'/],
      [() => helper.waitForReview(undefined), /`suggestionId` that/],
      [() => helper.waitForReview('nobody'), /nobody here knows a suggestion "nobody"/],
      [() => helper.waitForChange(undefined), /the `revision` that was read last/],
    ]) await assert.rejects(call, says);
    assert.deepEqual([source.getState().doc, source.getState().waiting], [before, waiting]);
    assert.deepEqual(source.answerSuggestion(suggestionId, 'accept', { only: [suggestionsOf(source)[0].changes[1].id] }).problems, []);
    assert.equal(opsOf(suggestionsOf(source)[0]).length, 1);
    assert.deepEqual([source.undo('mine').reason, source.undo('theirs').status], ['changed-since', 'applied']);
  });

  it('an agent suggests unless it says `direct`', () => {
    const source = open();
    const helper = agentAs(source, agent);
    const ops = [{ op: 'edit', id: 'p1', find: 'First', replace: 'Agent' }];
    assert.ok(helper.apply(ops, { base: source.getState().revision }).suggestionId);
    assert.equal(source.getState().history.length, 0);
    helper.read();
    const stream = helper.stream({ at: { end: 'doc' } });
    stream.push('<p>Streamed</p>');
    assert.equal(plainText(opsOf((stream.finish(), suggestionsOf(source).at(-1)))[0].blocks[0].runs), 'Streamed');
    assert.equal(source.getState().history.length, 0);
    source.answerAllSuggestions('reject');
    assert.equal(helper.apply(ops, { base: source.getState().revision, mode: 'direct' }).suggestionId, undefined);
  });

  it('without a `save` nothing is ever saved: the edit stays, on the device too, and an agent is told', async () => {
    const it = new Map();
    const storage = { get: async key => it.get(key), set: async (key, value) => void it.set(key, value), delete: async key => void it.delete(key) };
    const source = createJinshuSource({ key: 'w3', defaultDoc: lesson(), storage, agentSave: 'allow' });
    agentAs(source, agent).apply([{ op: 'edit', id: 'p1', find: 'First', replace: 'Agent' }], { base: source.getState().revision, mode: 'direct' });
    await wait(5);
    assert.deepEqual(await source.save(), { status: 'refused', reason: 'not-supported' });
    assert.equal(source.getState().saveStatus, 'dirty');
    const { status, reason, message } = await agentAs(source, agent).requestSave();
    assert.deepEqual([status, reason, /no `save`/.test(message)], ['refused', 'not-supported', true]);
    await wait(5);
    assert.ok(it.has('jinshu:draft:w3'), 'the draft is still kept');
    assert.throws(() => createJinshuSource({ key: 'w3', saveMode: 'auto' }), /needs a `save`/);
  });

  it('a stream that is not markup, or has words around it, says so and what to do; the blocks in it go in', () => {
    const cases = [
      ['## Result\n\nHere is **the plan**:\n\n- first\n', /^Expected Jinshu Markup.*markdownToBlocks/, []],
      ['', null, []],
      ['Sure, here it is.\n<h2>Plan</h2><p>Go.</p>\nLet me know!', /"Sure, here it is\. Let me know!" were left out/, ['Plan', 'Go.']],
      ['```xml\n<doc>\n<p>Fenced</p>\n</doc>\n```', null, ['Fenced']],
      ['<p>a</p><ul><li>x</li></ul>', /<ul>.*<list style="bullet">/, ['a']],
      ['<list>Bare words</list>', /"Bare words".*<li>/, null],
    ];
    for (const [answer, says, blocks] of cases) {
      const source = open();
      const writer = agentAs(source, agent);
      writer.read();
      const stream = writer.stream({ at: { end: 'doc' } });
      for (let i = 0; i < answer.length; i += 7) stream.push(answer.slice(i, i + 7));
      const { problems } = stream.finish();
      // What the reader says comes first; a block left out for it may add what the document says.
      assert.ok(says ? says.test(problems[0]?.message) : problems.length === 0, `${answer}: ${problems.map(p => p.message)}`);
      if (blocks) assert.ok(problems.length < 2, answer);
      if (blocks) assert.deepEqual((suggestionsOf(source).flatMap(opsOf)[0]?.blocks ?? []).map(b => plainText(b.runs)), blocks, answer);
    }
  });

  it('a stream whose place changed while it wrote waits as a suggestion instead of going in under another heading', async () => {
    const start = (over = 'Private', next = 'Public') => createDocument({ blocks: [heading(1, over, { id: 'prv' }), paragraph('Here', { id: 'at' }), heading(1, next, { id: 'pub' }), paragraph('Other', { id: 'other' })] });
    for (const [op, status] of [
      [{ op: 'edit', id: 'other', find: 'Other', replace: 'Others' }, 'applied'],
      [{ op: 'edit', id: 'at', find: 'Here', replace: 'There' }, 'applied'],
      [{ op: 'delete', id: 'at' }, 'suggested'],
      [{ op: 'move', id: 'at', to: { end: 'doc' } }, 'suggested'],
      [{ op: 'edit', id: 'prv', find: 'Private', replace: 'Open' }, 'suggested'],
      [start('Open'), 'suggested'],
      [start('Private', 'Open'), 'applied'],
    ]) {
      let [stored, loads] = [start(), 0];
      const source = createJinshuSource({ key: 'w3', defaultDoc: start(), load: async () => ({ doc: stored, version: `v${++loads}` }) });
      await source.refresh();
      const writer = agentAs(source, agent);
      writer.read();
      const stream = writer.stream({ at: { after: 'at' }, mode: 'direct' });
      stream.push('<p>Salary</p>');
      if (op.blocks) {
        stored = op;
        await source.refresh();
      } else applyBatch(source, { batchId: 'b', origin: PERSON, base: source.getState().revision, ops: [op] });
      assert.equal(stream.finish().status, status, JSON.stringify(op));
      assert.equal(source.getState().doc.blocks.findIndex(b => b.runs && plainText(b.runs) === 'Salary'), status === 'applied' ? 2 : -1);
    }
  });
});

describe('a stream that ends early', () => {
  const AGENT = { kind: 'agent', id: 'helper' };
  const ends = {
    abort: (source, stream) => stream.abort(),
    Stop: (source, stream) => (source.stopAgent('helper'), stream.finish()),
    'cut off': (source, stream) => (stream.push('<list><li>half'), stream.finish()),
  };
  const open = options => {
    const source = createJinshuSource({ key: 'w3', defaultDoc: lesson(), ...options });
    const writer = agentAs(source, AGENT);
    writer.read();
    const stream = writer.stream({ at: { after: 'p1' }, mode: 'direct' });
    return { source, stream };
  };

  it('says which new blocks have other ids, and the agent cannot reach the old block by the id it reused', () => {
    for (const [how, end] of Object.entries(ends)) {
      const { source, stream } = open();
      stream.push('<p id="p1">New words.</p>');
      const res = end(source, stream);
      assert.deepEqual(opsOf(suggestionsOf(source).at(-1))[0].blocks.map(b => plainText(b.runs ?? [])).slice(0, 1), ['New words.'], how);
      assert.ok(res.problems.some(p => p.severity === 'warning' && /"p1" is now "/.test(p.message)), how);
      assert.deepEqual([res.status, res.reason], ['suggested', { abort: 'aborted', Stop: 'stopped', 'cut off': 'broken-off' }[how]]);
      if (how === 'Stop') continue;
      const removed = agentAs(source, AGENT).apply([{ op: 'delete', id: 'p1' }], { base: source.getState().revision, mode: 'direct' });
      assert.deepEqual([removed.problems[0].code, source.getState().doc.blocks.length], ['AMBIGUOUS_MATCH', 3], how);
      agentAs(source, AGENT).read();
      assert.deepEqual(agentAs(source, AGENT).apply([{ op: 'delete', id: 'p1' }], { base: source.getState().revision, mode: 'direct' }).problems, []);
    }
  });

  it("offers nothing the app's own policy refuses, and says why", () => {
    for (const [how, end] of Object.entries(ends)) {
      const { source, stream } = open({ beforeApply: op => (op.op === 'insert' ? { accept: false, message: 'No new blocks.' } : { accept: true }) });
      stream.push('<p>New words.</p>');
      const res = end(source, stream);
      assert.deepEqual([res.suggestionId, suggestionsOf(source), res.problems.some(p => p.message === 'No new blocks.')], [undefined, [], true], how);
    }
  });

  it('reads the same wherever it is cut into pieces; an end that is cut off is no end', () => {
    const read = pieces => {
      const source = createJinshuSource({ key: 'w3', defaultDoc: lesson() });
      const writer = agentAs(source, AGENT);
      writer.read();
      const stream = writer.stream({ at: { end: 'doc' }, mode: 'direct' });
      for (const piece of pieces) stream.push(piece);
      const { problems } = stream.finish();
      return JSON.stringify([source.getState().doc.blocks.slice(3), problems.map(p => p.message), suggestionsOf(source).length > 0]);
    };
    for (const text of ['<doc title="a > b"><p id="x">Text</p></doc>', '<p id="x">a<!-- <p> > --> b</p>', '<image id="i" src="a.png" alt="x > y </p>"/><p id="x">1 < 2</p>', '<code id="c" language="ts">\r\n```\r\na > b\r\n```\r\n</code>']) {
      const whole = read([text]);
      assert.match(whole, /,\[\],false\]$/, text);
      for (let at = 1; at < text.length; at++) assert.equal(read([text.slice(0, at), text.slice(at)]), whole, `${text.slice(0, at)}|${text.slice(at)}`);
      assert.equal(read([...text]), whole, `${text}, a character at a time`);
    }
    for (const tail of ['<p>end</p', '<p>open', '<', '<!-- still', '<q>bad</q>', '<constructor>x</constructor>']) {
      const [blocks, problems] = JSON.parse(read(['<p>ok</p>', tail]));
      assert.deepEqual([blocks, problems.length > 0], [[], true], `${tail}: nothing goes in unasked`);
    }
  });

  it('keeps the blocks that are whole when another breaks the rules', () => {
    const { source, stream } = open();
    stream.push('<p>Good.</p><list></list><p>Also good.</p>');
    assert.deepEqual(opsOf((stream.abort(), suggestionsOf(source).at(-1)))[0].blocks.map(b => plainText(b.runs)), ['Good.', 'Also good.']);
  });
});

describe('a suggestion on text the person goes on editing', () => {
  const AGENT = { kind: 'agent', id: 'helper', label: 'Helper' };
  const batch = (origin, base, ops, mode) => ({ batchId: `b${Math.random()}`, origin, base, ops, ...(mode ? { mode } : {}) });
  const open = (text = 'Hello big world') => {
    const source = createJinshuSource({ key: 'sug', defaultDoc: createDocument({ blocks: [paragraph(text, { id: 'p' }), paragraph('Other text', { id: 'q' })] }) });
    applyBatch(source, batch(AGENT, source.getState().revision, [{ op: 'edit', id: 'p', find: 'big', replace: 'small' }], 'suggest'));
    return source;
  };
  const type = (source, from, to, insert) =>
    applyBatch(source, batch(PERSON, source.getState().revision, [{ op: 'text', target: { blockId: 'p' }, from, to, insert: insert ? [{ text: insert }] : [] }]));
  const text = (source, id = 'p') => plainText(findBlockById(source.getState().doc, id).runs);
  const state = source => suggestionsOf(source).map(s => s.status);

  it('stays and lands on its words after edits before, after and right beside them', () => {
    for (const [from, to, insert, result] of [
      [0, 5, 'Goodbye', 'Goodbye small world'],
      [15, 15, ' peace', 'Hello small world peace'],
      [6, 6, 'very ', 'Hello very small world'],
      [9, 9, 'ger', 'Hello smallger world'],
    ]) {
      const source = open();
      type(source, from, to, insert);
      assert.deepEqual(state(source), ['pending'], result);
      assert.deepEqual(source.answerAllSuggestions('accept').problems, []);
      assert.equal(text(source), result);
    }
  });

  it('bold elsewhere in the paragraph leaves it alone', () => {
    const source = open();
    applyBatch(source, batch(PERSON, source.getState().revision, [{ op: 'mark', target: { blockId: 'p' }, from: 0, to: 5, add: { bold: true } }]));
    source.answerAllSuggestions('accept');
    assert.equal(text(source), 'Hello small world');
    assert.equal(findBlockById(source.getState().doc, 'p').runs[0].bold, true);
  });

  it('an edit inside its words keeps it, to be rejected only', () => {
    const source = open();
    type(source, 7, 7, 'x');
    assert.deepEqual(state(source), ['outdated']);
    assert.equal(source.answerSuggestion(suggestionsOf(source)[0].id, 'accept').problems[0].code, 'CHANGED_SINCE');
    assert.equal(text(source), 'Hello bxig world');
  });

  const suggest = (source, ops) => {
    const res = applyBatch(source, batch(AGENT, source.getState().revision, ops, 'suggest'));
    assert.deepEqual(res.problems, []);
    return res.suggestionId;
  };
  const textOp = (from, to, insert, target = { blockId: 'p' }) => ({ op: 'text', target, from, to, insert: insert ? [{ text: insert }] : [] });
  const plain = blocks => createJinshuSource({ key: 'sug', defaultDoc: createDocument({ blocks }) });

  it('made with offsets, it moves the same: only touching its own words puts it out of date', () => {
    for (const ops of [[textOp(6, 9, 'small')], [textOp(6, 9, 'small'), textOp(12, 17, 'planet')], [textOp(10, 15, 'planet'), { op: 'edit', id: 'p', find: 'big', replace: 'small' }]]) {
      const source = plain([paragraph('Hello big world', { id: 'p' })]);
      suggest(source, ops);
      type(source, 0, 5, 'Hi');
      type(source, 6, 6, ' old');
      assert.deepEqual(state(source), ['pending'], JSON.stringify(ops));
      assert.deepEqual(source.answerAllSuggestions('accept').problems, []);
      assert.equal(text(source), ops.length === 1 ? 'Hi small old world' : 'Hi small old planet');
    }
  });

  it('in a callout title, a list item, a table cell and code too', () => {
    const cases = [
      [callout('tip', [paragraph('x')], { id: 'p', title: 'Hello big world' }), { blockId: 'p', field: 'title' }],
      [list('bullet', [listItem('Hello big world', { id: 'i' })], { id: 'p' }), { blockId: 'i' }],
      [table(['A'], [['Hello big world']], { id: 'p' }), null],
      [codeBlock('Hello big world', { id: 'p' }), { blockId: 'p', field: 'code' }],
    ];
    for (const [block, place] of cases) {
      const source = plain([block]);
      const target = place ?? { blockId: 'p', field: { cell: [source.getState().doc.blocks[0].rows[1].id, 0] } };
      suggest(source, [textOp(6, 9, 'small', target)]);
      applyBatch(source, batch(PERSON, source.getState().revision, [textOp(0, 5, 'Hi', target)]));
      assert.deepEqual(state(source), ['pending'], block.type);
      assert.deepEqual(source.answerAllSuggestions('accept').problems, []);
      assert.match(JSON.stringify(source.getState().doc), /Hi small world/, block.type);
    }
  });

  it('out of date, it keeps the words it was made for; undo that brings them back makes it fit again', () => {
    for (const ops of [[textOp(6, 9, 'small')], [textOp(6, 9, 'small'), { op: 'insert', at: { after: 'q' }, blocks: [paragraph('New', { id: 'n' })] }], [{ op: 'replace', id: 'p', blocks: [paragraph('All new', { id: 'p' })] }]]) {
      const source = plain([paragraph('Hello big world', { id: 'p' }), paragraph('Other text', { id: 'q' })]);
      suggest(source, ops);
      type(source, 6, 15, 'else');
      type(source, 0, 5, 'Hi');
      const [old] = suggestionsOf(source);
      assert.equal(old.status, 'outdated');
      assert.equal(plainText(findBlockById(old.madeFor, 'p').runs), 'Hello big world');
      source.undo();
      source.undo();
      const [again] = suggestionsOf(source);
      assert.equal(again.status, 'pending');
      assert.equal(again.madeFor, undefined);
      assert.deepEqual(source.answerAllSuggestions('accept').problems, []);
      assert.match(text(source), /^(Hello small world|All new)$/);
    }
  });

  it('a move, a new row or column, or a setting stays while the words it does not touch are edited', () => {
    const grid = () => table(tableRow(['A', 'B'], { id: 'h' }), [tableRow(['one', 'two'], { id: 'r1' }), tableRow(['three', 'four'], { id: 'r2' })], { id: 'p' });
    const doc = first => [first, paragraph('Other', { id: 'q' })];
    const cell = (row, column) => ({ blockId: 'p', field: { cell: [row, column] } });
    const rows = source => findBlockById(source.getState().doc, 'p').rows;
    for (const [first, op, target, done] of [
      [paragraph('Hello', { id: 'p' }), { op: 'move', id: 'p', to: { after: 'q' } }, { blockId: 'p' }, source => source.getState().doc.blocks.at(-1).id === 'p'],
      [grid(), { op: 'table-row', id: 'p', action: 'insert', rowId: 'n', after: 'r1', cells: [{ runs: [{ text: 'x' }] }, { runs: [] }] }, cell('r1', 0), source => rows(source)[2].id === 'n'],
      [grid(), { op: 'table-row', id: 'p', action: 'move', rowId: 'r2', before: 'r1' }, cell('r2', 0), source => rows(source)[1].id === 'r2'],
      [grid(), { op: 'table-row', id: 'p', action: 'delete', rowId: 'r2' }, cell('r1', 0), source => rows(source).length === 2],
      [grid(), { op: 'table-column', id: 'p', action: 'insert', index: 1 }, cell('r1', 0), source => rows(source)[1].cells.length === 3],
      [grid(), { op: 'table-column', id: 'p', action: 'delete', index: 1 }, cell('r1', 0), source => rows(source)[1].cells.length === 1],
      [callout('tip', [paragraph('Hello', { id: 'in' })], { id: 'p' }), { op: 'update', id: 'p', attributes: { tone: 'danger' } }, { blockId: 'in' }, source => findBlockById(source.getState().doc, 'p').tone === 'danger'],
    ]) {
      const source = plain(doc(first));
      suggest(source, [op]);
      applyBatch(source, batch(PERSON, source.getState().revision, [textOp(0, 0, 'Typed ', target)]));
      assert.deepEqual(state(source), ['pending'], JSON.stringify(op));
      assert.deepEqual(source.answerAllSuggestions('accept').problems, []);
      assert.ok(done(source), JSON.stringify(op));
      assert.equal(JSON.stringify(source.getState().doc).includes('Typed '), true, 'and the typed words are still there');
    }
  });

  it('goes with its words and its column, wherever those are and whatever equals them', () => {
    const grid = () => table(tableRow(['A', 'B'], { id: 'h' }), [tableRow(['10', '10'], { id: 'r' })], { id: 'p' });
    const swap = { op: 'table-column', id: 'p', action: 'move', index: 1, toIndex: 0 };
    const twenty = textOp(0, 2, '20', { blockId: 'p', field: { cell: ['r', 1] } });
    const show = ({ rows, runs }) => (rows ? rows.map(row => row.cells.map(c => plainText(c.runs))) : plainText(runs));
    for (const [first, op, edit, expected] of [
      [paragraph('red fox', { id: 'p' }), { op: 'edit', id: 'p', find: 'red', replace: 'big' }, textOp(0, 0, 'red '), ['red big fox']],
      [paragraph('red fox', { id: 'p' }), { op: 'edit', id: 'p', find: 'fox', replace: 'hen' }, { op: 'split', id: 'p', at: 4, newId: 'n' }, ['red ', 'hen']],
      [grid(), twenty, swap, [[['B', 'A'], ['20', '10']]]],
      [grid(), { op: 'table-column', id: 'p', action: 'delete', index: 1 }, swap, [[['A'], ['10']]]],
      [grid(), { op: 'table-row', id: 'p', action: 'insert', rowId: 'n', cells: [{ runs: [{ text: 'a' }] }, { runs: [{ text: 'b' }] }] }, { op: 'table-column', id: 'p', action: 'insert', index: 0 }, [[['', 'A', 'B'], ['', '10', '10'], ['', 'a', 'b']]]],
    ]) {
      const source = plain([first]);
      suggest(source, [op]);
      applyBatch(source, batch(PERSON, source.getState().revision, [edit]));
      assert.deepEqual(source.answerAllSuggestions('accept').problems, [], JSON.stringify([op, edit]));
      assert.deepEqual(source.getState().doc.blocks.map(show), expected, JSON.stringify([op, edit]));
    }
  });

  it('what would take away words written since waits as out of date, and says that is why', () => {
    const grid = () => table(tableRow(['A', 'B'], { id: 'h' }), [tableRow(['one', 'two'], { id: 'r1' }), tableRow(['three', 'four'], { id: 'r2' })], { id: 'p' });
    const at = { blockId: 'p', field: { cell: ['r2', 1] } };
    for (const [first, op, edit, reason] of [
      [paragraph('Hello', { id: 'p' }), { op: 'delete', id: 'p' }, textOp(5, 5, ' you'), 'newer-words'],
      [paragraph('Hello', { id: 'p' }), { op: 'replace', id: 'p', blocks: [paragraph('All new')] }, textOp(5, 5, ' you'), 'newer-words'],
      [paragraph('Hello you', { id: 'p' }), { op: 'replace', id: 'p', blocks: [paragraph('All new')] }, textOp(5, 9, ''), 'changed'],
      [grid(), { op: 'table-row', id: 'p', action: 'delete', rowId: 'r2' }, textOp(0, 0, 'Typed ', at), 'newer-words'],
      [grid(), { op: 'table-column', id: 'p', action: 'delete', index: 1 }, textOp(0, 0, 'Typed ', at), 'newer-words'],
      [paragraph('Hello', { id: 'p' }), { op: 'move', id: 'p', to: { after: 'q' } }, { op: 'delete', id: 'q' }, 'changed'],
      [callout('tip', [paragraph('Hello')], { id: 'p' }), { op: 'update', id: 'p', attributes: { tone: 'danger' } }, { op: 'update', id: 'p', attributes: { tone: 'info' } }, 'changed'],
      [paragraph('Hello big', { id: 'p' }), { op: 'edit', id: 'p', find: 'big', replace: 'small' }, textOp(7, 8, 'a'), 'changed'],
      [paragraph('Hello', { id: 'p' }), { op: 'set-meta', title: 'Proposal' }, { op: 'set-meta', title: 'Final contract' }, 'newer-words'],
      [{ id: 'p', type: 'x-acme-note', version: 1, attributes: { name: 'old' }, fallback: '' }, { op: 'update', id: 'p', attributes: { name: 'new' } }, { op: 'update', id: 'p', attributes: { name: 'mine' } }, 'changed'],
    ]) {
      const registry = createRegistry({ blocks: [defineBlock({ type: 'x-acme-note', version: 1, content: 'none', aiDescription: 'Note',
        attributesSchema: { type: 'object', properties: { name: { type: 'string' } } }, fallbackText: () => '' })] });
      const source = createJinshuSource({ key: 'sug', registry, defaultDoc: createDocument({ blocks: [first, paragraph('Other', { id: 'q' })] }) });
      suggest(source, [op]);
      applyBatch(source, batch(PERSON, source.getState().revision, [edit]));
      const [held] = suggestionsOf(source);
      assert.deepEqual([held.status, held.reason], ['outdated', reason], JSON.stringify([op, edit]));
      source.undo();
      const [again] = suggestionsOf(source);
      assert.deepEqual([again.status, again.reason], ['pending', undefined]);
    }
  });

  it('words typed back by hand make it fit again, where they are now', () => {
    const source = open();
    type(source, 6, 9, '');
    assert.deepEqual(state(source), ['outdated']);
    type(source, 6, 6, 'big');
    assert.deepEqual(state(source), ['pending']);
    source.answerAllSuggestions('accept');
    assert.equal(text(source), 'Hello small world');
  });

  it('a suggested new paragraph stays while the one before it is edited', () => {
    const source = plain([paragraph('Hello', { id: 'p' }), paragraph('Other', { id: 'q' })]);
    suggest(source, [{ op: 'insert', at: { after: 'p' }, blocks: [paragraph('New', { id: 'n' })] }]);
    type(source, 5, 5, ' there');
    assert.deepEqual(state(source), ['pending']);
    applyBatch(source, batch(PERSON, source.getState().revision, [{ op: 'delete', id: 'p' }]));
    assert.deepEqual(state(source), ['outdated']);
    source.undo();
    assert.deepEqual(state(source), ['pending']);
  });

  it('a deleted paragraph that undo brings back has its suggestion again, and the agent reads both', () => {
    const source = open();
    const [{ id }] = suggestionsOf(source);
    const since = source.getState().revision;
    applyBatch(source, batch(PERSON, since, [{ op: 'delete', id: 'p' }]));
    source.undo();
    assert.deepEqual(suggestionsOf(source).map(s => [s.id, s.status]), [[id, 'pending']]);
    source.redo();
    assert.deepEqual(state(source), []);
    source.undo();
    assert.deepEqual(agentAs(source, AGENT).read({ since }).reviews.map(r => r.outcome), ['outdated', 'reopened', 'outdated', 'reopened']);
    source.answerAllSuggestions('accept');
    assert.equal(text(source), 'Hello small world');
  });

  it('goes, and the agent reads that, only when its paragraph is deleted', () => {
    const source = open();
    const [{ id }] = suggestionsOf(source);
    const since = source.getState().revision;
    applyBatch(source, batch(PERSON, since, [{ op: 'delete', id: 'p' }]));
    assert.deepEqual(state(source), []);
    assert.deepEqual(agentAs(source, AGENT).read({ since }).reviews.map(r => [r.suggestionId, r.outcome]), [[id, 'outdated']]);
  });

  it('accept all and reject all are one step each; undo brings every suggestion back, still fitting', () => {
    const source = open();
    applyBatch(source, batch(AGENT, source.getState().revision, [{ op: 'edit', id: 'p', find: 'world', replace: 'planet' }], 'suggest'));
    applyBatch(source, batch(AGENT, source.getState().revision, [{ op: 'edit', id: 'q', find: 'Other', replace: 'Another' }], 'suggest'));
    const before = source.getState().doc;
    const page = fakeChannel();
    serveOn(source, { role: 'editor' }, page);
    page.emit({ t: 'answer-all', answer: 'accept' });
    assert.deepEqual([text(source), text(source, 'q')], ['Hello small planet', 'Another text']);
    assert.equal(source.getState().history.length, 1);
    source.undo();
    assert.deepEqual(source.getState().doc, before);
    assert.deepEqual(state(source), ['pending', 'pending', 'pending']);
    const since = source.getState().revision;
    page.emit({ t: 'answer-all', answer: 'reject' });
    assert.deepEqual([state(source), source.getState().saveStatus], [[], 'saved'], 'turning down changes no content');
    source.undo();
    assert.deepEqual(agentAs(source, AGENT).read({ since }).reviews.map(r => r.outcome).slice(-3), ['reopened', 'reopened', 'reopened']);
    type(source, 0, 5, 'Hi');
    source.answerAllSuggestions('accept');
    assert.deepEqual([text(source), text(source, 'q')], ['Hi small planet', 'Another text']);
  });

  it('an undo refused under later edits tells the page who made them', () => {
    const source = createJinshuSource({ key: 'ref', defaultDoc: createDocument({ blocks: [paragraph('Hello world', { id: 'p' })] }) });
    const ch = fakeChannel();
    serveOn(source, { doc: 'ref', role: 'editor' }, ch);
    applyBatch(source, { ...batch(AGENT, source.getState().revision, [{ op: 'edit', id: 'p', find: 'world', replace: 'there' }]), batchId: 'agent1' });
    type(source, 6, 11, 'you');
    ch.emit({ t: 'history', action: 'undo-batch', batchId: 'agent1' });
    assert.deepEqual(ch.sent.filter(m => m.t === 'refused'), [{ t: 'refused', action: 'undo-batch', batchId: 'agent1', changedBy: [PERSON] }]);
    ch.emit({ t: 'history', action: 'undo' });
    ch.emit({ t: 'history', action: 'undo-batch', batchId: 'agent1' });
    assert.equal(ch.sent.filter(m => m.t === 'refused').length, 1);
    assert.equal(text(source), 'Hello world');
  });
});

describe('all suggestions answered at once', () => {
  it('those out of date wait on, and it says so', () => {
    const source = createJinshuSource({ key: 'w3', defaultDoc: lesson() });
    const agent = agentAs(source, { kind: 'agent', id: 'a' });
    const [, outdated] = ['p1', 'p2'].map(id => agent.apply([{ op: 'edit', id, find: 'paragraph', replace: 'part' }], { base: source.getState().revision }).suggestionId);
    source.apply([{ op: 'edit', id: 'p2', find: 'paragraph', replace: 'line' }], { by: 'person' });
    const res = source.answerAllSuggestions('accept');
    assert.deepEqual([res.status, res.problems.length > 0, suggestionsOf(source).map(({ id, status }) => [id, status])], ['applied', true, [[outdated, 'outdated']]]);
  });
});

describe('a suggestion answered in part', () => {
  const AGENT = { kind: 'agent', id: 'helper', label: 'Helper' };
  const open = (blocks, ops) => {
    const source = createJinshuSource({ key: 'part', defaultDoc: createDocument({ blocks }) });
    const { suggestionId } = applyBatch(source, { batchId: 'asked', origin: AGENT, base: source.getState().revision, ops, mode: 'suggest' });
    return { source, id: suggestionId, since: source.getState().revision };
  };
  const three = () => open(
    [paragraph('One.', { id: 'a' }), paragraph('Two.', { id: 'b' }), paragraph('Three.', { id: 'c' })],
    [{ op: 'edit', id: 'a', find: 'One', replace: 'First' }, { op: 'delete', id: 'b' }, { op: 'edit', id: 'c', find: 'Three', replace: 'Third' }],
  );
  const texts = source => source.getState().doc.blocks.map(b => plainText(b.runs));
  const about = suggestion => suggestion.changes.flatMap(({ ops }) => ops.map(op => op.id ?? op.target.blockId));
  const waiting = source => suggestionsOf(source).map(s => [s.id, s.status, about(s)]);
  /** The ids of its changes, by their place among those that wait. */
  const changes = (source, ...at) => at.map(index => suggestionsOf(source)[0].changes[index].id);
  const reviews = (source, since) => agentAs(source, AGENT).read({ since }).reviews.map(({ revision, ...rest }) => rest);

  it('taking one change applies it alone, as one undo step; the others wait as the same suggestion', () => {
    const { source, id } = three();
    assert.deepEqual(source.answerSuggestion(id, 'accept', { only: changes(source, 1) }).problems, []);
    assert.deepEqual(texts(source), ['One.', 'Three.']);
    assert.deepEqual(waiting(source), [[id, 'pending', ['a', 'c']]]);
    assert.equal(source.getState().history.length, 1);
    source.undo();
    assert.deepEqual(texts(source), ['One.', 'Two.', 'Three.']);
    assert.deepEqual(suggestionsOf(source).flatMap(about).sort(), ['a', 'b', 'c'], 'every change waits again');
    source.redo();
    assert.deepEqual(waiting(source), [[id, 'pending', ['a', 'c']]]);
    source.answerSuggestion(id, 'accept');
    assert.deepEqual([texts(source), waiting(source)], [['First.', 'Third.'], []]);
  });

  it('turning one change down leaves the text alone, and undo offers it again', () => {
    const { source, id } = three();
    assert.deepEqual(source.answerSuggestion(id, 'reject', { only: changes(source, 0, 1) }).problems, []);
    assert.deepEqual(waiting(source), [[id, 'pending', ['c']]]);
    assert.deepEqual([texts(source), source.getState().saveStatus], [['One.', 'Two.', 'Three.'], 'saved']);
    source.undo();
    assert.deepEqual(suggestionsOf(source).flatMap(about).sort(), ['a', 'b', 'c']);
  });

  it('naming every change answers the whole suggestion; naming none answers nothing', () => {
    const { source, id } = three();
    for (const only of [[], ['no such change'], [...changes(source, 0), 'no such change']]) {
      assert.equal(source.answerSuggestion(id, 'accept', { only }).status, 'refused', JSON.stringify(only));
    }
    assert.deepEqual(waiting(source), [[id, 'pending', ['a', 'b', 'c']]]);
    source.answerSuggestion(id, 'accept', { only: changes(source, 0, 1, 2) });
    assert.deepEqual([texts(source), waiting(source)], [['First.', 'Third.'], []]);
  });

  it('two changes in one list are taken one after the other', () => {
    const { source, id } = open(
      [list('bullet', [listItem('Tea', { id: 'i1' }), listItem('Milk', { id: 'i2' })], { id: 'l' })],
      [{ op: 'edit', id: 'i1', find: 'Tea', replace: 'Green tea' }, { op: 'edit', id: 'i2', find: 'Milk', replace: 'Oat milk' }],
    );
    source.answerSuggestion(id, 'accept', { only: changes(source, 0) });
    assert.deepEqual(waiting(source), [[id, 'pending', ['i2']]]);
    source.answerSuggestion(id, 'accept', { only: changes(source, 0) });
    assert.deepEqual(source.getState().doc.blocks[0].items.map(i => plainText(i.runs)), ['Green tea', 'Oat milk']);
  });

  it('an answer to all that lands names those left behind, and none of it reads as an error', () => {
    const source = createJinshuSource({ key: 'w3', defaultDoc: createDocument({ blocks: [paragraph('One.', { id: 'a' }), paragraph('Two.', { id: 'b' })] }) });
    for (const [batchId, id, find] of [['s1', 'a', 'One'], ['s2', 'b', 'Two']]) {
      applyBatch(source, { batchId, origin: { kind: 'agent', id: 'x' }, base: source.getState().revision, mode: 'suggest', ops: [{ op: 'edit', id, find, replace: 'New' }] });
    }
    source.apply([{ op: 'edit', id: 'b', find: 'Two', replace: 'Mine' }], { by: 'person' });
    const { status, problems } = source.answerAllSuggestions('accept');
    assert.deepEqual([status, problems.map(p => [p.code, p.severity])], ['applied', [['CHANGED_SINCE', 'warning']]]);
  });

  it('ops that need each other are one change, and so is all that is said of one block', () => {
    const P = (id, words) => paragraph(words, { id });
    const grid = () => table(['A', 'B', 'C'], [['1', '2', '3']], { id: 't' });
    for (const [what, blocks, ops, parts] of [
      ['a merge, and an edit across the seam', [P('a', 'Price: $10'), P('b', '00 total')], [{ op: 'merge', id: 'b', into: 'a' }, { op: 'edit', id: 'a', find: '$1000', replace: '€900' }], 1],
      ['a merge, and the block it goes into replaced', [P('a', 'Alice'), P('b', ' Smith')], [{ op: 'merge', id: 'b', into: 'a' }, { op: 'replace', id: 'a', blocks: [P('a', 'Alice Smith')] }], 1],
      ['places in one text', [P('a', 'world peace')], [{ op: 'text', target: { blockId: 'a' }, from: 0, to: 0, insert: [{ text: 'real ' }] }, { op: 'text', target: { blockId: 'a' }, from: 0, to: 4, insert: [{ text: 'true' }] }], 1],
      ['columns of one table', [grid()], [{ op: 'table-column', id: 't', action: 'delete', index: 0 }, { op: 'table-column', id: 't', action: 'delete', index: 1 }], 1],
      ['a new block, and an edit of it', [P('a', 'One.')], [{ op: 'insert', at: { after: 'a' }, blocks: [P('n', 'New.')] }, { op: 'edit', id: 'n', find: 'New', replace: 'Newer' }], 1],
      ['a block that comes after a new one', [P('a', 'One.'), P('b', 'Two.')], [{ op: 'insert', at: { after: 'b' }, blocks: [P('n', 'New.')] }, { op: 'move', id: 'a', to: { after: 'n' } }], 1],
      ['the half a split makes', [P('a', 'One two')], [{ op: 'split', id: 'a', at: 3, newId: 'n' }, { op: 'edit', id: 'n', find: 'two', replace: 'three' }], 1],
      ['two blocks into one place', [P('a', 'One.')], [{ op: 'insert', at: { end: 'doc' }, blocks: [P('n', 'New.')] }, { op: 'insert', at: { end: 'doc' }, blocks: [P('m', 'Newer.')] }], 1],
      ['a list, and an item of it', [list('bullet', [listItem('Tea', { id: 'i' })], { id: 'l' })], [{ op: 'edit', id: 'i', find: 'Tea', replace: 'Milk' }, { op: 'delete', id: 'l' }], 1],
      ['words of three paragraphs', [P('a', 'One.'), P('b', 'Two.'), P('c', 'Three.')], [{ op: 'edit', id: 'a', find: 'One', replace: 'First' }, { op: 'delete', id: 'b' }, { op: 'edit', id: 'c', find: 'Three', replace: 'Third' }], 3],
      ['the title, and a paragraph', [P('a', 'One.')], [{ op: 'set-meta', title: 'New' }, { op: 'edit', id: 'a', find: 'One', replace: 'First' }], 2],
    ]) {
      const { source, id } = open(blocks, ops);
      assert.equal(id !== undefined, true, `${what}: ${JSON.stringify(source.getState().problems)}`);
      assert.equal(suggestionsOf(source)[0].changes.length, parts, what);
    }
  });

  it('an answer to a change that was answered already is refused, and the page is told', () => {
    const { source, id } = three();
    const ch = fakeChannel();
    serveOn(source, { doc: 'part', role: 'editor' }, ch);
    const [first] = changes(source, 0);
    ch.emit({ t: 'answer', kind: 'suggestion', id, answer: 'accept', only: [first] });
    assert.deepEqual(texts(source), ['First.', 'Two.', 'Three.']);
    for (const answer of ['accept', 'reject']) ch.emit({ t: 'answer', kind: 'suggestion', id, answer, only: [first] });
    assert.deepEqual(texts(source), ['First.', 'Two.', 'Three.']);
    assert.deepEqual(waiting(source), [[id, 'pending', ['b', 'c']]]);
    assert.deepEqual(ch.sent.filter(m => m.t === 'refused').map(m => m.suggestionId), [id, id]);
  });

  it('its changes keep their ids when others of it are answered, and when the app starts again', async () => {
    const device = new Map();
    const storage = { get: async key => structuredClone(device.get(key)), set: async (key, value) => void device.set(key, structuredClone(value)), delete: async key => void device.delete(key) };
    const blocks = ['a', 'b', 'c'].map(id => paragraph(`${id} words`, { id }));
    const run = () => createJinshuSources(() => ({ storage, load: async () => ({ doc: createDocument({ blocks }), version: 'v1' }) })).open('w3');
    const ids = source => suggestionsOf(source)[0].changes.map(change => change.id);
    const first = await run();
    applyBatch(first, { batchId: 's', origin: AGENT, base: first.getState().revision, mode: 'suggest', ops: blocks.map(({ id }) => ({ op: 'edit', id, find: 'words', replace: 'text' })) });
    const [one, two, three] = ids(first);
    first.answerSuggestion(suggestionsOf(first)[0].id, 'accept', { only: [one] });
    await wait(100);
    const source = await run();
    assert.deepEqual(ids(source), [two, three]);
    source.answerSuggestion(suggestionsOf(source)[0].id, 'accept', { only: [three] });
    assert.deepEqual([texts(source), ids(source)], [['a text', 'b words', 'c text'], [two]]);
  });

  it('the agent reads each answer under the id it was given, with the blocks it is about', () => {
    const { source, id, since } = three();
    source.answerSuggestion(id, 'accept', { only: changes(source, 1) });
    source.undo();
    assert.deepEqual(agentAs(source, AGENT).read().suggestionIds, [id], 'one suggestion, however it was answered');
    source.redo();
    source.answerSuggestion(id, 'reject', { only: changes(source, 0) });
    source.answerSuggestion(id, 'accept');
    assert.deepEqual(reviews(source, since), [
      { kind: 'suggestion', suggestionId: id, blockIds: ['b'], outcome: 'accepted' },
      { kind: 'suggestion', suggestionId: id, blockIds: ['b'], outcome: 'reopened' },
      { kind: 'suggestion', suggestionId: id, blockIds: ['b'], outcome: 'accepted' },
      { kind: 'suggestion', suggestionId: id, blockIds: ['a'], outcome: 'rejected' },
      { kind: 'suggestion', suggestionId: id, blockIds: ['c'], outcome: 'accepted' },
    ]);
    const whole = three();
    whole.source.answerSuggestion(whole.id, 'accept');
    assert.deepEqual(reviews(whole.source, whole.since), [{ kind: 'suggestion', suggestionId: whole.id, outcome: 'accepted' }]);
    // Of something new the agent hears the new blocks, not the one they stand beside.
    const more = open([paragraph('One.', { id: 'a' })], [
      { op: 'insert', at: { after: 'a' }, blocks: [paragraph('New.', { id: 'n1' }), paragraph('Newer.', { id: 'n2' })] },
      { op: 'edit', id: 'a', find: 'One', replace: 'First' },
    ]);
    more.source.answerSuggestion(more.id, 'accept', { only: changes(more.source, 0) });
    assert.deepEqual(reviews(more.source, more.since), [{ kind: 'suggestion', suggestionId: more.id, blockIds: ['n1', 'n2'], outcome: 'accepted' }]);
  });

  it('an agent that withdraws its suggestion withdraws all that is left of it', () => {
    const { source, id } = three();
    source.answerSuggestion(id, 'accept', { only: changes(source, 1) });
    source.undo();
    agentAs(source, AGENT).undo(id);
    assert.deepEqual([waiting(source), texts(source)], [[], ['One.', 'Two.', 'Three.']]);
  });
});

describe('drafts kept on the device', () => {
  /** A copy of what the device holds, for the next run to open. */
  const kvOf = store => ({ get: async k => structuredClone(store.get(k)), set: async () => {}, delete: async () => {} });
  const kv = () => {
    const store = new Map();
    const it = { store, fail: false };
    it.storage = {
      get: async k => store.get(k),
      set: async (k, v) => { if (it.fail) throw new Error('quota'); store.set(k, structuredClone(v)); },
      delete: async k => void store.delete(k),
    };
    return it;
  };
  const edit = (source, find, replace, id = 'p1') =>
    applyBatch(source, { batchId: `b${Math.random()}`, origin: PERSON, base: source.getState().revision, ops: [{ op: 'edit', id, find, replace }] });
  const said = source => plainText(findBlockById(source.getState().doc, 'p1').runs);

  it('a deleted document leaves nothing on the device, and nothing under way or planned brings it back', async () => {
    const typeInSource = ch => {
      ch.emit({ t: 'source', action: 'open' });
      const { session, sections } = ch.sent.findLast(m => m.answer === 'open');
      ch.emit({ t: 'source', action: 'write', session, sections: [{ ...sections[0], text: '```\nhalf' }] });
    };
    const cases = {
      'a draft with a suggestion, and nobody there': ({ source }) => {
        edit(source, 'First', 'Mine');
        agentAs(source, { kind: 'agent', id: 'a' }).apply([{ op: 'delete', id: 'p2' }], { base: source.getState().revision });
      },
      'text in a field, unfinished Markdown and words no document took': ({ source, ch }) => {
        typeInSource(ch);
        ch.emit({ t: 'typing', typed: { base: source.getState().revision, ops: [{ op: 'text', target: { blockId: 'p2' }, from: 0, to: 0, insert: [{ text: 'Typed ' }] }] } });
        ch.emit({ t: 'lost', id: 'l1', text: { blocks: [paragraph('Lost words.', { id: 'x' })] } });
      },
      'a write under way': ({ source, it }) => {
        const { set } = it.storage;
        it.storage.set = async (k, v) => (await wait(20), set(k, v));
        edit(source, 'First', 'Mine');
      },
      'a save under way': ({ source }) => (edit(source, 'First', 'Mine'), void source.save()),
      'a save that waits for a field': ({ source, ch }) => {
        edit(source, 'First', 'Mine');
        ch.emit({ t: 'typing' });
        void source.save();
      },
      'a save planned': ({ source }) => void edit(source, 'First', 'Mine'),
    };
    for (const [what, prepare] of Object.entries(cases)) {
      const it = kv();
      let stored = { doc: lesson(), version: 'v1' };
      const calls = [];
      const options = { storage: it.storage, saveMode: 'auto', load: async () => stored, save: async ({ doc }) => (await wait(20), calls.push('save'), (stored = { doc, version: 'v2' }), { status: 'saved', version: 'v2' }), remove: async () => (await wait(20), void (stored = null)) };
      const sources = createJinshuSources(key => (key === 'w3' ? options : null));
      const data = {};
      const visible = { watch: () => () => {} };
      const binding = sources.bind({ update: recipe => recipe(data), signal: new AbortController().signal, visible }, (d, doc) => void (d.doc = doc));
      const source = await binding.show('w3');
      const ch = fakeChannel();
      let closed;
      ch.close = reason => void (closed = reason);
      sources.serve({ doc: 'w3', role: 'editor' }, ch);
      await wait(1);
      await prepare({ source, it, ch });
      if (what.startsWith('a draft') || what.startsWith('text')) await wait(5);
      assert.deepEqual(await Promise.all([sources.remove('w3'), sources.remove('w3')]), [{ status: 'removed' }, { status: 'removed' }], what);
      assert.deepEqual([data.doc.status, data.doc.missing, closed.data.missing, sources.peek('w3')], ['missing', 'not-found', 'not-found', undefined], what);
      assert.equal(stored, null, `${what}: a save under way does not bring it back`);
      const saves = calls.length;
      assert.deepEqual([source.apply([{ op: 'delete', id: 'p1' }]).reason, (await source.save()).status, source.getState().unsaved], ['not-found', 'missing', 'none'], what);
      await wait(40);
      assert.deepEqual([[...it.store.keys()], stored, calls.length], [[], null, saves], what);
      assert.equal(await sources.open('w3'), null, what);
      stored = { doc: lesson(), version: 'v9' };
      const again = await sources.open('w3');
      await wait(0);
      assert.deepEqual([said(again), again.getState().waiting, data.doc.status], ['First paragraph.', [], 'ready'], `${what}: made anew under its key, it starts as stored`);
    }
  });

  it('a page that closes while its document loads hears nothing of it any more', async () => {
    let give;
    const sources = createJinshuSources(() => ({ load: () => new Promise(resolve => (give = resolve)) }));
    const closing = new AbortController();
    let writes = 0;
    const binding = sources.bind({ update: () => void writes++, signal: closing.signal, visible: { watch: () => () => {} } }, () => {});
    const shown = binding.show('w3');
    await wait(0);
    closing.abort();
    const before = writes;
    give({ doc: lesson(), version: 'v1' });
    edit(await shown, 'First', 'Mine');
    assert.equal(writes, before);
  });

  it('a deleted document the device still holds says so, and is deleted when asked again', async () => {
    const it = kv();
    const { delete: remove } = it.storage;
    const options = { storage: it.storage, load: async () => ({ doc: lesson(), version: 'v1' }), remove: async () => {} };
    let isKnown = true;
    const sources = createJinshuSources(key => (key === 'w3' && isKnown ? options : null));
    edit(await sources.open('w3'), 'First', 'Mine');
    await wait(5);
    it.storage.delete = async () => { throw new Error('busy'); };
    assert.deepEqual(await sources.remove('w3'), { status: 'failed', error: 'busy' });
    isKnown = false;
    it.storage.delete = remove;
    assert.deepEqual(await sources.remove('w3'), { status: 'removed' });
    assert.deepEqual([[...it.store.keys()], await sources.remove('w3')], [[], { status: 'refused', reason: 'not-found' }]);
  });

  it('a store that says no way to delete is asked for none: the document stays, open or not, with all that is unsaved', async () => {
    const it = kv();
    const sources = createJinshuSources(() => ({ storage: it.storage, load: async () => ({ doc: lesson(), version: 'v1' }) }));
    const refused = { status: 'refused', reason: 'not-supported' };
    assert.deepEqual(await sources.remove('w3'), refused);
    const source = await sources.open('w3');
    edit(source, 'First', 'Mine');
    await wait(5);
    assert.deepEqual(await sources.remove('w3'), refused);
    assert.deepEqual([said(source), sources.peek('w3') === source, it.store.size > 0], ['Mine paragraph.', true, true]);
  });

  it('a document the app could not delete stays open with all that is unsaved in it, and saves on', async () => {
    const it = kv();
    let isOffline = true;
    const saves = [];
    const sources = createJinshuSources(() => ({
      storage: it.storage,
      load: async () => ({ doc: lesson(), version: 'v1' }),
      save: async ({ doc }) => (saves.push(plainText(doc.blocks[1].runs)), { status: 'saved', version: 'v2' }),
      remove: async () => {
        await wait(20);
        if (isOffline) throw new Error('offline');
      },
    }));
    const source = await sources.open('w3');
    edit(source, 'First', 'Mine');
    const removing = sources.remove('w3');
    await wait(1);
    const saving = source.save();
    await wait(5);
    assert.deepEqual(saves, [], 'none writes while it is being deleted');
    assert.deepEqual(await removing, { status: 'failed', error: 'offline' });
    assert.deepEqual([(await saving).status, saves, sources.peek('w3') === source], ['saved', ['Mine paragraph.'], true]);
    edit(source, 'Mine', 'Yours');
    isOffline = false;
    assert.deepEqual(await sources.remove('w3'), { status: 'removed' });
    assert.deepEqual([saves.length, [...it.store.keys()], sources.peek('w3')], [1, [], undefined]);
  });

  it('a note on the device is deleted in one call', async () => {
    const it = kv();
    const notes = createJinshuSources(key => deviceSourceOptions(it.storage, `note:${key}`));
    const note = await notes.open('n1');
    note.apply([{ op: 'insert', at: { end: 'doc' }, blocks: [paragraph('Milk')] }]);
    await note.save();
    note.apply([{ op: 'insert', at: { end: 'doc' }, blocks: [paragraph('Eggs')] }]);
    assert.deepEqual(await notes.remove('n1'), { status: 'removed' });
    assert.deepEqual([...it.store.keys()], []);
  });

  it('says whether leaving loses the changes: kept with storage, not without, nor while writing fails', async () => {
    const without = createJinshuSource({ key: 'w3', defaultDoc: lesson() });
    assert.equal(without.getState().unsaved, 'none');
    edit(without, 'First', 'Mine');
    assert.equal(without.getState().unsaved, 'in-memory');
    const it = kv();
    const source = createJinshuSource({ key: 'w3', defaultDoc: lesson(), storage: it.storage });
    const ch = fakeChannel();
    serveOn(source, { doc: 'w3', role: 'editor' }, ch);
    const last = () => ch.sent.filter(m => m.t === 'save-state').at(-1);
    assert.equal(last().unsaved, 'none');
    // A slow device: not before it has answered, and for the last change, not the one before.
    const { set } = it.storage;
    const answers = [];
    it.storage.set = async (k, v) => { await new Promise(resolve => answers.push(resolve)); return set(k, v); };
    edit(source, 'First', 'Slow');
    await wait(1);
    edit(source, 'Slow', 'Slower');
    await wait(1);
    for (let left = 20; left > 0 && answers.length > 0; left--) {
      const unsaved = [...it.store.values()].some(v => JSON.stringify(v).includes('Slower')) ? 'on-device' : 'in-memory';
      assert.deepEqual([last().unsaved, source.getState().unsaved], [unsaved, unsaved]);
      answers.shift()();
      await wait(1);
    }
    assert.equal(last().unsaved, 'on-device');
    it.storage.set = set;
    edit(source, 'Slower', 'First');
    await wait(1);
    it.fail = true;
    edit(source, 'First', 'Lost');
    await wait(5);
    assert.deepEqual([last().unsaved, last().draftFailed], ['in-memory', 'writing']);
    it.fail = false;
    edit(source, 'Lost', 'Kept');
    await wait(5);
    assert.deepEqual([last().unsaved, last().draftFailed], ['on-device', undefined]);
    assert.match(JSON.stringify(it.store.get('jinshu:draft:w3').content.doc), /Kept paragraph/);
  });

  it('the device gets the draft after a change to any part of it alone, and nothing when none changed', async () => {
    const it = kv();
    let stored = 'v1';
    let writes = 0;
    const source = createJinshuSource({
      key: 'w3',
      format: 'markdown',
      load: async () => ({ text: '# Plan\n\nFirst paragraph.\n\nSecond paragraph.\n', version: stored }),
      getVersion: async () => ({ version: stored }),
      storage: { ...it.storage, set: async (k, v) => { writes += 1; await it.storage.set(k, v); } },
    });
    await loadFirst(source);
    const ch = fakeChannel();
    serveOn(source, { doc: 'w3', role: 'editor' }, ch);
    const [, first] = source.getState().doc.blocks;
    const typing = text => ch.emit({ t: 'typing', typed: { base: source.getState().revision, ops: [{ op: 'text', target: { blockId: first.id }, from: 0, to: 0, insert: [{ text }] }] } });
    ch.emit({ t: 'source', action: 'open' });
    const { session, sections: [section] } = ch.sent.findLast(m => m.t === 'source');
    const typeSource = text => ch.emit({ t: 'source', action: 'write', session, sections: [{ ...section, text: `${section.text}${text}` }] });
    for (const [what, change, isKept] of [
      ['the words', () => edit(source, 'First', 'My', first.id), draft => /My paragraph/.test(JSON.stringify(draft.content.doc))],
      ['a suggestion', () => applyBatch(source, { batchId: 's', origin: { kind: 'agent', id: 'a' }, base: source.getState().revision, mode: 'suggest', ops: [{ op: 'edit', id: first.id, find: 'My', replace: 'Our' }] }), draft => draft.suggestions.length === 1],
      ['its answer', () => source.answerAllSuggestions('reject'), draft => draft.suggestions.length === 0],
      ['the version of the stored file', async () => { stored = 'v2'; assert.equal((await source.refresh()).status, 'unchanged'); }, draft => draft.baseVersion === 'v2'],
      ['text in an open field', () => typing('A'), draft => draft.typed[0].ops[0].insert[0].text === 'A'],
      ['more of it', () => typing('Ab'), draft => draft.typed[0].ops[0].insert[0].text === 'Ab'],
      ['Markdown not applied yet', () => typeSource('x'), draft => draft.sources[0].sections[0].text === `${section.text}x`],
      ['more of that', () => typeSource('xy'), draft => draft.sources[0].sections[0].text === `${section.text}xy`],
    ]) {
      await change();
      await wait(1);
      assert.ok(isKept(it.store.get('jinshu:draft:w3')), what);
      const before = writes;
      for (const blockIds of [[first.id], []]) ch.emit({ t: 'focus', blockIds });
      await source.refresh();
      await wait(1);
      assert.equal(writes, before, `nothing changed since ${what}`);
    }
  });

  it('writes the draft one at a time, and always ends on the latest', async () => {
    const it = kv();
    let writes = 0;
    const source = createJinshuSource({ key: 'w3', defaultDoc: lesson(), storage: { ...it.storage, set: async (k, v) => { writes++; await wait(5); it.store.set(k, structuredClone(v)); } } });
    const ch = fakeChannel();
    serveOn(source, { doc: 'w3', role: 'editor' }, ch);
    await wait(1);
    edit(source, 'First', 'One');
    await wait(1);
    edit(source, 'One', 'Two');
    edit(source, 'Two', 'Three');
    await wait(40);
    assert.equal(writes, 2, 'one in flight, then the latest');
    assert.match(JSON.stringify(it.store.get('jinshu:draft:w3').content.doc), /Three paragraph/);
  });

  it('with manual save, a pause in typing, or ten seconds of it, asks the editor for its open text; without storage there is nothing to keep it in', async () => {
    const asks = async options => {
      const source = createJinshuSource({ key: 'w3', defaultDoc: lesson(), save: async () => ({ status: 'saved', version: 'v2' }), ...options });
      const ch = fakeChannel();
      serveOn(source, { doc: 'w3', role: 'editor' }, ch);
      const asked = () => ch.sent.filter(m => m.t === 'flush').length;
      const counts = [];
      ch.emit({ t: 'typing' });
      await wait(1400);
      counts.push(asked());
      await wait(200);
      counts.push(asked());
      for (let second = 0; second < 10; second++) {
        ch.emit({ t: 'typing' });
        counts[2] = asked();
        await wait(1000);
      }
      await wait(0);
      return [...counts, asked()];
    };
    assert.deepEqual([await asks({ storage: kv().storage }), await asks({})], [[0, 1, 1, 2], [0, 0, 0, 0]]);
  });

  it('Keep in one window stands, though another said Discard before it and its document comes later', async () => {
    const it = kv();
    let gate;
    const open = () => createJinshuSources(() => ({ storage: it.storage, load: async () => (await gate?.promise, { doc: lesson(), version: 'v1' }) })).open('w3');
    edit(await open(), 'First', 'Mine');
    await wait(1);
    const source = await open();
    await wait(1);
    gate = Promise.withResolvers();
    const { id } = restoredOf(source);
    const discarded = source.answerRestoredDraft(id, 'discard');
    assert.deepEqual(await source.answerRestoredDraft(id, 'keep'), { status: 'settled' });
    gate.resolve();
    assert.deepEqual([await discarded, said(source)], [{ status: 'none-waiting' }, 'Mine paragraph.']);
  });

  it('a restored draft is announced, and going back to the stored document is a step undo takes back', async () => {
    const it = kv();
    const optionsFor = () => ({ storage: it.storage, load: async () => ({ doc: lesson(), version: 'v1' }) });
    const first = await createJinshuSources(optionsFor).open('w3');
    assert.equal(restoredOf(first), undefined);
    edit(first, 'First', 'Mine');
    await wait(5);
    const again = await createJinshuSources(optionsFor).open('w3');
    const ch = fakeChannel();
    serveOn(again, { doc: 'w3', role: 'editor' }, ch);
    const waiting = () => ch.sent.filter(m => m.t === 'waiting');
    const [asked] = waiting()[0].items;
    assert.ok(asked.kind === 'restored-draft' && asked.updatedAt > 0);
    ch.emit({ t: 'answer', kind: 'restored-draft', id: asked.id, answer: 'discard' });
    await wait(5);
    assert.deepEqual([said(again), again.getState().saveStatus, waiting().at(-1).items], ['First paragraph.', 'saved', []]);
    again.undo();
    assert.deepEqual([said(again), again.getState().saveStatus], ['Mine paragraph.', 'dirty']);
  });

  it('a suggestion that is out of date is so after a restart too, until what it was made for reads as it did', async () => {
    const meta = frontMatter => ({ op: 'set-meta', meta: { frontMatter } });
    const word = find => ({ op: 'edit', id: 'p', find, replace: 'better' });
    for (const [proposed, changed, back] of [
      [meta('title: Proposed'), meta('title: Mine'), meta(null)],
      [{ op: 'set-meta', title: 'Proposed' }, { op: 'set-meta', title: 'Mine' }, { op: 'set-meta', title: 'Plan' }],
      [word('good'), { ...word('good'), replace: 'fine' }, { ...word('fine'), replace: 'good' }],
    ]) {
      const { storage } = kv();
      const doc = createDocument({ title: 'Plan', blocks: [paragraph('A good day', { id: 'p' }), paragraph('Other', { id: 'q' })] });
      const start = async () => {
        await wait(5);
        return createJinshuSources(() => ({ storage, load: async () => ({ doc, version: 'v1' }) })).open('w3');
      };
      const act = (source, op, origin = PERSON, mode = 'direct') => applyBatch(source, { batchId: `b${Math.random()}`, origin, base: source.getState().revision, ops: [op], mode });
      const first = await start();
      act(first, proposed, { kind: 'agent', id: 'helper' }, 'suggest');
      act(first, changed);
      const again = await start();
      act(again, { op: 'edit', id: 'q', find: 'Other', replace: 'Else' });
      const status = () => suggestionsOf(again)[0].status;
      assert.equal(status(), 'outdated', JSON.stringify(proposed));
      act(again, back);
      assert.equal(status(), 'pending', JSON.stringify(proposed));
    }
  });

  it('a restored draft whose stored file is newer, or read-only by now, says so on opening, not on the first save', async () => {
    const it = kv();
    let version = 'v1';
    const theirs = createDocument({ title: 'Theirs', blocks: [paragraph('Newer.', { id: 'p1' })] });
    let readOnly = false;
    const optionsFor = () => ({ storage: it.storage, load: async () => ({ doc: version === 'v1' ? lesson() : theirs, version, readOnly }) });
    edit(await createJinshuSources(optionsFor).open('w3'), 'First', 'Mine');
    await wait(5);
    readOnly = true;
    const locked = await createJinshuSources(optionsFor).open('w3');
    await wait(5);
    assert.deepEqual([locked.getState().readOnly, said(locked)], [true, 'Mine paragraph.'], 'and so when it takes no writing');
    readOnly = false;
    version = 'v2';
    const again = await createJinshuSources(optionsFor).open('w3');
    await wait(5);
    assert.deepEqual([again.getState().saveStatus, conflictOf(again).remoteDoc.title], ['conflict', 'Theirs']);
    assert.equal(said(again), 'Mine paragraph.');
  });

  it('a draft that breaks the rules waits on the device until it is saved elsewhere or discarded', async () => {
    const it = kv();
    const copies = [];
    const optionsFor = schemes => () => ({
      storage: it.storage,
      load: async () => ({ doc: lesson(), version: 'v1' }),
      save: async () => ({ status: 'saved', version: 'v2' }),
      allowedSrcSchemes: schemes,
      saveAs: async req => (copies.push(req.text), { status: copies.length > 1 ? 'saved' : 'canceled' }),
    });
    const first = await createJinshuSources(optionsFor(['https', 'app'])).open('w3');
    applyBatch(first, { batchId: 'i', origin: PERSON, base: first.getState().revision, ops: [{ op: 'insert', at: { end: 'doc' }, blocks: [image('app://a.png', { id: 'img' }), paragraph('Unrelated words.', { id: 'z' })] }] });
    assert.ok(findBlockById(first.getState().doc, 'img'));
    await wait(5);
    for (let i = 0; i < 2; i++) {
      const source = await createJinshuSources(optionsFor(['https'])).open('w3');
      assert.equal(said(source), 'First paragraph.', 'the stored document opens');
      const ch = fakeChannel();
      serveOn(source, { doc: 'w3', role: 'editor' }, ch);
      const aside = ch.sent.find(m => m.t === 'waiting').items.find(({ kind }) => kind === 'aside-draft');
      assert.deepEqual([aside.reason, /Unrelated words\./.test(aside.text)], ['invalid', true]);
      edit(source, 'First', `Edit ${i}`);
      await source.save();
    }
    const source = await createJinshuSources(optionsFor(['https'])).open('w3');
    assert.deepEqual(await answerAside(source, 'save-as'), { status: 'canceled' }, 'a dismissed dialog keeps it');
    const ch = fakeChannel();
    serveOn(source, { doc: 'w3', role: 'editor' }, ch);
    assert.deepEqual(await answerAside(source, 'discard', 'another'), { status: 'none-waiting' });
    assert.deepEqual(await answerAside(source, 'save-as'), { status: 'settled' });
    assert.deepEqual(ch.sent.findLast(m => m.t === 'waiting').items.filter(({ kind }) => kind === 'aside-draft'), [], 'the page takes its notice down');
    assert.match(copies[1], /app:\/\/a\.png/);
    assert.equal(asideOf(source), undefined);
    await wait(5);
    assert.equal(it.store.size, 0);
  });

  it('a draft never opens in a document it was not made for: that one opens as it is stored, and the draft waits beside it, whole', async () => {
    const docOf = (name, words = `${name} words.`) => createDocument({ blocks: [paragraph(words, { id: `${name}1` }), paragraph(`More of the ${name}.`, { id: `${name}2` })] });
    const [note, report] = [docOf('note'), docOf('report')];
    const at = (doc, version, more) => ({ load: async () => ({ doc, version }), ...more });
    const made = { load: async () => null, template: { id: 'plan', doc: createDocument({ blocks: [paragraph('What for?', { id: 'goal' })] }), slots: {} } };
    const draftIn = source => [restoredOf(source) !== undefined, conflictOf(source) !== undefined, asideOf(source)?.reason];
    for (const [what, first, second, expected] of [
      ['another of the same version', at(note, '3'), at(report, '3'), 'aside'],
      ['another whose version is only looked at', at(note, '3'), at(report, '3', { getVersion: async () => ({ version: '3' }) }), 'aside'],
      ['another of a later version', at(note, '3'), at(report, '4'), 'aside'],
      ['another, the draft being one of a new document', made, at(report, '1'), 'aside'],
      ['the same one', at(note, '3'), at(note, '3'), 'restored'],
      ['the same one, its other block changed elsewhere', at(note, '3'), at({ ...note, blocks: [note.blocks[0], paragraph('Changed.', { id: 'note2' })] }, '4'), 'conflict'],
      ['the same new one', made, made, 'restored'],
    ]) {
      const { store, storage } = kv();
      const run = options => {
        const saves = [];
        const opened = createJinshuSources(() => ({ ...options, storage: { ...storage }, save: async ({ doc }) => (saves.push(JSON.stringify(doc)), { status: 'saved', version: '9' }) })).open('a');
        return opened.then(source => ({ source, saves }));
      };
      const { source: before } = await run(first);
      const [{ id }] = before.getState().doc.blocks;
      before.apply([{ op: 'text', target: { blockId: id }, from: 0, to: 0, insert: [{ text: 'Mine. ' }] }], { by: 'person' });
      await wait(5);
      assert.ok(store.size > 0, what);
      const { source, saves } = await run(second);
      assert.deepEqual(draftIn(source), { aside: [false, false, 'other-document'], restored: [true, false, undefined], conflict: [false, true, undefined] }[expected], what);
      const shown = JSON.stringify(source.getState().doc);
      assert.equal(shown.includes('Mine. '), expected !== 'aside', what);
      if (expected !== 'aside') continue;
      assert.match(asideOf(source).text, /Mine\. /, what);
      source.apply([{ op: 'insert', at: { end: 'doc' }, markup: '<p>Next.</p>' }], { by: 'person' });
      assert.deepEqual([(await source.save()).status, saves.length, saves.join().includes('Mine. ')], ['saved', 1, false], `${what}: a save writes nothing of it`);
      assert.match((await run(second)).source.getState().waiting.map(({ text }) => text ?? '').join(), /Mine\. /, `${what}: it still waits after another start`);
    }
  });

  it('gone on with before the store could be asked, a draft made for another document is saved over none: the person says which is meant', async () => {
    const { store, storage } = kv();
    const [note, report] = ['Note words.', 'Report words.'].map((words, i) => createDocument({ blocks: [paragraph(words, { id: `x${i}` })] }));
    const before = await createJinshuSources(() => ({ storage, load: async () => ({ doc: note, version: '3' }) })).open('a');
    before.apply([{ op: 'edit', id: 'x0', find: 'Note', replace: 'Mine' }], { by: 'person' });
    await wait(5);
    let isOffline = true;
    const saves = [];
    const source = await createJinshuSources(() => ({
      storage: kvOf(store),
      load: async () => {
        if (isOffline) throw new Error('offline');
        return { doc: report, version: '3' };
      },
      save: async ({ doc }) => (saves.push(doc), { status: 'saved', version: '4' }),
    })).open('a');
    source.apply([{ op: 'edit', id: 'x0', find: 'words', replace: 'text' }], { by: 'person' });
    assert.deepEqual([(await source.save()).status, saves.length], ['failed', 0]);
    isOffline = false;
    assert.deepEqual([(await source.save()).status, saves.length], ['conflict', 0]);
    assert.match(JSON.stringify(conflictOf(source).remoteDoc), /Report words/);
    assert.match(JSON.stringify(source.getState().doc), /Mine text/);
  });

  it('two kinds of documents may not keep their drafts under the same keys: the second to open one says so at once', async () => {
    const { storage } = kv();
    const load = async () => ({ doc: lesson(), version: 'v1' });
    const notesOf = () => createJinshuSources(key => (key === 'a' ? { storage, load } : null));
    const notes = notesOf();
    await notes.open('a');
    const reports = createJinshuSources(() => ({ storage, load, label: 'Report' }));
    await assert.rejects(reports.open('a'), /both keep unsaved drafts in the same `storage`[^]*"note\/a"/);
    await reports.open('report/a');
    // Started again by the same code, as a tool that reloads Logic does.
    assert.ok(await notesOf().open('a'));
    // The helper gives each document's draft a place of its own.
    const [kept, others] = ['note', 'report'].map(name => createJinshuSources(key => deviceSourceOptions(storage, `${name}:${key}`)));
    assert.ok(await kept.open('b'));
    assert.ok(await others.open('b'));
  });

  describe('words are never dropped', () => {
    const load = async () => ({ doc: lesson(), version: 'v1' });
    /** The text op a field sends: `insert` before the first words of `id`. */
    const typed = (insert, base, id = 'p1') => ({ base, ops: [{ op: 'text', target: { blockId: id }, from: 0, to: 0, insert: [{ text: insert }] }] });
    const send = (ch, batchId, { base, ops }) => ch.emit({ t: 'ops', batch: { batchId, origin: PERSON, base, ops, mode: 'direct' } });
    const served = source => {
      const ch = fakeChannel();
      serveOn(source, { doc: 'w3', role: 'editor' }, ch);
      return { ...ch, saveState: () => ch.sent.findLast(m => m.t === 'save-state'), waiting: kind => ch.sent.findLast(m => m.t === 'waiting')?.items.find(item => item.kind === kind), refused: () => ch.sent.filter(m => m.t === 'refused').map(m => m.action) };
    };
    /** The device, after a run that left `Mine` unsaved; the next `fails` reads of it fail. */
    const left = async fails => {
      const it = kv();
      edit(await createJinshuSources(() => ({ storage: it.storage, load })).open('w3'), 'First', 'Mine');
      await wait(5);
      let reads = 0;
      const storage = { ...it.storage, get: async k => { if (reads++ < fails) throw new Error('locked'); return structuredClone(it.store.get(k)); } };
      return { it, kept: () => JSON.stringify([...it.store.values()]), open: () => createJinshuSources(() => ({ storage, load, save: async () => ({ status: 'saved', version: 'v2' }) })).open('w3') };
    };

    it('who read the note before the app started again does not write over what was changed since, and reads all of it anew', async () => {
      for (const isSaved of [false, true]) {
        const it = kv();
        let stored = await load();
        const open = () => createJinshuSources(() => ({ storage: it.storage, load: async () => stored, save: async ({ doc }) => ((stored = { doc, version: 'v2' }), { status: 'saved', version: 'v2' }) })).open('w3');
        const first = await open();
        const { revision: base } = first.getState();
        edit(first, 'First', 'Mine');
        if (isSaved) await first.save();
        await wait(5);
        const next = await open();
        const [ops, ch] = [[{ op: 'replace', id: 'p1', markup: '<p>First thoughts.</p>' }], served(next)];
        assert.deepEqual(agentAs(next, { kind: 'agent', id: 'a' }).apply(ops, { base, mode: 'direct' }).problems.map(p => p.code), ['CHANGED_SINCE']);
        send(ch, 'late', { base, ops });
        assert.deepEqual([ch.sent.findLast(m => m.t === 'reject')?.batchId, said(next)], ['late', 'Mine paragraph.']);
        assert.match(agentAs(next, { kind: 'agent', id: 'a' }).read({ since: base }).markup, /Week 3[^]*Mine paragraph[^]*Second paragraph/);
      }
    });

    it('a draft that cannot be read stays as it is, the person is told, and it opens once it can be', async () => {
      const { kept, open } = await left(3);
      const source = await open();
      const ch = served(source);
      assert.deepEqual([said(source), source.getState().draftError?.doing, ch.saveState().draftFailed], ['First paragraph.', 'reading', 'reading']);
      assert.match(kept(), /Mine paragraph/);
      await wait(6_000);
      assert.match(kept(), /Mine paragraph/);
      await wait(16_000);
      assert.deepEqual([said(source), source.getState().draftError?.doing, isSafe(source)], ['Mine paragraph.', undefined, true]);
      assert.deepEqual([ch.saveState().draftFailed, ch.waiting('restored-draft') !== undefined], [undefined, true]);
      const once = await left(1);
      assert.equal(said(await once.open()), 'Mine paragraph.', 'one failure is not even seen');
    });

    for (const isSaved of [false, true]) it(`one read only after the person edited is kept beside their words, not in place of them, and saving keeps it${isSaved ? ', also once they saved' : ''}`, async () => {
      const { it: device, kept, open } = await left(isSaved ? 6 : 3); // six: past the save
      const source = await open();
      const ch = served(source);
      edit(source, 'Second', 'Newer', 'p2');
      await wait(1);
      assert.doesNotMatch(kept(), /Newer/, 'nothing is written over what was not read');
      if (isSaved) assert.equal((await source.save()).status, 'saved');
      assert.equal(ch.waiting('aside-draft'), undefined);
      await wait(isSaved ? 300_000 : 22_000);
      const aside = ch.waiting('aside-draft');
      assert.deepEqual([said(source), aside.reason, /Mine paragraph/.test(aside.text)], ['First paragraph.', 'late', true]);
      assert.deepEqual([plainText(source.getState().doc.blocks[2].runs), source.getState().canUndo], ['Newer paragraph.', true]);
      await source.save();
      await wait(1);
      assert.match(kept(), /Mine paragraph/);
      ch.emit({ t: 'answer', kind: 'aside-draft', id: aside.id, answer: 'discard' });
      await wait(1);
      assert.equal(device.store.size, 0);
    });

    it('a source made alone, which opens no draft, does not write over one either', async () => {
      const { it: device, kept } = await left(0);
      const source = createJinshuSource({ key: 'w3', defaultDoc: lesson(), storage: device.storage });
      edit(source, 'Second', 'Newer', 'p2');
      await wait(1);
      assert.deepEqual([/Mine paragraph/.test(kept()), /Newer/.test(kept()), asideOf(source).reason], [true, true, 'late']);
    });

    it('what is kept and is no draft at all is shown as it is, not dropped', async () => {
      const it = kv();
      for (const [kept, words] of [['Half a dr', /Half a dr/], [{ doc: { text: 'Old words' } }, /Old words/]]) {
        it.store.set('jinshu:draft:w3', kept);
        const source = await createJinshuSources(() => ({ storage: it.storage, load })).open('w3');
        assert.deepEqual([said(source), asideOf(source).reason], ['First paragraph.', 'invalid']);
        assert.match(served(source).waiting('aside-draft').text, words);
        await wait(1);
        assert.match(JSON.stringify(it.store.get('jinshu:draft:w3')), words);
        await answerAside(source, 'discard');
        await wait(1);
      }
    });

    it('text typed where another window changed the words is kept aside when its window goes, and put in below on request', async () => {
      const it = kv();
      const source = await createJinshuSources(() => ({ storage: it.storage, load })).open('w3');
      const base = source.getState().revision;
      const [mine, other] = [served(source), served(source)];
      mine.emit({ t: 'typing', typed: typed('Mine. ', base) });
      send(other, 'b', typed('Theirs. ', base));
      await wait(1);
      const crashed = kvOf(new Map(structuredClone([...it.store])));
      await mine.close();
      const next = await createJinshuSources(() => ({ storage: crashed, load })).open('w3');
      for (const [how, now] of [['the window was cut off', source], ['the app was', next]]) {
        const ch = how.startsWith('the w') ? other : served(now);
        const aside = ch.waiting('displaced-edit');
        assert.deepEqual([said(now), aside.text.trim()], ['Theirs. First paragraph.', 'Mine. First paragraph.'], how);
        ch.emit({ t: 'answer', kind: 'displaced-edit', id: aside.id, answer: 'insert' });
        assert.deepEqual(now.getState().doc.blocks.map(b => plainText(b.runs)), ['Week 3', 'Theirs. First paragraph.', 'Mine. First paragraph.', 'Second paragraph.'], how);
        assert.equal(asideOf(now), undefined);
      }
    });

    it('of two windows typing in one place as the app is cut off, one goes in and the other is kept aside; the title counts as a place', async () => {
      const title = text => ({ ops: [{ op: 'set-meta', title: text }] });
      for (const [what, a, b, read] of [
        ['a paragraph', typed('A. '), typed('B. '), said],
        ['two paragraphs', typed('A. '), typed('B. ', undefined, 'p2'), said],
        ['the title', title('A. Week'), title('B. Week'), source => source.getState().doc.title],
      ]) {
        const it = kv();
        const source = await createJinshuSources(() => ({ storage: it.storage, load })).open('w3');
        served(source).emit({ t: 'typing', typed: { ...a, base: source.getState().revision } });
        served(source).emit({ t: 'typing', typed: { ...b, base: source.getState().revision } });
        await wait(1);
        const next = await createJinshuSources(() => ({ storage: kvOf(it.store), load })).open('w3');
        assert.match(read(next), /^A\. /, what);
        const aside = served(next).waiting('displaced-edit');
        if (what === 'two paragraphs') assert.deepEqual([aside, plainText(findBlockById(next.getState().doc, 'p2').runs)], [undefined, 'B. Second paragraph.']);
        else assert.match(aside.text, /^B\. /, what);
      }
    });

    it('a refused batch is kept until its page has the words elsewhere, or lets them go', async () => {
      const it = kv();
      const source = await createJinshuSources(() => ({ storage: it.storage, load })).open('w3');
      const base = source.getState().revision;
      const kept = async () => (await wait(1), /Mine/.test(JSON.stringify([...it.store.values()])));
      const [mine, other] = [served(source), served(source)];
      send(other, 'b1', typed('Theirs. ', base));
      send(mine, 'b2', typed('Mine. ', base));
      assert.equal(await kept(), true);
      assert.equal(asideOf(source), undefined, 'while the page shows them itself');
      mine.emit({ t: 'lost', id: 'b2' });
      assert.equal(await kept(), false);
      // Words the page alone has, their block gone. It closes, and comes back on another channel.
      const lost = { t: 'lost', id: 'l1', text: { blocks: [paragraph('Mine too.')], after: 'p1' } };
      mine.emit(lost);
      await mine.close();
      assert.deepEqual([await kept(), other.waiting('displaced-edit').text.trim()], [true, 'Mine too.']);
      const again = served(source);
      again.emit(lost);
      assert.deepEqual([await kept(), other.waiting('displaced-edit')], [true, undefined], 'one notice, not two');
      again.emit({ t: 'lost', id: 'l1' });
      assert.equal(await kept(), false);
    });

    it('what is typed while a document is on its way is not replaced by it', async () => {
      const theirs = createDocument({ blocks: [paragraph('Theirs.', { id: 'p1' })] });
      const conflict = async (source, ch) => {
        await source.save();
        ch.emit({ t: 'answer', kind: 'conflict', id: ch.waiting('conflict').id, answer: 'copy' });
      };
      for (const [what, start, slow, then] of [
        ['a copy for a save conflict', conflict, 'saveAs', ({ source, ch, copies }) => {
          assert.deepEqual([ch.refused(), copies, source.getState().saveStatus], [['copy'], [false], 'conflict']);
        }],
        ['going back from a restored draft', (source, ch) => ch.emit({ t: 'answer', kind: 'restored-draft', id: restoredOf(source).id, answer: 'discard' }), 'load', ({ source }) => {
          assert.ok(restoredOf(source), 'still asked');
        }],
        ['loading again', source => void source.refresh({ discardEdits: true }), 'load', ({ source }) => {
          assert.equal(conflictOf(source).remoteDoc.blocks[0].id, 'p1');
        }],
      ]) {
        const { it: device } = await left(0);
        const copies = [];
        let isSlow = false;
        const slowly = name => async () => void (isSlow && name === slow && (await wait(50)));
        const source = await createJinshuSources(() => ({
          storage: { ...device.storage },
          load: async () => (await slowly('load')(), isSlow ? { doc: theirs, version: 'v2' } : load()),
          save: async () => ({ status: 'conflict', remoteDoc: theirs, remoteVersion: 'v2' }),
          saveAs: async ({ text }) => (copies.push(/Later/.test(text)), await slowly('saveAs')(), { status: 'saved' }),
        })).open('w3');
        await wait(5);
        isSlow = true;
        const ch = served(source);
        await start(source, ch);
        await wait(10);
        edit(source, 'Mine', 'Later');
        await wait(60);
        assert.equal(said(source), 'Later paragraph.', what);
        assert.match(JSON.stringify([...device.store.values()]), /Later/, what);
        then({ source, ch, copies });
      }
    });

    it('loading again keeps unsaved changes, beside the stored document when that changed; told to give them up it does, and undo brings them back', async () => {
      let stored = lesson();
      const source = createJinshuSource({ key: 'w3', defaultDoc: lesson(), load: async () => ({ doc: stored, version: stored.title }) });
      edit(source, 'First', 'Mine');
      await loadFirst(source);
      assert.deepEqual([said(source), source.getState().saveStatus], ['Mine paragraph.', 'dirty']);
      stored = { ...lesson(), title: 'Theirs' };
      await loadFirst(source);
      assert.deepEqual([said(source), conflictOf(source).remoteDoc.title], ['Mine paragraph.', 'Theirs']);
      await source.refresh({ discardEdits: true });
      assert.deepEqual([said(source), source.getState().saveStatus], ['First paragraph.', 'saved']);
      source.undo();
      assert.deepEqual([said(source), source.getState().saveStatus], ['Mine paragraph.', 'dirty']);
    });

    it('a stored file that is no document opens nowhere, is not written, and its page is told which it is', async () => {
      for (const answer of [{ text: '{"blocks": [' }, { text: '{}' }]) {
        const saves = [];
        const sources = createJinshuSources(() => ({ load: async () => ({ ...answer, version: 'v1' }), save: async req => (saves.push(req), { status: 'saved', version: 'v2' }) }));
        await assert.rejects(sources.open('w3'), { code: 'E_INVALID_DATA' });
        const closes = [];
        sources.serve({ doc: 'w3' }, { ...fakeChannel(), close: reason => closes.push(reason.code) });
        await wait(1);
        assert.deepEqual([closes, saves, sources.peek('w3')], [['E_INVALID_DATA'], [], undefined], JSON.stringify(answer));
      }
    });

    it('what a JSON heading holds and does not show is written back as it was, and what cannot stay is told on loading', async () => {
      const marked = [{ text: 'Limits ' }, { text: 'in', bold: true }, { text: ' H' }, { text: '2', script: 'sub' }, { text: 'O' }];
      const stored = {
        version: 1,
        blocks: [
          { id: 'h', type: 'heading', level: 2, runs: marked },
          { id: 'q', type: 'callout', tone: 'info', blocks: [{ id: 'hq', type: 'heading', level: 3, runs: marked }, { id: 'p1', type: 'paragraph', runs: [{ text: 'First.' }] }] },
          { id: 'two', type: 'heading', level: 2, runs: [{ text: 'One' }, { break: true }, { text: 'two' }] },
          { id: 'l', type: 'list', style: 'bullet', items: [{ id: 'i', runs: [{ text: 'Done' }], checked: true }] },
          { id: 'c', type: 'paragraph', runs: [{ text: 'npm', code: true, highlight: 'accent' }] },
        ],
      };
      const saves = [];
      const source = createJinshuSource({ key: 'w3', load: async () => ({ text: JSON.stringify(stored), version: 'v1' }), save: async ({ text }) => (saves.push(JSON.parse(text)), { status: 'saved', version: `v${saves.length + 1}` }) });
      await loadFirst(source);
      assert.deepEqual(source.getState().problems.map(p => [p.severity, p.id, /spaces|checked|highlight/.exec(p.message)?.[0]]), [['warning', 'two', 'spaces'], ['warning', 'l', 'checked'], ['warning', 'c', 'highlight']]);
      const change = (...ops) => assert.deepEqual(applyBatch(source, { batchId: `b${ops[0].op}${ops[0].id}`, origin: PERSON, base: source.getState().revision, ops }).problems.filter(p => p.severity === 'error'), []);
      change({ op: 'edit', id: 'p1', find: 'First', replace: 'Mine' });
      change({ op: 'set-type', id: 'h', type: 'heading', level: 1 });
      change({ op: 'delete', id: 'hq' });
      source.undo();
      await source.save();
      const [h, q, two] = saves[0].blocks;
      assert.deepEqual([h.level, h.runs, q.blocks[0].runs, two.runs], [1, marked, marked, [{ text: 'One two' }]]);
      change({ op: 'edit', id: 'h', find: 'Limits', replace: '<b>Bounds</b>' });
      assert.deepEqual(source.getState().doc.blocks[0].runs, [{ text: 'Bounds ' }, ...marked.slice(1)], 'only what is written new goes without');
    });

    it('Markdown another source left half typed is set aside word for word, a line of many sections too', async () => {
      const it = kv();
      const long = '連絡先'.repeat(7200);
      const doc = createDocument({ blocks: [paragraph(long, { id: 'p1' }), paragraph('Next', { id: 'p2' })] });
      const open = () => createJinshuSources(() => ({ storage: it.storage, load: async () => ({ doc, version: 'v1' }), save: async () => ({ status: 'saved', version: 'v2' }) })).open('w3');
      const [a, b] = [await open(), await open()];
      const page = fakeChannel();
      serveOn(a, { role: 'editor' }, page);
      page.emit({ t: 'source', action: 'open' });
      const { session, sections: [first, ...rest] } = page.sent.findLast(m => m.t === 'source');
      assert.ok(rest.length > 0);
      page.emit({ t: 'source', action: 'write', session, sections: [{ ...first, text: `West ${first.text}` }] });
      await wait(1);
      edit(b, 'Next', 'Then', 'p2');
      await wait(1);
      assert.ok(asideOf(b).doc.blocks.some(block => block.code?.includes(`West ${long}\n\nNext`)));
    });

    it('two sources on one storage keep each other\'s draft, say so, and do not pile up copies', async () => {
      const it = kv();
      const open = () => createJinshuSources(() => ({ storage: it.storage, load, save: async () => ({ status: 'saved', version: 'v2' }) })).open('w3');
      const [a, b] = [await open(), await open()];
      const wordsIn = value => ['Ada', 'Bo', 'Ada2', 'Bo2'].filter(word => new RegExp(`${word}\\b`).test(JSON.stringify(value) ?? ''));
      edit(a, 'First', 'Ada');
      await wait(1);
      edit(b, 'First', 'Bo');
      await wait(1);
      assert.deepEqual([asideOf(b).reason, wordsIn(asideOf(b))], ['elsewhere', ['Ada']]);
      assert.deepEqual(wordsIn([...it.store.values()]), ['Ada', 'Bo']);
      edit(a, 'Ada', 'Ada Ada2');
      await wait(1);
      edit(b, 'Bo', 'Bo Bo2');
      await wait(1);
      assert.deepEqual([wordsIn(asideOf(a)), wordsIn(asideOf(b))], [['Bo'], ['Ada', 'Ada2']]);
      assert.equal(it.store.get('jinshu:draft:w3').asides.length, 1);
      // Saving clears its own draft, not the other's; and once the other's is discarded nothing is left.
      await b.save();
      await wait(1);
      assert.deepEqual(wordsIn([...it.store.values()]), ['Ada', 'Ada2']);
      const next = await open();
      assert.deepEqual([said(next), wordsIn(asideOf(next))], ['First paragraph.', ['Ada', 'Ada2']]);
      await answerAside(next, 'discard');
      await wait(1);
      assert.equal(it.store.size, 0);
    });

    it('of two windows typing in one place, both texts are kept aside when another app takes the draft over', async () => {
      for (const [what, b, kept] of [
        ['one paragraph', typed('Bob. '), ['Ada. First paragraph.', 'Second paragraph.', 'Bob. First paragraph.']],
        ['two paragraphs', typed('Bob. ', undefined, 'p2'), ['Ada. First paragraph.', 'Bob. Second paragraph.']],
      ]) {
        const it = kv();
        const open = () => createJinshuSources(() => ({ storage: it.storage, load })).open('w3');
        const [mine, other] = [await open(), await open()];
        served(mine).emit({ t: 'typing', typed: typed('Ada. ', mine.getState().revision) });
        served(mine).emit({ t: 'typing', typed: { ...b, base: mine.getState().revision } });
        await wait(1);
        edit(other, 'Second', 'Theirs', 'p2');
        await wait(1);
        const next = await open();
        const [{ doc }, aside] = [next.getState(), asideOf(next)];
        assert.match(plainText(findBlockById(doc, 'p2').runs), /^Theirs/, what);
        const { blocks } = aside.doc;
        assert.deepEqual(blocks.map(b => plainText(b.runs)), ['Week 3', ...kept], what);
        assert.equal(new Set(blocks.map(b => b.id)).size, blocks.length, what);
      }
    });

    it('a suggestion that waits follows what was typed as the app was cut off', async () => {
      for (const format of ['json', 'markdown']) {
        const it = kv();
        const open = () => createJinshuSources(() => ({ format, storage: it.storage, load })).open('w3');
        const source = await open();
        const id = source.getState().doc.blocks.find(b => /First/.test(JSON.stringify(b))).id;
        const { suggestionId } = applyBatch(source, { batchId: 's', origin: { kind: 'agent', id: 'a' }, base: source.getState().revision, mode: 'suggest', ops: [{ op: 'edit', id, find: 'First', replace: 'Opening' }] });
        served(source).emit({ t: 'typing', typed: typed('My ', source.getState().revision, id) });
        await wait(1);
        const next = await open();
        next.answerSuggestion(suggestionId, 'accept');
        assert.equal(plainText(findBlockById(next.getState().doc, id).runs), 'My Opening paragraph.', format);
      }
    });

    it('Markdown of thousands of quotes, lists or brackets in each other opens with all its words, and one edit leaves the rest as it was', async () => {
      const deep = 5_000;
      for (const nest of [`${'>'.repeat(deep)} Quoted.`, `${'- '.repeat(deep)}Item.`, `${'> 1. '.repeat(deep / 2)}Both.`, `${'['.repeat(deep)}Link${']'.repeat(deep)}`]) {
        const text = `Original words.\n\n${nest}\n\nThe end.\n`;
        const source = createJinshuSource({ key: 'w3', format: 'markdown', load: async () => ({ text, version: 'v1' }) });
        await loadFirst(source);
        assert.equal(source.file(), text);
        edit(source, 'Original', 'My', source.getState().doc.blocks[0].id);
        assert.equal(source.file(), text.replace('Original', 'My'), nest.slice(0, 12));
      }
    });
  });

  const long = () => createDocument({ blocks: Array.from({ length: 400 }, (_, i) => paragraph(`First ${i} ${'and more words '.repeat(10)}`, { id: `p${i}` })) });
  /** The document as the next run opens it. */
  const reopened = async storage => (await createJinshuSources(() => ({ storage, load: async () => ({ doc: long(), version: 'v1' }) })).open('w3')).getState();

  it('in a long document each edit writes what changed, and the next run opens the last of them', async () => {
    const it = kv();
    const sizes = [];
    const storage = { ...it.storage, set: async (k, v) => { if (typeof v === 'object') sizes.push(JSON.stringify(v).length); it.store.set(k, structuredClone(v)); } };
    const source = createJinshuSource({ key: 'w3', defaultDoc: long(), storage });
    const run = ops => applyBatch(source, { batchId: `b${Math.random()}`, origin: PERSON, base: source.getState().revision, ops });
    const steps = [
      i => [{ op: 'edit', id: `p${i}`, find: 'First', replace: 'One' }],
      i => [{ op: 'split', id: `p${i}`, at: 3, newId: `s${i}` }],
      i => [{ op: 'delete', id: `p${i}` }],
      i => [{ op: 'move', id: `p${i}`, to: { start: 'doc' } }],
      i => [{ op: 'set-meta', title: `Title ${i}` }],
    ];
    for (let i = 0; i < 30; i++) {
      assert.deepEqual(run(steps[i % 5](i * 3 + 1)).problems, []);
      await wait(1);
      assert.deepEqual((await reopened(kvOf(it.store))).doc, source.getState().doc, `after step ${i}`);
    }
    const [whole, ...later] = sizes;
    assert.ok(whole > 60_000 && Math.max(...later) < whole / 4, `${whole} at first, then at most ${Math.max(...later)}`);
    // Once the changes come to more than the document, the whole draft goes once more and the changes start over.
    for (let times = 0; times < 5 && sizes.at(-1) < whole * 0.9; times++) {
      run(source.getState().doc.blocks.slice(0, 100).map(b => ({ op: 'text', target: { blockId: b.id }, from: 0, to: 0, insert: [{ text: 'X' }] })));
      await wait(1);
    }
    assert.ok(sizes.at(-1) > whole * 0.9);
    sizes.length = 0;
    run([{ op: 'edit', id: 'p398', find: 'First', replace: 'Last' }]);
    await wait(1);
    assert.ok(sizes[0] < 2_000, `${sizes[0]} after a whole one`);
    assert.deepEqual((await reopened(kvOf(it.store))).doc, source.getState().doc);
  });

  it('changes left from an older draft are not taken for changes to this one, and saving clears both', async () => {
    const it = kv();
    const source = createJinshuSource({ key: 'w3', defaultDoc: long(), storage: it.storage, save: async () => ({ status: 'saved', version: 'v2' }) });
    edit(source, 'First', 'One');
    await wait(1);
    edit(source, 'One', 'Two');
    await wait(1);
    it.store.set('jinshu:draft:w3', { ...it.store.get('jinshu:draft:w3'), stamp: 'another' });
    assert.match(plainText((await reopened(kvOf(it.store))).doc.blocks[1].runs), /^One 1/);
    await source.save();
    await wait(1);
    assert.deepEqual([...it.store.keys()], []);
  });

  it('text still in a field is kept as it is typed, and is in the draft the next run opens', async () => {
    const it = kv();
    const source = createJinshuSource({ key: 'w3', defaultDoc: long(), storage: it.storage });
    const ch = fakeChannel();
    serveOn(source, { doc: 'w3', role: 'editor' }, ch);
    const typing = text => ch.emit({ t: 'typing', typed: { base: source.getState().revision, ops: [{ op: 'text', target: { blockId: 'p1' }, from: 0, to: 5, insert: [{ text }] }] } });
    typing('Half a');
    typing('Half a thought');
    await wait(5);
    assert.match(said(source), /^First/, 'in no document yet');
    assert.match(plainText((await reopened(kvOf(it.store))).doc.blocks[1].runs), /^Half a thought 1/);
    ch.emit({ t: 'flushed' });
    await wait(5);
    assert.deepEqual([...it.store.keys()], [], 'taken back: nothing is left to keep');
  });

  it('a page cut off while typing leaves its text in the document, once', async () => {
    const source = createJinshuSource({ key: 'w3', defaultDoc: lesson() });
    const typed = { base: source.getState().revision, ops: [{ op: 'text', target: { blockId: 'p1' }, from: 0, to: 5, insert: [{ text: 'Second' }] }] };
    const cut = fakeChannel();
    serveOn(source, { doc: 'w3', role: 'editor' }, cut);
    cut.emit({ t: 'typing', typed });
    await cut.close();
    assert.equal(said(source), 'Second paragraph.');
    const left = fakeChannel();
    serveOn(source, { doc: 'w3', role: 'editor' }, left);
    const next = { base: source.getState().revision, ops: [{ op: 'text', target: { blockId: 'p1' }, from: 0, to: 0, insert: [{ text: 'A ' }] }] };
    left.emit({ t: 'typing', typed: next });
    left.emit({ t: 'ops', batch: { batchId: 'x', origin: PERSON, mode: 'direct', ...next } });
    await left.close();
    assert.equal(said(source), 'A Second paragraph.');
  });
});

describe("saveMode: 'auto' after a failed save", () => {
  it('tries again by itself, and shows the app’s own words but not the raw error', async t => {
    let calls = 0;
    const source = createJinshuSource({
      key: 'w3',
      defaultDoc: lesson(),
      saveMode: 'auto',
      save: async () => (++calls === 1 ? { status: 'failed', error: 'ENOTFOUND', notice: 'The server is busy' } : { status: 'saved', version: 'v2' }),
    });
    applyBatch(source, { batchId: 'e', origin: PERSON, base: source.getState().revision, ops: [{ op: 'edit', id: 'p1', find: 'First', replace: 'Mine' }] });
    await wait(1650);
    const { saveStatus, saveNotice, savePlanned } = source.getState();
    assert.deepEqual([calls, saveStatus, saveNotice, savePlanned], [1, 'failed', 'The server is busy', true]);
    await wait(5200);
    assert.deepEqual([calls, source.getState().saveStatus, source.getState().savePlanned], [2, 'saved', false]);
  });
});

describe('loading a document with repeated ids', () => {
  it('serves it with each id once, so an edit to either block lands', () => {
    const defaultDoc = { version: 1, blocks: [{ id: 'p', type: 'paragraph', runs: [{ text: 'one' }] }, { id: 'p', type: 'paragraph', runs: [{ text: 'two' }] }] };
    const source = createJinshuSource({ key: 'dup', defaultDoc });
    const { doc, problems } = source.getState();
    assert.equal(doc.blocks[0].id, 'p');
    assert.notEqual(doc.blocks[1].id, 'p');
    assert.deepEqual(problems.filter(p => p.severity === 'error'), []);
    const second = doc.blocks[1].id;
    const res = applyBatch(source, { batchId: 'b1', origin: { kind: 'person', id: 'me' }, base: source.getState().revision, mode: 'direct', ops: [{ op: 'edit', id: second, find: 'two', replace: 'deux' }] });
    assert.deepEqual(res.problems.filter(p => p.severity === 'error'), []);
    assert.equal(plainText(source.getState().doc.blocks[1].runs), 'deux');
    assert.equal(plainText(source.getState().doc.blocks[0].runs), 'one');
  });
});

describe('an agent’s writing that ends too early', () => {
  const AGENT = { kind: 'agent', id: 'helper', label: 'Helper' };
  const open = options => {
    const source = createJinshuSource({ key: 'cut', defaultDoc: createDocument({ blocks: [paragraph('Start', { id: 'p' })] }), ...options });
    const channel = fakeChannel();
    serveOn(source, { doc: 'cut', role: 'editor' }, channel);
    return { source, ended: () => channel.sent.filter(m => m.t === 'stream' && m.status !== 'streaming') };
  };

  it('cut off inside a tag, it keeps what stopping it would have kept, and the page is told', () => {
    for (const tail of ['<p>Second, ha', '<p>Second.</p><h2 lev', '<p>Second.</p><p>Third <b>bo']) {
      const kept = how => {
        const { source, ended } = open();
        const writer = agentAs(source, AGENT);
        writer.read();
        const stream = writer.stream({ at: { after: 'p' }, mode: 'direct' });
        stream.push('<p>First.</p>');
        stream.push(tail);
        const result = stream[how]();
        const [sug] = suggestionsOf(source);
        assert.equal(result.suggestionId, sug.id, how);
        return { texts: opsOf(sug)[0].blocks.map(b => plainText(b.runs)), at: opsOf(sug)[0].at, ended: ended(), result };
      };
      const [stopped, cut] = [kept('abort'), kept('finish')];
      assert.deepEqual(cut.texts, stopped.texts, tail);
      assert.equal(cut.texts[0], 'First.');
      assert.ok(cut.result.problems.length > 0, 'the app hears why');
      assert.deepEqual(cut.ended.map(({ streamId, ...m }) => m), [{ t: 'stream', status: 'failed', origin: AGENT, suggestionId: cut.result.suggestionId }]);
      assert.deepEqual(stopped.ended.map(m => m.status), ['canceled']);
    }
  });

  it('with nothing readable in it, or refused at the end, the page is told as well', () => {
    const { source, ended } = open();
    const empty = agentAs(source, AGENT).stream({ at: { end: 'doc' }, mode: 'direct' });
    empty.push('<p');
    empty.finish();
    assert.deepEqual(ended().map(m => [m.status, m.suggestionId]), [['failed', undefined]]);

    const strict = open({ validateBatch: () => [{ code: 'REJECTED', severity: 'error', message: 'No' }] });
    const refused = agentAs(strict.source, AGENT).stream({ at: { end: 'doc' }, mode: 'direct' });
    refused.push('<p>Words</p>');
    assert.equal(refused.finish().problems[0].message, 'No');
    assert.deepEqual(strict.ended().map(m => [m.status, m.suggestionId]).at(-1), ['failed', undefined]);
    assert.deepEqual(source.getState().activities, []);
  });
});

describe('a document from a newer version', () => {
  const newer = { version: 9, title: 'Later', blocks: [paragraph('From later', { id: 'p' })] };

  it('opens to read only: edits say why, and nothing is written over it', async () => {
    let saves = 0;
    const sources = createJinshuSources(() => ({ load: async () => ({ doc: newer, version: 'v1' }), save: async () => (saves++, { status: 'saved', version: 'v2' }), agentSave: 'allow' }));
    const source = await sources.open('n');
    const { doc, readOnly, problems } = source.getState();
    assert.equal(plainText(doc.blocks[0].runs), 'From later');
    assert.equal(readOnly, true);
    assert.equal(problems[0].code, 'VERSION');
    const edit = applyBatch(source, { batchId: 'b', origin: PERSON, base: source.getState().revision, ops: [{ op: 'delete', id: 'p' }] });
    assert.equal(edit.problems[0].code, 'VERSION');
    assert.match(edit.problems[0].message, /version 9.*newer/);
    assert.deepEqual(await source.save(), { status: 'refused', reason: 'read-only' });
    assert.equal((await agentAs(source, { kind: 'agent', id: 'a' }).requestSave()).reason, 'read-only');
    assert.equal(saves, 0);
  });

  it('is editable again once the stored one is', async () => {
    let stored = { doc: newer, version: 'v1' };
    const source = createJinshuSource({ key: 'n', load: async () => stored });
    const channel = fakeChannel();
    await loadFirst(source);
    serveOn(source, { doc: 'n', role: 'editor' }, channel);
    assert.equal(channel.sent.find(m => m.t === 'snapshot').policy.readOnly, true);
    stored = { doc: createDocument({ blocks: [paragraph('Now', { id: 'p' })] }), version: 'v2' };
    await loadFirst(source);
    assert.equal(source.getState().readOnly, false);
    assert.equal(channel.sent.filter(m => m.t === 'snapshot').at(-1).policy.readOnly, undefined);
  });
});

describe('what the app answers and asks for', () => {
  const doc = createDocument({ blocks: [paragraph('Real work', { id: 'p' })] });
  const edit = source => applyBatch(source, { batchId: `b${Math.random()}`, origin: PERSON, base: source.getState().revision, ops: [{ op: 'insert', at: { end: 'doc' }, blocks: [paragraph('More')] }] });

  it('a `load` that answers something else opens nothing, and says what it must answer', async () => {
    const wrong = [undefined, 'text', 42, [], {}, { version: 'v1' }, { document: doc, version: 'v1' }, { doc, version: 7 }, { doc }, { doc: JSON.stringify(doc), version: 'v1' }, { doc: { blocks: {} }, version: 'v1' }, { doc: [], version: 'v1' }, { text: doc, version: 'v1' }, { ok: true, data: { doc, version: 'v1' } }, { doc, version: 'v1', readOnly: 'yes' }];
    for (const answer of wrong) {
      let saves = 0;
      const sources = createJinshuSources(() => ({ load: async () => answer, save: async () => (saves++, { status: 'saved', version: 'v2' }) }));
      await assert.rejects(sources.open('k'), /^TypeError: Jinshu: `load` must answer \{ doc, version \} or \{ text, version \}/, JSON.stringify(answer));
      assert.equal(sources.peek('k'), undefined, 'nothing to save');
      const channel = fakeChannel();
      let closed;
      channel.close = reason => { closed = reason; };
      sources.serve({ doc: 'k', role: 'editor' }, channel);
      await wait(0);
      assert.match(closed.message, /`load`/);
      assert.deepEqual(channel.sent, []);
      assert.equal(saves, 0);
    }
  });

  it('a stored text that is no document opens nothing either; an empty one is a new document', async () => {
    for (const text of ['not json', '{}', '[]', 'null', '"x"', '{"blocks":3}']) {
      await assert.rejects(createJinshuSources(() => ({ load: async () => ({ text, version: 'v1' }) })).open('k'), /The stored file/, text);
    }
    for (const format of ['json', 'markdown']) {
      const source = await createJinshuSources(() => ({ format, load: async () => ({ text: '', version: '' }) })).open('k');
      assert.equal(source.getState().doc.blocks.length, 1);
      assert.equal(edit(source).problems.length, 0);
    }
  });

  it('null says there is no such document', async () => {
    const sources = createJinshuSources(() => ({ load: async () => null }));
    const channel = fakeChannel();
    let closed;
    channel.close = reason => { closed = reason; };
    sources.serve({ doc: 'k' }, channel);
    await wait(0);
    assert.equal(closed.code, 'E_NOT_FOUND');
    assert.equal(closed.data.missing, 'not-found');
  });

  it('with a template, null from `load` starts a new document from it, which keeps its draft and is stored by its first save', async () => {
    const template = { id: 't', doc: createDocument({ blocks: [paragraph('Goal?', { id: 'goal' })] }), slots: { goal: { blockId: 'goal', kind: 'inline', description: 'The goal' } } };
    const kept = new Map();
    const storage = { get: async key => kept.get(key), set: async (key, value) => void kept.set(key, structuredClone(value)), delete: async key => void kept.delete(key) };
    let stored = null;
    const bases = [];
    const open = () => createJinshuSources(() => ({
      template, storage,
      load: async () => stored,
      getVersion: async () => (stored ? { version: stored.version } : { missing: 'not-found' }),
      save: async ({ doc, baseVersion }) => { bases.push(baseVersion); stored = { doc, version: 'v1' }; return { status: 'saved', version: 'v1' }; },
    })).open('k');
    const text = source => plainText(source.getState().doc.blocks[0].runs);

    const source = await open();
    assert.deepEqual([text(source), (await source.refresh()).status, source.getState().missing], ['Goal?', 'unchanged', undefined]);
    applyBatch(source, { batchId: 'b', origin: { kind: 'person', id: 'me' }, base: source.getState().revision, ops: [{ op: 'edit', id: 'goal', find: 'Goal?', replace: 'Ship.' }] });
    await wait(2000);
    const again = await open();
    await wait(0);
    assert.deepEqual([text(again), again.getState().missing, again.getState().saveError], ['Ship.', undefined, undefined]);
    assert.equal((await again.save()).status, 'saved');
    assert.deepEqual([bases, text(await open())], [[''], 'Ship.']);
    stored = null;
    assert.equal((await again.refresh()).status, 'missing', 'a stored one that is gone was deleted');
  });

  it('with a template, a deleted document whose draft is here says it is gone; discarding the draft starts a new one, which saves, and undo has the words', async () => {
    const template = { id: 't', doc: createDocument({ blocks: [paragraph('Goal?', { id: 'goal' })] }), slots: {} };
    const nothing = { answered: async () => null, named: async () => ({ missing: 'not-found' }), thrown: async () => { throw Object.assign(new Error('gone'), { code: 'E_NOT_FOUND' }); } };
    for (const [name, none] of Object.entries(nothing)) {
      const kept = new Map();
      const storage = { get: async key => kept.get(key), set: async (key, value) => void kept.set(key, structuredClone(value)), delete: async key => void kept.delete(key) };
      let stored = null;
      const open = () => createJinshuSources(() => ({
        template, storage,
        load: async () => stored ?? none(),
        save: async ({ doc, baseVersion }) => (baseVersion === (stored?.version ?? '') ? ((stored = { doc, version: `${baseVersion}+` }), { status: 'saved', version: stored.version }) : { status: 'missing' }),
      })).open('k');
      const text = source => plainText(source.getState().doc.blocks[0].runs);
      const write = (source, from, to) => applyBatch(source, { batchId: to, origin: { kind: 'person', id: 'me' }, base: source.getState().revision, ops: [{ op: 'edit', id: 'goal', find: from, replace: to }] });

      const first = await open();
      assert.equal(text(first), 'Goal?', name);
      write(first, 'Goal?', 'Ship.');
      assert.equal((await first.save()).status, 'saved');
      write(first, 'Ship.', 'Ship it.');
      await wait(2000);
      stored = null;
      const again = await open();
      await wait(0);
      assert.deepEqual([text(again), again.getState().missing, (await again.save()).status], ['Ship it.', 'not-found', 'missing'], name);
      assert.deepEqual(await again.answerRestoredDraft(restoredOf(again).id, 'discard'), { status: 'settled' });
      assert.deepEqual([text(again), again.getState().missing, again.getState().saveStatus], ['Goal?', undefined, 'saved'], name);
      again.undo();
      assert.equal(text(again), 'Ship it.');
      assert.equal((await again.save()).status, 'saved');
      assert.equal(plainText(stored.doc.blocks[0].runs), 'Ship it.');
    }
  });

  it('a wrong answer while a document is open leaves it as it is, and shows as a failure', async () => {
    let answer = { doc, version: 'v1' };
    const source = await createJinshuSources(() => ({ load: async () => answer, getVersion: async () => ({ version: answer?.version ?? 'v9' }) })).open('k');
    answer = { data: doc, version: 'v2' };
    assert.equal((await source.refresh()).status, 'failed');
    assert.match(source.getState().checkError, /`load`/);
    assert.equal(plainText(source.getState().doc.blocks[0].runs), 'Real work');
    await assert.rejects(loadFirst(source), /`load`/);
    assert.equal(plainText(source.getState().doc.blocks[0].runs), 'Real work');
    const probing = createJinshuSource({ key: 'k', load: async () => ({ doc, version: 'v1' }), getVersion: async () => 'v2' });
    assert.equal((await probing.refresh()).status, 'failed');
    assert.match(probing.getState().checkError, /`getVersion` must answer/);
  });

  it('a `save` that answers something else has not saved, and says what it must answer', async () => {
    const wrong = [undefined, null, true, 'v2', { ok: true }, { status: 'ok', version: 'v2' }, { status: 'saved' }, { status: 'saved', version: 2 }, { status: 'conflict' }, { status: 'conflict', remoteVersion: 'v2' }, { status: 'conflict', remoteText: '{}' }, { status: 'conflict', remoteVersion: 'v2', remoteDoc: 'x' }];
    for (const answer of wrong) {
      const source = createJinshuSource({ key: 'k', defaultDoc: doc, save: async () => answer });
      edit(source);
      const result = await source.save();
      assert.equal(result.status, 'failed', JSON.stringify(answer));
      assert.match(result.error, /^Jinshu: `save`/, JSON.stringify(answer));
      assert.deepEqual([source.getState().saveStatus, source.getState().saveError], ['failed', result.error]);
    }
    const plain = createJinshuSource({ key: 'k', defaultDoc: doc, save: async () => ({ status: 'failed', notice: 'Your storage is full' }) });
    edit(plain);
    assert.equal((await plain.save()).status, 'failed');
    assert.equal(plain.getState().saveNotice, 'Your storage is full');
  });

  it('a `conflict` says which one waits, and its id answers that one, however it was found', async () => {
    const theirs = createDocument({ blocks: [paragraph('Theirs', { id: 'p' })] });
    const bare = async () => ({ status: 'conflict' });
    for (const [how, find, save = bare] of [
      ['by a save that only says so: the stored document is read with `load`', source => source.save()],
      ['by a save that brings the stored document', source => source.save(), async () => ({ status: 'conflict', remoteVersion: 'v2', remoteDoc: theirs })],
      ['by a look at the store', source => source.refresh()],
      ['by a look that was to give up what is unsaved, with more typed since', source => {
        const looked = source.refresh({ discardEdits: true });
        edit(source);
        return looked;
      }],
      ['before: a save finds the question open', async source => {
        await source.refresh();
        return source.save();
      }],
      ['while an older one is being answered', async (source, store) => {
        void source.answerConflict((await source.save()).id, 'copy');
        store.version = 'v3';
        return source.refresh();
      }],
    ]) {
      const store = { doc, version: 'v1' };
      const source = await createJinshuSources(() => ({ load: async () => ({ ...store }), save, saveAs: () => new Promise(() => {}) })).open('k');
      Object.assign(store, { doc: theirs, version: 'v2' });
      edit(source);
      const result = await find(source, store);
      const waits = conflictOf(source);
      assert.deepEqual([result, waits?.remoteVersion], [{ status: 'conflict', id: waits?.id }, store.version], how);
      assert.deepEqual(await source.answerConflict(result.id, 'theirs'), { status: 'settled' }, how);
      assert.deepEqual([conflictOf(source), plainText(source.getState().doc.blocks[0].runs), source.getState().baseVersion], [undefined, 'Theirs', store.version], how);
    }
  });

  it('an answer that waits for a picture is for the draft it was given on, whatever takes that one’s place meanwhile', async () => {
    const words = d => d.blocks.map(block => block.src ?? plainText(block.runs));
    const version = (name, src) => createDocument({ blocks: [paragraph(name, { id: 'p' }), image(src, { id: 'i' })] });
    const picked = { t: 'media', action: 'files', files: [{ name: 'new.png', path: 'lx://temp/new', type: 'image/png', size: 9 }] };
    for (const [answer, media, copied, ...ways] of [
      ['copy', { at: { after: 'i' } }, ['Mine', 'https://a.example/1.png', 'https://up.example/new.png']],
      ['copy', { at: { after: 'i' }, replacingId: 'i' }, ['Mine', 'https://up.example/new.png']],
      ['mine', { at: { after: 'i' }, replacingId: 'i' }, undefined, 'discard'],
      ['save-as', { at: { after: 'i' } }, ['Mine', 'https://a.example/1.png', 'https://up.example/new.png']],
    ]) for (const replace of ways.length > 0 ? ways : ['theirs', 'load again']) {
      const what = `${answer}, then ${replace}`;
      const store = { doc: version('One', 'https://a.example/1.png'), version: 'v1' };
      const [copies, saves] = [[], []];
      let land;
      const device = new Map();
      const open = () => createJinshuSources(() => ({
        storage: { get: async k => structuredClone(device.get(k)), set: async (k, v) => void device.set(k, structuredClone(v)), delete: async k => void device.delete(k) },
        load: async () => ({ ...store }),
        save: async request => (saves.push(request), { status: 'saved', version: 'v4' }),
        saveAs: async request => (copies.push(words(request.doc)), { status: 'saved' }),
        media: { pick: async () => null, upload: () => new Promise(resolve => (land = () => resolve({ src: 'https://up.example/new.png' }))) },
      })).open('k');
      let source = await open();
      applyBatch(source, { batchId: 'b', origin: PERSON, base: source.getState().revision, ops: [{ op: 'edit', id: 'p', find: 'One', replace: 'Mine' }] });
      await wait(10);
      if (replace === 'discard') source = await open();
      const restored = restoredOf(source);
      const page = fakeChannel();
      serveOn(source, { role: 'editor' }, page);
      page.emit({ ...picked, ...media });
      Object.assign(store, { doc: version('Two', 'https://a.example/2.png'), version: 'v2' });
      const { id } = await source.refresh();
      const first = answer === 'save-as' ? source.saveAs() : source.answerConflict(id, answer);
      await wait(10);
      Object.assign(store, { doc: version('Three', 'https://a.example/3.png'), version: 'v3' });
      if (replace === 'theirs') await source.answerConflict((await source.refresh()).id, 'theirs');
      else if (replace === 'discard') assert.equal((await source.answerRestoredDraft(restored.id, 'discard')).status, 'settled', what);
      else await source.refresh({ discardEdits: true });
      land();
      const { status } = await first;
      assert.deepEqual([copies, saves], [copied ? [copied] : [], []], what);
      assert.equal(plainText(source.getState().doc.blocks[0].runs), 'Three', what);
      assert.equal(status, { copy: 'settled', mine: 'none-waiting', 'save-as': 'saved' }[answer], what);
    }
  });

  it('a copy is of what was open when it was asked for, also when the device gives a draft of an earlier run only then', async () => {
    const device = new Map();
    let read = async key => structuredClone(device.get(key));
    const copies = [];
    const open = () => createJinshuSources(() => ({
      storage: { get: key => read(key), set: async (key, value) => void device.set(key, structuredClone(value)), delete: async key => void device.delete(key) },
      load: async () => ({ doc: lesson(), version: 'v1' }),
      save: async () => ({ status: 'saved', version: 'v2' }),
      saveAs: async ({ doc }) => (copies.push(plainText(findBlockById(doc, 'p1').runs)), { status: 'saved' }),
    })).open('w3');
    const earlier = await open();
    applyBatch(earlier, { batchId: 'b', origin: PERSON, base: earlier.getState().revision, ops: [{ op: 'edit', id: 'p1', find: 'First', replace: 'Earlier' }] });
    await wait(10);
    read = async () => { throw new Error('locked'); };
    const source = await open();
    const page = fakeChannel();
    const { send } = page;
    page.send = msg => void (msg.t === 'flush' ? page.asked = msg.ask : send(msg));
    serveOn(source, { role: 'editor' }, page);
    const ready = Promise.withResolvers();
    read = async key => (await ready.promise, structuredClone(device.get(key)));
    await wait(60_000);
    const copied = source.saveAs();
    await wait(10);
    ready.resolve();
    await wait(10);
    assert.ok(restoredOf(source));
    page.emit({ t: 'flushed', ask: page.asked });
    assert.deepEqual([(await copied).status, copies], ['saved', ['First paragraph.']]);
  });

  it('a conflict that is none any more when the answer comes to it is settled, and the draft saved', async () => {
    const store = { doc, version: 'v1' };
    const source = await createJinshuSources(() => ({
      load: async () => ({ ...store }),
      save: async request => (request.baseVersion === store.version ? (Object.assign(store, { doc: request.doc, version: 'v4' }), { status: 'saved', version: 'v4' }) : { status: 'conflict' }),
    })).open('k');
    Object.assign(store, { doc: createDocument({ blocks: [paragraph('Theirs', { id: 'p' })] }), version: 'v2' });
    edit(source);
    const { id } = await source.save();
    // The other one wrote the same words.
    Object.assign(store, { doc: source.getState().doc, version: 'v3' });
    const [looked, answered] = await Promise.all([source.refresh(), source.answerConflict(id, 'mine')]);
    assert.deepEqual([looked.status, answered], ['unchanged', { status: 'settled' }]);
    assert.deepEqual([source.getState().saveStatus, conflictOf(source)], ['saved', undefined]);
  });

  it('an option that does nothing, or a value none takes, is refused by name', async () => {
    const refused = [
      [{ onSave: () => {} }, /no option "onSave".*save/],
      [{ autoSave: true }, /no option "autoSave".*saveMode/],
      [{ saveMode: 'automatic' }, /`saveMode` is 'manual' or 'auto', not "automatic"/],
      [{ format: 'md' }, /`format` is 'json' or 'markdown', not "md"/],
      [{ agentSave: true }, /`agentSave` is/],
      [{ defaultDoc: doc }, /no option "defaultDoc"/],
      [{ load: { doc, version: 'v1' } }, /`load` is a function/],
    ];
    for (const [options, words] of refused) {
      await assert.rejects(createJinshuSources(() => options).open('k'), words);
    }
    assert.throws(() => toolsOver({}, { registery: {} }), /no option "registery".*registry/);
  });

  it('a file that does not go in says so where the person sees it: an upload that answers something else, a rule that forbids it', async () => {
    const file = { path: '/tmp/a.png', name: 'a.png', size: 1, type: 'image/png' };
    for (const [upload, more, told] of [
      [async () => ({ url: 'https://x/a.png' }), {}, page => page.sent.findLast(m => m.t === 'upload-progress').failed === true],
      [() => assert.fail('uploaded although refused'), { beforeApply: () => ({ accept: false, message: 'No pictures' }) }, page => page.sent.some(m => m.t === 'refused' && m.action === 'pick')],
    ]) {
      const channel = fakeChannel();
      const source = createJinshuSource({ key: 'k', defaultDoc: doc, media: { pick: async () => ({ file }), upload }, ...more });
      serveOn(source, { doc: 'k', role: 'editor' }, channel);
      channel.emit({ t: 'media', action: 'pick', kind: 'image' });
      await wait(5);
      assert.ok(told(channel), JSON.stringify(channel.sent.map(m => m.t)));
    }
  });
});

describe('snapshots', () => {
  it('only the first one of a channel says that it opens it: batches sent before a later one are still answered', () => {
    const source = createJinshuSource({ key: 'w3', defaultDoc: createDocument({ blocks: [paragraph('a', { id: 'p' })] }), beforeApply: () => ({ accept: false, message: 'No' }) });
    const channel = fakeChannel();
    serveOn(source, { doc: 'w3', role: 'editor' }, channel);
    channel.emit({ t: 'open', doc: 'w3', role: 'editor' });
    assert.deepEqual(channel.sent.filter(m => m.t === 'snapshot').map(m => m.opens), [true, undefined]);
    const again = fakeChannel();
    serveOn(source, { doc: 'w3', role: 'editor' }, again);
    assert.equal(again.sent.find(m => m.t === 'snapshot').opens, true);
  });
});

describe('typing in the Markdown source', () => {
  const MD = '# Plan\n\nFirst paragraph.\n\nSecond paragraph.\n\nThird paragraph.\n';
  const memory = () => {
    const store = new Map();
    return { store, storage: { get: async k => structuredClone(store.get(k)), set: async (k, v) => { store.set(k, structuredClone(v)); }, delete: async k => { store.delete(k); } } };
  };
  const markdown = (more = {}) => createJinshuSource({ key: 'w3', format: 'markdown', defaultText: MD, ...more });
  const sectionsOf = ({ sections }) => sections.map(({ text, glue }) => text + glue).join('');
  /** What a page does: it holds the sections and tells the changed ones. */
  function page(source, channel = fakeChannel()) {
    serveOn(source, { doc: 'w3', role: 'editor' }, channel);
    const answers = () => channel.sent.filter(m => m.t === 'source');
    const opened = () => answers().findLast(m => m.answer === 'open');
    let [sections, session, ask] = [[], undefined, 0];
    const show = ({ session: id, sections: all }) => void ([session, sections] = [id, all]);
    return {
      channel,
      answers,
      last: () => answers().at(-1),
      open() { channel.emit({ t: 'source', action: 'open' }); show(opened()); return opened(); },
      take() { show(opened()); return opened(); },
      text: () => sections.map(s => s.text + s.glue).join(''),
      type(find, replace) {
        const at = sections.findIndex(s => s.text.includes(find));
        const section = { ...sections[at], text: sections[at].text.replace(find, replace) };
        sections = sections.with(at, section);
        channel.emit({ t: 'source', action: 'write', session, sections: [section] });
      },
      sendAll: id => channel.emit({ t: 'source', action: 'write', sections, order: sections.map(s => s.id), session: id }),
      apply: (includeStopped = false) => channel.emit({ t: 'source', action: 'apply', ask: ++ask, ...(includeStopped ? { includeStopped } : {}) }),
    };
  }
  const agent = (source, find, replace) => {
    const block = source.getState().doc.blocks.find(b => b.runs && plainText(b.runs).includes(find));
    return agentEdit(source, block.id, find, replace);
  };

  it('opens as the file is, and an apply is one step that leaves the other blocks as they are', () => {
    const source = markdown();
    const p = page(source);
    p.open();
    assert.equal(p.text(), MD);
    p.apply();
    assert.equal(p.last().answer, 'unchanged');
    const before = source.getState().doc.blocks;
    p.type('Second', 'Another');
    assert.equal(source.getState().doc.blocks, before, 'not before it is applied');
    p.apply();
    assert.equal(p.last().answer, 'applied');
    assert.equal(source.file(), MD.replace('Second', 'Another'));
    assert.equal(source.getState().doc.blocks[1], before[1]);
    p.channel.emit({ t: 'history', action: 'undo' });
    assert.equal(source.file(), MD);
  });

  it("goes on after an apply, and never takes back what an agent changed elsewhere", async () => {
    const source = markdown();
    const p = page(source);
    p.open();
    p.type('Second', 'Another');
    await agent(source, 'First', 'Agent');
    p.apply();
    p.type('Third', 'Last');
    p.apply();
    assert.equal(p.last().answer, 'applied');
    assert.equal(source.file(), MD.replace('First', 'Agent').replace('Second', 'Another').replace('Third', 'Last'));
    // The text still shows that block as it was: typing in it would undo the agent's work, so the person is asked.
    p.type('First', 'My first');
    p.apply();
    assert.deepEqual([p.last().answer, p.last().stopped.reason], ['stopped', 'stale']);
    assert.match(source.file(), /Agent paragraph/);
    p.apply(true);
    assert.equal(p.last().answer, 'applied');
    assert.match(source.file(), /My first paragraph/);
  });

  it('a block deleted meanwhile comes back only when the person says so', async () => {
    const source = markdown();
    const p = page(source);
    p.open();
    const id = source.getState().doc.blocks[2].id;
    p.type('Second', 'Another');
    applyBatch(source, { batchId: 'x', origin: { kind: 'agent', id: 'a' }, base: source.getState().revision, ops: [{ op: 'delete', id }] });
    p.apply();
    assert.equal(p.last().stopped.reason, 'stale');
    p.apply(true);
    assert.equal(source.file(), MD.replace('Second', 'Another'));
  });

  it('of a Markdown file, what is typed is the file: link definitions, titles and headings no block can hold', async () => {
    const source = "First.\n\n[site]: https://e.org/old\n";
    for (const [what, find, replace, isBlockChanged] of [
      ['a definition added', 'First.', 'First.\n\n[new]: https://e.org/new', false],
      ['a definition changed', 'https://e.org/old', 'https://e.org/new', false],
      ['a link title', 'First.', '[First](https://e.org "Title").', true],
      ['a deep heading', 'First.', '##### First', true],
    ]) {
      const { storage, store } = memory();
      const saved = [];
      const it = createJinshuSource({ key: 'w3', format: 'markdown', defaultText: source, storage, save: async ({ text }) => { saved.push(text); return { status: 'saved', version: 'v2' }; } });
      const p = page(it);
      p.open();
      const { blocks } = it.getState().doc;
      p.type(find, replace);
      p.apply();
      await wait(1);
      assert.deepEqual([p.last().answer, it.getState().saveStatus, it.getState().doc.blocks === blocks], ['applied', 'dirty', !isBlockChanged], what);
      const wanted = source.replace(find, replace);
      assert.match(JSON.stringify([...store.values()]), new RegExp(JSON.stringify(replace).slice(1, -1).replace(/[\\[\]().*+?^$]/g, '\\$&')), `${what} in the draft`);
      p.channel.emit({ t: 'save', action: 'save' });
      await wait(5);
      assert.deepEqual([saved.at(-1), it.file(), it.getState().saveStatus], [wanted, wanted, 'saved'], what);
    }
  });

  it('a save that would drop lines no edit touched waits for the person, who sees which', async () => {
    const link = '[Link](https://e.org "credit")';
    const { storage, store } = memory();
    const saved = [];
    const open = () => createJinshuSources(() => ({ format: 'markdown', storage, load: async () => ({ text: `Mine.\n\n${link}\n`, version: 'v1' }), save: async ({ text }) => { saved.push(text); return { status: 'saved', version: 'v2' }; } })).open('w3');
    const change = (source, replace) => applyBatch(source, { batchId: replace, origin: PERSON, base: source.getState().revision, ops: [{ op: 'text', target: { blockId: source.getState().doc.blocks[0].id }, from: 0, to: 0, insert: [{ text: replace }] }] });
    change(await open(), 'A. ');
    await wait(1);
    // As from a fault in the writing: each part of the file is said to stand where the other does.
    const [key, draft] = [...store].find(([, v]) => v.content?.file);
    const { file } = draft.content;
    const [a, b] = file.segments;
    store.set(key, { ...draft, content: { ...draft.content, file: { ...file, segments: [{ ...a, ids: b.ids }, { ...b, ids: a.ids }] } } });
    const source = await open();
    const { channel } = page(source);
    channel.emit({ t: 'save', action: 'save', requestId: 'q' });
    await wait(5);
    const state = channel.sent.findLast(m => m.t === 'save-state');
    assert.deepEqual([saved, channel.sent.find(m => m.requestId === 'q').ok, state.saveStatus, wouldDropOf(source), state.savePlanned], [[], false, 'failed', [link], undefined]);
    const { id, ...stopped } = await source.save();
    assert.deepEqual(stopped, { status: 'refused', reason: 'would-drop', lines: [link] });
    channel.emit({ t: 'answer', kind: 'would-drop', id, answer: 'drop' });
    await wait(5);
    assert.deepEqual([saved, source.getState().saveStatus, wouldDropOf(source)], [['A. Mine.\n\n[Link](https://e.org)\n'], 'saved', undefined]);
  });

  it('whatever stopped for lines that would go asks once: `keep` writes nothing, `drop` does it without them, and `skipUnfinishedText` does not answer it', async () => {
    const link = '[Link](https://e.org "credit")';
    const written = 'A. Mine.\n\n[Link](https://e.org)\n';
    const stops = {
      save: (source, options) => source.save(options),
      'save-as': (source, options) => source.saveAs(options),
      copy: async (source, options) => (await source.refresh(), settleConflict(source, 'copy', options)),
      'aside-draft': source => answerAside(source, 'save-as'),
    };
    for (const [by, stop] of Object.entries(stops)) {
      const { storage, store } = memory();
      const writes = [];
      let version = 'v1';
      const open = () => createJinshuSources(() => ({
        format: 'markdown', storage, load: async () => ({ text: version === 'v1' ? `Mine.\n\n${link}\n` : 'Theirs.\n', version }),
        save: async ({ text }) => (writes.push(text), { status: 'saved', version: 'v3' }),
        saveAs: async ({ text }) => (writes.push(text), { status: 'saved' }),
      })).open('w3');
      const first = await open();
      first.apply([{ op: 'text', target: { blockId: first.getState().doc.blocks[0].id }, from: 0, to: 0, insert: [{ text: 'A. ' }] }], { by: 'person' });
      await wait(1);
      // As from a fault in the writing: each part of the file is said to stand where the other does.
      const [key, draft] = [...store].find(([, v]) => v.content?.file);
      const [a, b] = draft.content.file.segments;
      const content = { ...draft.content, file: { ...draft.content.file, segments: [{ ...a, ids: b.ids }, { ...b, ids: a.ids }] } };
      store.set(key, by === 'aside-draft' ? { ...draft, content: undefined, asides: [{ id: 'as', updatedAt: 1, reason: 'late', content, problems: [] }] } : { ...draft, content });
      const source = await open();
      if (by === 'copy') version = 'v2';
      const asked = () => source.getState().waiting.find(({ kind }) => kind === 'would-drop');
      const stopped = await stop(source);
      assert.deepEqual(stopped, { status: 'refused', reason: 'would-drop', id: asked().id, lines: [link] }, by);
      assert.deepEqual([asked().by, asked().lines, writes], [by, [link], []], by);
      assert.deepEqual([await stop(source, { skipUnfinishedText: true }), writes], [stopped, []], `${by}, going on without unfinished text`);
      assert.deepEqual(await source.answerWouldDrop(asked().id, 'keep'), { status: 'settled' }, by);
      assert.deepEqual([asked(), writes], [undefined, []], by);
      await stop(source);
      const { id } = asked();
      // Pressed again, or the other one pressed, while it is carried out: that is answered.
      assert.deepEqual(await Promise.all(['drop', 'drop', 'keep'].map(answer => source.answerWouldDrop(id, answer))), [{ status: 'settled' }, { status: 'none-waiting' }, { status: 'none-waiting' }], by);
      assert.deepEqual([asked(), writes, await source.answerWouldDrop(id, 'drop')], [undefined, [written], { status: 'none-waiting' }], by);
      assert.deepEqual([asideOf(source), conflictOf(source)], [undefined, undefined], by);
    }
  });

  it('unfinished text and lines that would go are asked about one after the other, and each answer is about its own', async () => {
    const link = '[Link](https://e.org "credit")';
    const { storage, store } = memory();
    const writes = [];
    const open = () => createJinshuSources(() => ({ format: 'markdown', storage, load: async () => ({ text: `Mine.\n\n${link}\n`, version: 'v1' }), save: async ({ text }) => (writes.push(text), { status: 'saved', version: 'v2' }) })).open('w3');
    (await open()).apply([{ op: 'insert', at: { end: 'doc' }, markup: '<p>More.</p>' }], { by: 'person' });
    await wait(1);
    // As from a fault in the writing: each part of the file is said to stand where the other does.
    const [key, draft] = [...store].find(([, v]) => v.content?.file);
    const [a, b, ...others] = draft.content.file.segments;
    store.set(key, { ...draft, content: { ...draft.content, file: { ...draft.content.file, segments: [{ ...a, ids: b.ids }, { ...b, ids: a.ids }, ...others] } } });
    const source = await open();
    const { channel } = page(source);
    channel.emit({ t: 'typing' });
    assert.deepEqual([await source.save(), wouldDropOf(source)], [{ status: 'refused', reason: 'unfinished-text' }, undefined]);
    const { id, reason } = await source.save({ skipUnfinishedText: true });
    assert.deepEqual([reason, wouldDropOf(source), writes], ['would-drop', [link], []]);
    assert.deepEqual([await source.answerWouldDrop(id, 'drop'), writes.length], [{ status: 'settled' }, 1]);
  });

  it('a save by itself does not ask again about the lines the person keeps, and the next edit is not saved without them', async () => {
    const link = '[Link](https://e.org "credit")';
    const { storage, store } = memory();
    const writes = [];
    const open = saveMode => createJinshuSources(() => ({ format: 'markdown', saveMode, storage, load: async () => ({ text: `Mine.\n\n${link}\n`, version: 'v1' }), save: async ({ text }) => (writes.push(text), { status: 'saved', version: 'v2' }) })).open('w3');
    const type = source => source.apply([{ op: 'text', target: { blockId: source.getState().doc.blocks[0].id }, from: 0, to: 0, insert: [{ text: 'A. ' }] }], { by: 'person' });
    type(await open());
    await wait(1);
    const [key, draft] = [...store].find(([, v]) => v.content?.file);
    const [a, b] = draft.content.file.segments;
    store.set(key, { ...draft, content: { ...draft.content, file: { ...draft.content.file, segments: [{ ...a, ids: b.ids }, { ...b, ids: a.ids }] } } });
    const source = await open('auto');
    const asked = () => source.getState().waiting.find(({ kind }) => kind === 'would-drop');
    type(source);
    await wait(1_600);
    await source.answerWouldDrop(asked().id, 'keep');
    let asks = 0;
    source.subscribe(() => void (asks += asked() ? 1 : 0));
    await wait(1_600);
    type(source);
    await wait(1_600);
    assert.deepEqual([asks, writes, source.getState().unsaved], [0, [], 'on-device']);
    assert.deepEqual([(await source.save()).reason, asked().lines], ['would-drop', [link]], 'asked for, it says so again');
  });

  it('an address that no link uses is not left out without a word', async () => {
    for (const added of ['\n\n[plan]: https://e.org/renew', ' [plan]\n\n[plan]: https://e.org\n[plan]: https://e.org/renew']) {
      const source = createJinshuSource({ key: 'w4', defaultDoc: createDocument({ blocks: [paragraph('Plain.', { id: 'p1' })] }) });
      const p = page(source);
      p.open();
      p.type('Plain.', `Plain.${added}`);
      p.apply();
      assert.deepEqual([p.last().stopped.reason, p.last().stopped.problems.map(({ subject }) => subject.rule)], ['lossy', ['link-unused']]);
      assert.match(p.last().stopped.problems[0].message, /e\.org\/renew/);
    }
  });

  it('with nowhere to keep it, text that would lose something still waits for the next page', async () => {
    for (const how of ['on applying it', 'cut off']) {
      const source = createJinshuSource({ key: 'w4', defaultDoc: createDocument({ blocks: [paragraph('Plain.', { id: 'p1' })] }) });
      const p = page(source);
      p.open();
      p.type('Plain.', '[Plan](https://e.org "Only here")');
      if (how === 'on applying it') p.apply();
      await p.channel.close();
      const next = page(source);
      next.open();
      assert.match(JSON.stringify(next.channel.sent), /Only here/, how);
      assert.equal(plainText(source.getState().doc.blocks[0].runs), 'Plain.', how);
    }
  });

  it('text that would lose something waits for the person, and so does a save', async () => {
    const saved = [];
    const source = createJinshuSource({ key: 'w3', defaultDoc: createDocument({ title: 'Notes', blocks: [paragraph('Plain.', { id: 'p1' })] }), save: async ({ doc }) => { saved.push(doc); return { status: 'saved', version: 'v2' }; } });
    const p = page(source);
    p.open();
    p.type('# Notes', '# *My* notes');
    p.apply();
    assert.equal(p.last().stopped.reason, 'lossy');
    assert.equal(p.last().stopped.problems[0].subject.rule, 'title-marks');
    const saveResult = async requestId => {
      p.channel.emit({ t: 'save', action: 'save', requestId });
      await wait(5);
      return p.channel.sent.find(m => m.requestId === requestId).ok;
    };
    assert.equal(await saveResult('q'), false);
    assert.equal(saved.length, 0);
    p.apply(true);
    assert.equal(await saveResult('r'), true);
    assert.equal(saved[0].title, 'My notes');
  });

  it("the app's own save takes what is typed; a pause leaves a half-typed fence out of the document", async () => {
    const saved = [];
    const source = markdown({ saveMode: 'auto', save: async ({ text }) => { saved.push(text); return { status: 'saved', version: `v${saved.length}` }; } });
    const p = page(source);
    p.open();
    const { blocks } = source.getState().doc;
    p.type('Second', '```\nSecond');
    await wait(1_700);
    p.type('Third', 'Third');
    assert.equal(source.getState().doc.blocks, blocks);
    assert.deepEqual(saved, []);
    p.type('```\nSecond', 'Another');
    assert.equal((await source.save()).status, 'saved');
    assert.deepEqual(saved, [MD.replace('Second', 'Another')]);
    assert.equal(p.last().answer, 'applied');
  });

  it('text typed on a page that dies is in the document, and a new channel goes on with its session', async () => {
    const source = markdown();
    const p = page(source);
    const { session } = p.open();
    p.type('Second', 'Another');
    await p.channel.close();
    assert.equal(source.file(), MD.replace('Second', 'Another'));
    const next = fakeChannel();
    serveOn(source, { doc: 'w3', role: 'editor' }, next);
    next.emit({ t: 'source', action: 'write', session, order: ['a'], sections: [{ id: 'a', text: p.text().replace('Third', 'Last'), glue: '' }] });
    next.emit({ t: 'source', action: 'apply' });
    assert.equal(source.file(), MD.replace('Second', 'Another').replace('Third', 'Last'));
  });

  it('source nobody applied is in the draft, and the next run opens it where it was', async () => {
    const it = memory();
    const text = `${MD}\n${Array.from({ length: 900 }, (_, i) => `Line ${i}${' with many words'.repeat(12)}`).join('\n\n')}\n`;
    const options = { storage: it.storage, format: 'markdown', load: async () => ({ text, version: 'v1' }) };
    const source = await createJinshuSources(() => options).open('w3');
    const p = page(source);
    const { session, sections } = p.open();
    assert.ok(sections.length > 10);
    p.type('Second', 'Half');
    await wait(5);
    const first = JSON.stringify([...it.store]).length;
    p.type('Line 899', 'Final');
    await wait(5);
    const later = JSON.stringify(it.store.get('jinshu:draft-changes:w3')).length;
    assert.ok(later < 40_000 && later < first / 4, `${later} for one more section, ${first} at first`);

    const again = await createJinshuSources(() => ({ ...options, storage: { ...it.storage, set: async () => {}, delete: async () => {} } })).open('w3');
    assert.equal(again.file(), text, 'the document itself is as it was');
    const q = page(again);
    const opened = q.take();
    assert.deepEqual([opened.session, opened.unfinished], [session, true]);
    assert.equal(q.text(), p.text());
    q.apply();
    assert.equal(again.file(), text.replace('Second', 'Half').replace('Line 899', 'Final'));
  });

  it('left by an earlier run goes with its draft when the person goes back to the stored document, and the editor that shows it shows that', async () => {
    for (const [format, stored] of [['markdown', MD], ['json', `${JSON.stringify(lesson(), null, 2)}\n`]]) {
      const it = memory();
      let file = stored;
      const open = () => createJinshuSources(() => ({ storage: it.storage, format, load: async () => ({ text: file, version: 'v1' }), save: async ({ text }) => ((file = text), { status: 'saved', version: 'v1' }) })).open('w3');
      const typing = page(await open());
      typing.open();
      typing.type('Second', 'Unfinished');
      await wait(5);
      const source = await open();
      const p = page(source);
      assert.match(sectionsOf(p.take()), /Unfinished/, format);
      assert.deepEqual(await source.answerRestoredDraft(restoredOf(source).id, 'discard'), { status: 'settled' });
      const shown = p.take();
      assert.deepEqual([shown.discarded, /Second/.test(sectionsOf(shown))], [true, true], format);
      assert.equal((await source.save()).status, 'saved');
      await wait(5);
      assert.deepEqual([file, it.store.size, source.getState().unsaved], [stored, 0, 'none'], format);
      const next = page(await open());
      assert.equal(next.last(), undefined, format);
    }
  });

  it('with a draft, half-typed source of a page that dies waits for the next editors, and none of it gets lost', async () => {
    const source = markdown({ storage: memory().storage });
    const [first, second] = [page(source), page(source)];
    const mine = first.open().session;
    first.type('First', '```\nFirst');
    const other = second.open().session;
    second.type('Third', 'Last');
    await second.channel.close();
    await first.channel.close();
    assert.equal(source.file(), MD, 'an open fence is not read');
    // Offered the other text first, the page goes on with its own.
    const back = page(source);
    assert.equal(back.take().session, other);
    first.channel.sent.length = 0;
    back.channel.emit({ t: 'source', action: 'write', session: mine, order: ['a'], sections: [{ id: 'a', text: first.text(), glue: '' }] });
    const next = page(source);
    assert.equal(next.take().session, other);
    assert.match(next.text(), /Last paragraph/);
    assert.equal(next.open().session, other, 'asked again, what is typed stays');
    next.apply();
    assert.equal(source.file(), MD.replace('Third', 'Last'));
  });

  it('text that cannot be read as a document is refused, whatever the person says', () => {
    const source = markdown();
    const p = page(source);
    p.open();
    p.type('Second', `${'More.\n\n'.repeat(5_001)}Second`);
    p.apply();
    assert.deepEqual([p.last().stopped.reason, p.last().stopped.problems[0].code], ['refused', 'LIMIT']);
    p.apply(true);
    assert.equal(p.last().stopped.reason, 'refused');
    assert.equal(source.file(), MD);
  });

  it('text of a session nobody knows is asked about, not written over the document', () => {
    const source = markdown();
    const ch = fakeChannel();
    serveOn(source, { doc: 'w3', role: 'editor' }, ch);
    ch.emit({ t: 'source', action: 'write', session: 'gone', order: ['a'], sections: [{ id: 'a', text: '# Plan\n\nOnly this.\n', glue: '' }] });
    ch.emit({ t: 'source', action: 'apply' });
    assert.equal(ch.sent.findLast(m => m.t === 'source').stopped.reason, 'stale');
    assert.equal(source.file(), MD);
    ch.emit({ t: 'source', action: 'apply', includeStopped: true });
    assert.equal(source.file(), '# Plan\n\nOnly this.\n');
  });
});
