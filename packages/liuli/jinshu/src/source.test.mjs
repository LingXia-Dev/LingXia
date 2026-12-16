import { describe, it } from 'node:test';
import assert from 'node:assert/strict';

import { createDocument, fileBlock, findBlockById, heading, image, paragraph, plainText, video } from './schema/index.ts';
import { createJinshuSource, createJinshuSources } from './source/index.ts';
import { toolsOver } from './testing/agent.mjs';
import { internals } from './source/internal.ts';

const lesson = () =>
  createDocument({
    title: 'Week 3',
    blocks: [heading(1, 'Week 3', { id: 'h' }), paragraph('First paragraph.', { id: 'p1' }), paragraph('Second paragraph.', { id: 'p2' })],
  });

const HUMAN = { kind: 'human', id: 'editor' };
const wait = ms => new Promise(resolve => setTimeout(resolve, ms));

function fakeChannel() {
  const sent = [];
  const handlers = { data: new Set() };
  let settle;
  const closed = new Promise(resolve => { settle = resolve; });
  return {
    closed,
    sent,
    send: msg => sent.push(msg),
    onData(fn) {
      handlers.data.add(fn);
      return () => handlers.data.delete(fn);
    },
    emit: msg => [...handlers.data].forEach(fn => fn(msg)),
    close: () => (settle({}), closed),
  };
}

const agentEdit = (source, id, find, replace) =>
  toolsOver({ w3: source }).call('jinshu_edit', { doc: 'w3', base: source.getState().revision, ops: [{ op: 'edit', id, find, replace }] });
const batchesIn = ch => ch.sent.filter(m => m.t === 'agent-batches').flatMap(m => m.batches);

describe('changed while away: the editor takes it with undo, a reader is told once', () => {
  it('a reader opening first is told, and still leaves the away batches for the editor', async () => {
    const source = createJinshuSource({ key: 'w3', defaultDoc: lesson() });
    await agentEdit(source, 'p1', 'First', 'Away');
    const reader = fakeChannel();
    source.serve({ doc: 'w3', role: 'reader' }, reader);
    const [told] = batchesIn(reader);
    assert.equal(told.away, true);
    assert.deepEqual(told.blockIds, ['p1']);
    // Once: the next reader does not hear it again.
    const nextReader = fakeChannel();
    source.serve({ doc: 'w3', role: 'reader' }, nextReader);
    assert.equal(batchesIn(nextReader).length, 0);
    const editor = fakeChannel();
    source.serve({ doc: 'w3', role: 'editor' }, editor);
    const [away] = batchesIn(editor);
    assert.equal(away.away, true);
    assert.deepEqual(away.blockIds, ['p1']);
    // Delivered once: a second editor does not see it again.
    const second = fakeChannel();
    source.serve({ doc: 'w3', role: 'editor' }, second);
    assert.equal(batchesIn(second).length, 0);
  });

  it('a change while only a reader shows the document goes to it live, and waits for an editor, not marked away', async () => {
    const source = createJinshuSource({ key: 'w3', defaultDoc: lesson() });
    const reader = fakeChannel();
    source.serve({ role: 'reader' }, reader);
    await agentEdit(source, 'p2', 'Second', 'Later');
    const [live] = batchesIn(reader);
    assert.deepEqual(live.blockIds, ['p2']);
    assert.equal(live.away, undefined);
    const editor = fakeChannel();
    source.serve(undefined, editor);
    editor.emit({ t: 'open', doc: 'w3', role: 'editor' });
    const [held] = batchesIn(editor);
    assert.deepEqual(held.blockIds, ['p2']);
    assert.equal(held.away, undefined);
  });

  it('with an editor open, a change goes out live', async () => {
    const source = createJinshuSource({ key: 'w3', defaultDoc: lesson() });
    const editor = fakeChannel();
    source.serve({ role: 'editor' }, editor);
    await agentEdit(source, 'p1', 'First', 'Live');
    assert.equal(batchesIn(editor).length, 1);
    await editor.close();
    await agentEdit(source, 'p2', 'Second', 'Then');
    const next = fakeChannel();
    source.serve({ role: 'editor' }, next);
    assert.deepEqual(batchesIn(next).map(b => b.blockIds[0]), ['p2']);
  });

  it('a reader is not told of a change undone meanwhile, nor of one an editor showed first', async () => {
    const source = createJinshuSource({ key: 'w3', defaultDoc: lesson() });
    const undone = await agentEdit(source, 'p1', 'First', 'Gone');
    source.undo({ batchId: undone.data.batchId });
    await agentEdit(source, 'p2', 'Second', 'Kept');
    const reader = fakeChannel();
    source.serve({ role: 'reader' }, reader);
    assert.deepEqual(batchesIn(reader).map(b => b.blockIds[0]), ['p2']);
    await reader.close();

    await agentEdit(source, 'p2', 'Kept', 'Again');
    source.serve({ role: 'editor' }, fakeChannel());
    const late = fakeChannel();
    source.serve({ role: 'reader' }, late);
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
    source.serve({ doc: 'w3', role: 'reader' }, reader);
    await wait(0);
    assert.deepEqual(reader.sent.find(m => m.t === 'progress').progress.position, { blockId: 'p1', offset: 0 });
    reader.emit({ t: 'observe', events: [{ kind: 'position', blockId: 'p2', offset: 4, seq: 1, sessionId: 's1' }] });
    assert.deepEqual(saves, ['w3']);
    assert.deepEqual(kept.get('w3').position, { blockId: 'p2', offset: 4 });
    const editor = fakeChannel();
    source.serve({ doc: 'w3', role: 'editor' }, editor);
    await wait(0);
    assert.equal(editor.sent.some(m => m.t === 'progress'), false, 'an editor is not a reader');
  });

  it('without a store a reader is sent no progress and observations are dropped', async () => {
    const source = createJinshuSource({ key: 'w3', defaultDoc: lesson() });
    const reader = fakeChannel();
    source.serve({ doc: 'w3', role: 'reader' }, reader);
    await wait(0);
    assert.equal(reader.sent.some(m => m.t === 'progress'), false);
    assert.doesNotThrow(() => reader.emit({ t: 'observe', events: [{ kind: 'position', blockId: 'p2', offset: 0, seq: 1, sessionId: 's1' }] }));
  });
});

describe("saveMode: 'auto'", () => {
  it('saves once the person stops editing, not after an agent edit alone', async () => {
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
    await wait(1700);
    assert.equal(saves.length, 0, 'an agent batch alone does not save');
    source.apply({ batchId: 'a', origin: HUMAN, base: source.getState().revision, ops: [{ op: 'edit', id: 'p1', find: 'First', replace: 'One' }] });
    await wait(700);
    source.apply({ batchId: 'b', origin: HUMAN, base: source.getState().revision, ops: [{ op: 'edit', id: 'p1', find: 'One', replace: 'Two' }] });
    await wait(1000);
    assert.equal(saves.length, 0, 'still typing');
    await wait(700);
    assert.deepEqual(saves, ['Two paragraph.']);
    assert.equal(source.getState().saveStatus, 'saved');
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
      source.apply({ batchId: `e${replace}`, origin: HUMAN, base: source.getState().revision, ops: [{ op: 'edit', id: 'p1', find, replace }] });
    edit('First', 'One');
    await wait(1700);
    assert.equal(source.getState().saveStatus, 'failed');
    assert.equal(attempt, 1);
    edit('One', 'Two');
    await wait(1700);
    assert.equal(attempt, 2);
    assert.equal(source.getState().conflicts.length, 1);
    edit('Two', 'Three');
    await wait(1700);
    assert.equal(attempt, 2, 'no save while the conflict is open');
    await source.resolveConflict('mine');
    assert.equal(attempt, 3);
    assert.equal(source.getState().saveStatus, 'saved');
  });
});

describe("saveMode: 'auto' and leaving", () => {
  const edit = (source, find, replace) =>
    source.apply({ batchId: `e${replace}`, origin: HUMAN, base: source.getState().revision, ops: [{ op: 'edit', id: 'p1', find, replace }] });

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
    source.serve({ doc: 'w3', role: 'editor' }, editor);
    edit(source, 'First', 'One');
    await editor.close();
    await wait(0);
    assert.equal(saves, 1);
    assert.equal(source.getState().saveStatus, 'saved');
    await wait(1700);
    assert.equal(saves, 1, 'the pending pause does not save again');
  });

  it('a page hiding asks its editors for their open text, then saves it at once', async () => {
    const saved = [];
    const sources = createJinshuSources(key => key === 'w3' ? {
      defaultDoc: lesson(),
      saveMode: 'auto',
      save: async ({ doc }) => (saved.push(plainText(doc.blocks[1].runs)), { status: 'saved', version: `v${saved.length + 1}` }),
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
    editor.emit({ t: 'ops', batch: { batchId: 'typed', origin: HUMAN, base: source.getState().revision, ops: [{ op: 'edit', id: 'p1', find: 'One', replace: 'Typed' }] } });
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
    source.serve({ doc: 'w3', role: 'editor' }, editor);
    edit(source, 'First', 'One');
    internals(source).saveOnLeave();
    await editor.close();
    await wait(400);
    assert.equal(saves, 0);
    assert.notEqual(source.getState().saveStatus, 'saved');
  });
});

describe("saveMode: 'auto' and uploads", () => {
  it('holds the save while an upload runs and saves when it finishes', async () => {
    let finish;
    let saves = 0;
    const source = createJinshuSource({
      key: 'w3',
      defaultDoc: lesson(),
      saveMode: 'auto',
      save: async () => ({ status: 'saved', version: `v${++saves}` }),
      media: {
        pick: async () => ({ file: { path: 'lx://temp/a.png', name: 'a.png', size: 10, type: 'image/png' } }),
        upload: () => new Promise(resolve => (finish = resolve)),
      },
    });
    const ch = fakeChannel();
    source.serve({ role: 'editor' }, ch);
    ch.emit({ t: 'media', action: 'pick', kind: 'image', at: { after: 'p2' } });
    await wait(0);
    await wait(1700);
    assert.equal(saves, 0, 'no save during the upload');
    finish({ src: 'https://cdn.example/a.png' });
    await wait(1700);
    assert.equal(saves, 1);
    assert.equal(source.getState().doc.blocks[3].src, 'https://cdn.example/a.png');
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

  it('json: a file that is not JSON is a problem and keeps the draft', async () => {
    const source = createJinshuSource({ key: 'w3', defaultDoc: lesson(), load: async () => ({ text: '{ nope', version: 'v2' }) });
    await internals(source).load();
    assert.equal(source.getState().problems[0].code, 'INVALID');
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

    const refused = source.apply({ batchId: 'v', origin: HUMAN, base: state.revision, ops: [{ op: 'insert', at: { end: 'doc' }, markup: '<details><summary>More</summary><p>x</p></details>' }] });
    assert.ok(refused.problems.some(p => p.code === 'FORMAT' && p.severity === 'error'));
    const marked = source.apply({ batchId: 'u', origin: HUMAN, base: state.revision, ops: [{ op: 'edit', id: ids[1], find: 'First', replace: '<u>First</u>' }] });
    assert.ok(marked.problems.some(p => p.code === 'FORMAT'));

    source.apply({ batchId: 'e', origin: HUMAN, base: state.revision, ops: [{ op: 'edit', id: ids[1], find: 'First', replace: 'Opening' }] });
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
    source.apply({ batchId: 'a', origin: HUMAN, base: 1, ops: [{ op: 'edit', id: last(), find: 'Last', replace: 'End' }] });
    await source.save();
    assert.equal(files[0], odd.replace('Last.', 'End.'));
    source.apply({ batchId: 'b', origin: HUMAN, base: source.getState().revision, ops: [{ op: 'edit', id: last(), find: 'End', replace: 'Fin' }] });
    await source.save();
    assert.equal(files[1], odd.replace('Last.', 'Fin.'));
  });

  it('file() is what save would write, and a channel can ask for it', async () => {
    const md = '# T\n\nSoft\nwrap.\n';
    const source = createJinshuSource({ key: 'w3', format: 'markdown', defaultText: md });
    assert.equal(source.file().text, md);
    const ch = fakeChannel();
    source.serve({ role: 'editor' }, ch);
    ch.emit({ t: 'file' });
    assert.deepEqual(ch.sent.at(-1), { t: 'file', revision: source.getState().revision, text: md });
    const json = createJinshuSource({ key: 'j', defaultDoc: lesson() });
    assert.deepEqual(JSON.parse(json.file().text).blocks[1].id, 'p1');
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
    source.serve({ role: 'editor' }, ch);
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
    source.apply({ batchId: 'e', origin: HUMAN, base: 1, ops: [{ op: 'edit', id: source.getState().doc.blocks[1].id, find: 'First', replace: 'Mine' }] });
    await source.save();
    await source.resolveConflict('theirs');
    assert.equal(plainText(source.getState().doc.blocks[0].runs), 'Theirs');
  });

  it('jinshu_read names the format, and for Markdown says what is accepted', async () => {
    const md = createJinshuSource({ key: 'w3', format: 'markdown', defaultText: MD });
    const read = await toolsOver({ w3: md }).call('jinshu_read', { doc: 'w3' });
    assert.equal(read.data.format, 'markdown');
    assert.match(read.data.formatNote, /Markdown/);
    const json = await toolsOver({ w3: createJinshuSource({ key: 'w3', defaultDoc: lesson() }) }).call('jinshu_read', { doc: 'w3' });
    assert.equal(json.data.format, 'json');
    assert.equal(json.data.formatNote, undefined);
  });
});

describe('format problems as words a person reads', () => {
  it('names each lost thing once, in the reader\'s language, without the document id', async () => {
    const { audio, columns, checkMarkdownProfile, documentToMarkdown } = await import('./schema/index.ts');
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

  it('words what reading a Markdown file changed', async () => {
    const { markdownToDocument } = await import('./schema/index.ts');
    const { formatProblemWords } = await import('./source/index.ts');
    const read = markdownToDocument('# T\n\nA <u>b</u> c.\n\n<div>x</div>\n\n###### Deep\n');
    assert.deepEqual(formatProblemWords(read.problems, 'zh'), ['HTML 保留为文字', '五、六级标题改为四级']);
  });
});

describe('stale batches', () => {
  const replaceP1 = (base, text) => ({ t: 'ops', batch: { batchId: `b${text}`, origin: HUMAN, base, mode: 'direct', ops: [{ op: 'replace', id: 'p1', blocks: [paragraph(text, { id: 'p1' })] }] } });
  const insertAfterP1 = base => ({ t: 'ops', batch: { batchId: 'bi', origin: HUMAN, base, mode: 'direct', ops: [{ op: 'insert', at: { after: 'p1' }, blocks: [paragraph('Next', { id: 'n' })] }] } });

  it("an editor's own earlier batch never makes its next one stale", () => {
    const source = createJinshuSource({ key: 'w3', defaultDoc: lesson() });
    const editor = fakeChannel();
    source.serve({ doc: 'w3', role: 'editor' }, editor);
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
    source.serve({ doc: 'w3', role: 'editor' }, one);
    source.serve({ doc: 'w3', role: 'editor' }, two);
    const base = source.getState().revision;
    one.emit(replaceP1(base, 'Mine'));
    two.emit(insertAfterP1(base));
    assert.equal(two.sent.filter(m => m.t === 'reject')[0]?.problems[0].code, 'STALE_BLOCK');
  });
});

describe('history replays what happened', () => {
  const AGENT = { kind: 'agent', id: 'codex', label: 'Codex' };

  it('undoing an earlier unrelated batch keeps the ids later batches minted and built on', () => {
    const source = createJinshuSource({ key: 'w3', defaultDoc: lesson(), guardLargeAgentEdits: false });
    const rev = () => source.getState().revision;
    source.apply({ batchId: 'h1', origin: HUMAN, base: rev(), ops: [{ op: 'edit', id: 'p1', find: 'First', replace: 'Opening' }] });
    source.apply({ batchId: 'a1', origin: AGENT, base: rev(), ops: [{ op: 'insert', at: { after: 'p2' }, markup: '<p>Agent line.</p>' }] });
    const added = source.getState().doc.blocks.at(-1).id;
    source.apply({ batchId: 'h2', origin: HUMAN, base: rev(), ops: [{ op: 'edit', id: added, find: 'Agent', replace: 'Kept' }] });
    const res = source.undo({ batchId: 'h1' });
    assert.deepEqual(res.problems, []);
    const blocks = source.getState().doc.blocks;
    assert.equal(blocks.at(-1).id, added);
    assert.equal(plainText(blocks.at(-1).runs), 'Kept line.');
    assert.equal(plainText(blocks[1].runs), 'First paragraph.');
  });

  it('redo restores the same ids, rows included', () => {
    const source = createJinshuSource({ key: 'w3', defaultDoc: lesson() });
    source.apply({ batchId: 'i', origin: HUMAN, base: 1, ops: [{ op: 'insert', at: { after: 'p2' }, markup: '<table id="t"><tr><td>a</td></tr></table>' }] });
    source.apply({ batchId: 'r', origin: HUMAN, base: source.getState().revision, ops: [{ op: 'table-row', id: 't', action: 'insert' }] });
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
    source.serve({ role: 'editor' }, ch);
    return { source, ch, done: src => finish({ src, width: 4, height: 3 }) };
  };
  const srcs = source => source.getState().doc.blocks.filter(b => b.type === 'image').map(b => b.src);

  it('undo then redo restores the uploaded src', async () => {
    const { source, ch, done } = uploading();
    ch.emit({ t: 'media', action: 'pick', kind: 'image', at: { after: 'p2' } });
    await wait(0);
    done('https://cdn.example/a.png');
    await wait(0);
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
      const res = source.apply({ batchId: 'w', origin: HUMAN, base: before.revision, ops: [write(img)] });
      assert.deepEqual(res.problems.filter(p => p.severity === 'error'), []);
      assert.deepEqual(srcs(source), ['https://cdn.example/a.png']);
      assert.equal(source.getState().doc.blocks.find(b => b.type === 'image').alt, 'A');
    });
  }

  it('undoing an earlier batch replays the uploaded src', async () => {
    const { source, ch, done } = uploading();
    source.apply({ batchId: 'e', origin: HUMAN, base: 1, ops: [{ op: 'edit', id: 'p1', find: 'First', replace: 'Opening' }] });
    ch.emit({ t: 'media', action: 'pick', kind: 'image', at: { after: 'p2' } });
    await wait(0);
    done('https://cdn.example/a.png');
    await wait(0);
    assert.deepEqual(source.undo({ batchId: 'e' }).problems, []);
    assert.deepEqual(srcs(source), ['https://cdn.example/a.png']);
  });
});

describe('replacing a media file keeps the block', () => {
  const withMedia = (blocks, media) => {
    const source = createJinshuSource({ key: 'w3', defaultDoc: createDocument({ blocks: [paragraph('Intro', { id: 'p' }), ...blocks] }), media });
    const ch = fakeChannel();
    source.serve({ role: 'editor' }, ch);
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
    source.serve({ role: 'editor' }, late);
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
    ch.emit({ t: 'media', action: 'retry', blockId: 'img' });
    await wait(0);
    assert.equal(progress().at(-1).failed, true, 'failed again');
    ch.emit({ t: 'media', action: 'retry', blockId: 'img' });
    await wait(0);
    assert.equal(block('img').src, 'https://cdn.example/new.png');
    assert.equal(attempt, 3);

    const gaveUp = withMedia([image('https://cdn.example/old.png', { id: 'img' })], {
      pick: async () => ({ file: { path: 'lx://temp/new.png', name: 'new.png', size: 10, type: 'image/png' } }),
      upload: async () => { throw new Error('offline'); },
    });
    gaveUp.ch.emit({ t: 'media', action: 'pick', kind: 'image', replacingId: 'img' });
    await wait(0);
    gaveUp.ch.emit({ t: 'media', action: 'dismiss', blockId: 'img' });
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
    ch.emit({ t: 'media', action: 'dismiss', blockId: temp.id });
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

describe('replacing the draft starts a new history', () => {
  const MD = '# Week 3\n\nFirst **paragraph**.\n\n- one\n- two\n';
  it("undo after 'theirs' does not rewind to the draft it dropped", async () => {
    const theirs = createDocument({ title: 'Theirs', blocks: [paragraph('Their text.', { id: 'p1' })] });
    const source = createJinshuSource({
      key: 'w3',
      defaultDoc: lesson(),
      save: async () => ({ status: 'conflict', remoteDoc: theirs, remoteVersion: 'v9' }),
    });
    source.apply({ batchId: 'e', origin: HUMAN, base: 1, ops: [{ op: 'edit', id: 'p1', find: 'First', replace: 'Mine' }] });
    await source.save();
    await source.resolveConflict('theirs');
    assert.equal(source.getState().canUndo, false);
    assert.equal(source.undo().problems[0].code, 'NOT_FOUND');
    assert.equal(source.getState().doc.title, 'Theirs');
  });

  it('a batch based before a load is stale', async () => {
    const source = createJinshuSource({ key: 'w3', defaultDoc: lesson(), load: async () => ({ doc: lesson(), version: 'v2' }) });
    const base = source.getState().revision;
    await internals(source).load();
    const res = source.apply({ batchId: 'x', origin: HUMAN, base, ops: [{ op: 'edit', id: 'p1', find: 'First', replace: 'Late' }] });
    assert.equal(res.problems[0]?.code, 'STALE_BLOCK');
  });

  it("markdown: 'theirs' keeps the remote file's bytes for what did not change", async () => {
    const remote = '# Theirs\n\nTheir __text__.\n\n* one\n* two\n';
    const source = createJinshuSource({
      key: 'w3',
      format: 'markdown',
      defaultText: MD,
      save: async () => ({ status: 'conflict', remoteText: remote, remoteVersion: 'v9' }),
    });
    source.apply({ batchId: 'e', origin: HUMAN, base: 1, ops: [{ op: 'edit', id: source.getState().doc.blocks[0].id, find: 'First', replace: 'Mine' }] });
    await source.save();
    await source.resolveConflict('theirs');
    assert.equal(source.file().text, remote);
  });

  it('markdown: a restored draft keeps the bytes of the file it was based on', async () => {
    const odd = '# Week 3\n\nFirst __paragraph__.\n\n* one\n\nLast.\n';
    const store = new Map();
    const storage = { get: async k => store.get(k), set: async (k, v) => void store.set(k, v), delete: async k => void store.delete(k) };
    const first = createJinshuSource({ key: 'w3', format: 'markdown', defaultText: odd, storage });
    const last = first.getState().doc.blocks.at(-1).id;
    first.apply({ batchId: 'a', origin: HUMAN, base: 1, ops: [{ op: 'edit', id: last, find: 'Last', replace: 'End' }] });
    await wait(0);
    const second = createJinshuSource({ key: 'w3', format: 'markdown', storage });
    assert.equal(await internals(second).restoreDraft(), true);
    assert.equal(second.file().text, odd.replace('Last.', 'End.'));
    assert.equal(second.getState().canUndo, false);
  });
});

describe('save state reaches the page over the channel', () => {
  it('sends dirty and saving as they change', async () => {
    let finish;
    const source = createJinshuSource({ key: 'w3', defaultDoc: lesson(), save: () => new Promise(r => (finish = r)) });
    const ch = fakeChannel();
    source.serve({ role: 'editor' }, ch);
    const states = () => ch.sent.filter(m => m.t === 'save-state');
    assert.deepEqual(states().at(-1), { t: 'save-state', saveStatus: 'saved' });
    ch.emit({ t: 'ops', batch: { batchId: 'b', origin: HUMAN, base: 1, ops: [{ op: 'edit', id: 'p1', find: 'First', replace: 'New' }] } });
    assert.deepEqual(states().at(-1), { t: 'save-state', saveStatus: 'dirty' });
    ch.emit({ t: 'save', action: 'save', requestId: 'q1' });
    await wait(0);
    assert.equal(states().at(-1).saveStatus, 'saving');
    finish({ status: 'saved', version: 'v2' });
    await wait(0);
    assert.deepEqual(states().at(-1), { t: 'save-state', saveStatus: 'saved' });
    assert.deepEqual(ch.sent.find(m => m.t === 'save-result'), { t: 'save-result', requestId: 'q1', ok: true });
    const count = states().length;
    internals(source).setFocus(['p1']);
    assert.equal(states().length, count, 'unchanged state is not resent');
  });

  it('a save that meets a conflict answers not ok', async () => {
    const source = createJinshuSource({ key: 'w3', defaultDoc: lesson(), save: async () => ({ status: 'conflict', remoteDoc: lesson(), remoteVersion: 'v9' }) });
    const ch = fakeChannel();
    source.serve({ role: 'editor' }, ch);
    ch.emit({ t: 'ops', batch: { batchId: 'b', origin: HUMAN, base: 1, ops: [{ op: 'edit', id: 'p1', find: 'First', replace: 'New' }] } });
    ch.emit({ t: 'save', action: 'save', requestId: 'q1' });
    await wait(0);
    assert.deepEqual(ch.sent.find(m => m.t === 'save-result'), { t: 'save-result', requestId: 'q1', ok: false });
  });
});

describe('focus belongs to each editor', () => {
  const AGENT = { kind: 'agent', id: 'codex' };
  const agentOp = (source, id) => source.apply({ batchId: `a${id}${source.getState().revision}`, origin: AGENT, base: source.getState().revision, ops: [{ op: 'edit', id, find: 'paragraph', replace: 'para' }] });

  it("one editor blurring keeps another's focus, and a closed editor's focus goes", async () => {
    const source = createJinshuSource({ key: 'w3', defaultDoc: lesson() });
    const one = fakeChannel();
    const two = fakeChannel();
    source.serve({ role: 'editor' }, one);
    source.serve({ role: 'editor' }, two);
    one.emit({ t: 'focus', blockIds: ['p1'] });
    two.emit({ t: 'focus', blockIds: ['p2'] });
    two.emit({ t: 'focus', blockIds: [] });
    assert.deepEqual(source.getState().focusIds, ['p1']);
    assert.ok(agentOp(source, 'p1').suggestionId, 'still downgraded on the focused block');
    await one.close();
    assert.deepEqual(source.getState().focusIds, []);
    assert.equal(agentOp(source, 'p1').suggestionId, undefined);
  });
});

describe('a draft edited back to what was saved is clean', () => {
  it('undo to the saved content clears dirty; redo makes it dirty again', () => {
    const source = createJinshuSource({ key: 'w3', defaultDoc: lesson() });
    source.apply({ batchId: 'e', origin: HUMAN, base: 1, ops: [{ op: 'text', target: { blockId: 'p1' }, from: 0, to: 5, insert: [{ text: 'Only' }] }] });
    assert.notEqual(source.getState().saveStatus, 'saved');
    source.undo();
    assert.equal(source.getState().saveStatus, 'saved');
    assert.equal(source.getState().saveStatus, 'saved');
    source.redo();
    assert.notEqual(source.getState().saveStatus, 'saved');
  });

  it('retyping the saved text by hand is clean too', () => {
    const source = createJinshuSource({ key: 'w3', defaultDoc: lesson() });
    source.apply({ batchId: 'a', origin: HUMAN, base: 1, ops: [{ op: 'text', target: { blockId: 'p1' }, from: 0, to: 5, insert: [{ text: 'Only' }] }] });
    source.apply({ batchId: 'b', origin: HUMAN, base: source.getState().revision, ops: [{ op: 'text', target: { blockId: 'p1' }, from: 0, to: 4, insert: [{ text: 'First' }] }] });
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

  it('a rewrite based before a later edit is refused, even on a one-block document', () => {
    const source = createJinshuSource({ key: 'rw1', defaultDoc: createDocument({ blocks: [paragraph('Draft', { id: 'p' })] }) });
    const agentBase = source.getState().revision;
    source.apply(batch(HUMAN, agentBase, [{ op: 'text', target: { blockId: 'p' }, from: 5, to: 5, insert: [{ text: ' with my edits' }] }]));
    const res = source.apply(batch(AGENT, agentBase, [{ op: 'rewrite', markup: '<p id="p">Agent version</p>' }]));
    assert.ok(res.problems.some(p => p.severity === 'error'));
    assert.equal(text(source, 'p'), 'Draft with my edits');
  });

  it('a rewrite touches every block it replaces: history names them, and a later edit to one is stale', () => {
    const source = createJinshuSource({ key: 'rw2', guardLargeAgentEdits: false, defaultDoc: two('One', 'Two') });
    const before = source.getState().revision;
    source.apply(batch(AGENT, before, [{ op: 'rewrite', markup: '<p id="p">One!</p><p id="q">Two</p>' }]));
    assert.deepEqual([...source.getState().history.at(-1).blockIds].sort(), ['p', 'q']);
    const stale = source.apply(batch(HUMAN, before, [{ op: 'text', target: { blockId: 'q' }, from: 3, to: 3, insert: [{ text: '?' }] }]));
    assert.ok(stale.problems.some(p => p.severity === 'error'));
    assert.equal(text(source, 'q'), 'Two');
  });

  it('a suggested rewrite goes stale when any block changes after it', () => {
    const source = createJinshuSource({ key: 'rw3', defaultDoc: two('One', 'Two') });
    source.apply(batch(AGENT, source.getState().revision, [{ op: 'rewrite', markup: '<p id="p">One!</p><p id="q">Two!</p>' }], 'suggest'));
    source.apply(batch(HUMAN, source.getState().revision, [{ op: 'text', target: { blockId: 'q' }, from: 3, to: 3, insert: [{ text: ' mine' }] }]));
    assert.deepEqual(source.getState().suggestions.map(s => s.status), ['stale']);
    source.review('accept');
    assert.equal(text(source, 'q'), 'Two mine');
  });

  it('undo moves text under a pending suggestion, so the suggestion goes stale instead of landing at old offsets', () => {
    const source = createJinshuSource({ key: 'un1', defaultDoc: two() });
    source.apply(batch(HUMAN, source.getState().revision, [{ op: 'text', target: { blockId: 'p' }, from: 0, to: 0, insert: [{ text: 'Well, ' }] }]));
    source.apply(batch(AGENT, source.getState().revision, [{ op: 'edit', id: 'p', find: 'world', replace: 'there' }], 'suggest'));
    source.undo();
    assert.equal(text(source, 'p'), 'Hello world');
    const pending = (source.getState().suggestions ?? []).filter(s => s.status !== 'stale');
    assert.equal(pending.length, 0);
  });

  it('redo over a later change by someone else is refused, not replayed at old positions', () => {
    const source = createJinshuSource({ key: 'un2', defaultDoc: two() });
    source.apply(batch(HUMAN, source.getState().revision, [{ op: 'text', target: { blockId: 'p' }, from: 5, to: 5, insert: [{ text: ', dear' }] }]));
    source.undo();
    source.apply(batch(AGENT, source.getState().revision, [{ op: 'edit', id: 'p', find: 'Hello world', replace: 'Goodbye' }]));
    const res = source.redo();
    assert.ok(res.problems.some(p => p.code === 'REJECTED'));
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
    source.apply(batch(AGENT, base, [
      { op: 'replace', id: 'l', markup: '<list id="l" style="bullet"><li id="li1">Buy oat milk and bread</li></list>' },
      { op: 'replace', id: 'qt', markup: '<quote id="qt"><p id="p1">A</p></quote>' },
    ]));
    const res = source.apply(batch(HUMAN, base, [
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
    const edit = (id, find) => source.apply(batch(AGENT, source.getState().revision, [{ op: 'edit', id, find, replace: 'CHANGED' }]));
    assert.ok(edit('li1', 'milk').suggestionId);
    assert.ok(edit('p1', 'Quoted').suggestionId);
    assert.equal(edit('p', 'Plain').suggestionId, undefined);
    assert.equal(text(source, 'p'), 'CHANGED');
  });

  it("an editor's own undo is its own change: its next edit based before it is not stale", () => {
    const source = createJinshuSource({ key: 'w3', defaultDoc: two('One', 'Two') });
    const editor = fakeChannel();
    source.serve({ doc: 'w3', role: 'editor' }, editor);
    const opened = source.getState().revision;
    editor.emit({ t: 'ops', batch: batch(HUMAN, opened, [{ op: 'text', target: { blockId: 'q' }, from: 3, to: 3, insert: [{ text: '!' }] }]) });
    editor.emit({ t: 'history', action: 'undo' });
    assert.equal(text(source, 'q'), 'Two');
    editor.emit({ t: 'ops', batch: batch(HUMAN, opened, [{ op: 'text', target: { blockId: 'q' }, from: 0, to: 3, insert: [{ text: 'Three' }] }]) });
    assert.equal(text(source, 'q'), 'Three');
    // Another editor still sees the undo as a change it has not read.
    const stale = source.apply(batch(HUMAN, opened, [{ op: 'text', target: { blockId: 'q' }, from: 0, to: 0, insert: [{ text: 'y' }] }]));
    assert.ok(stale.problems.some(p => p.severity === 'error'));
  });

  it('undoing a batch is refused when a later batch from the same origin holds offsets into what it changed', () => {
    const source = createJinshuSource({ key: 'so1', defaultDoc: two('The quick fox', 'z') });
    source.apply(batch(AGENT, source.getState().revision, [{ op: 'edit', id: 'p', find: 'quick', replace: 'very quick brown' }]));
    const a1 = source.getState().history.at(-1).batchId;
    source.apply(batch(AGENT, source.getState().revision, [{ op: 'mark', target: { blockId: 'p' }, from: 21, to: 24, add: { bold: true } }]));
    const res = source.undo({ batchId: a1 });
    assert.ok(res.problems.some(p => p.code === 'REJECTED'));
    assert.deepEqual(source.getState().doc.blocks[0].runs, [{ text: 'The very quick brown ' }, { text: 'fox', bold: true }]);
  });

  it('a read since a revision older than the kept history still shows every block changed since', () => {
    const source = createJinshuSource({ key: 'since', defaultDoc: createDocument({ blocks: [paragraph('Early', { id: 'p' }), paragraph('', { id: 'q' }), paragraph('', { id: 'r' })] }) });
    const since = source.getState().revision;
    source.apply(batch(HUMAN, since, [{ op: 'text', target: { blockId: 'p' }, from: 5, to: 5, insert: [{ text: '!' }] }]));
    for (let i = 0; i < 220; i++) {
      const id = i % 2 ? 'q' : 'r';
      const at = Math.floor(i / 2);
      source.apply(batch(HUMAN, source.getState().revision, [{ op: 'text', target: { blockId: id }, from: at, to: at, insert: [{ text: 'a' }] }]));
    }
    assert.ok(!source.getState().history.some(h => h.blockIds.includes('p')), 'the first batch left the history');
    assert.match(source.agent({ kind: 'agent', id: 'reader' }).read({ since }).view, /Early!/);
  });

  it('history keeps the latest batches only, and undo still works after the cap', () => {
    const source = createJinshuSource({ key: 'cap', defaultDoc: two('', '') });
    // Alternating blocks keeps typing from coalescing into one batch.
    for (let i = 0; i < 260; i++) {
      const id = i % 2 ? 'q' : 'p';
      const at = Math.floor(i / 2);
      source.apply(batch(HUMAN, source.getState().revision, [{ op: 'text', target: { blockId: id }, from: at, to: at, insert: [{ text: 'a' }] }]));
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

describe('loading a document with repeated ids', () => {
  it('serves it with each id once, so an edit to either block lands', () => {
    const defaultDoc = { version: 1, blocks: [{ id: 'p', type: 'paragraph', runs: [{ text: 'one' }] }, { id: 'p', type: 'paragraph', runs: [{ text: 'two' }] }] };
    const source = createJinshuSource({ key: 'dup', defaultDoc });
    const { doc, problems } = source.getState();
    assert.equal(doc.blocks[0].id, 'p');
    assert.notEqual(doc.blocks[1].id, 'p');
    assert.deepEqual(problems.filter(p => p.severity === 'error'), []);
    const second = doc.blocks[1].id;
    const res = source.apply({ batchId: 'b1', origin: { kind: 'human', id: 'me' }, base: source.getState().revision, mode: 'direct', ops: [{ op: 'edit', id: second, find: 'two', replace: 'deux' }] });
    assert.deepEqual(res.problems.filter(p => p.severity === 'error'), []);
    assert.equal(plainText(source.getState().doc.blocks[1].runs), 'deux');
    assert.equal(plainText(source.getState().doc.blocks[0].runs), 'one');
  });
});
