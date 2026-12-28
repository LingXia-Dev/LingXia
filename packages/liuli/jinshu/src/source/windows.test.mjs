import { test } from 'node:test';
import assert from 'node:assert/strict';
import { wait } from '../testing/clock.mjs';
import { asideOf, createJinshuSource, fakeChannel, serveOn, suggestionsOf } from '../testing/source.mjs';
import { audio, createDocument, documentToMarkdown, fileBlock, heading, image, markdownToDocument, paragraph, plainText, table, tableRow, video } from '../schema/internal.ts';
import { createJinshuSources } from './index.ts';

const grid = (pay = 'Pay', tax = 'Tax') => table(tableRow(['Name', pay, tax], { id: 'h' }), [
  tableRow(['Ann', '0', '0'], { id: 'ann' }), tableRow(['Ben', '0', '0'], { id: 'ben' }),
], { id: 't' });
const column = (action, index, toIndex) => ({ op: 'table-column', action, id: 't', index, ...(toIndex === undefined ? {} : { toIndex }) });
const row = (action, rowId, before) => ({ op: 'table-row', action, id: 't', rowId, ...(before ? { before } : {}) });
const field = { cell: ['ann', 1] };
const words = { op: 'text', target: { blockId: 't', field }, from: 0, to: 1, insert: [{ text: '800' }] };
const edit = { op: 'edit', id: 't', field, find: '0', replace: '800' };
const swap = column('move', 1, 2);
const replace = block => ({ op: 'replace', id: 't', blocks: [block] });
const person = { by: 'person' };
const channelOf = source => {
  const channel = fakeChannel();
  serveOn(source, { role: 'editor' }, channel);
  return channel;
};
const url = name => 'https://cdn.example/' + name;

for (const format of ['json', 'markdown']) {
  const read = text => format === 'json' ? JSON.parse(text) : markdownToDocument(text).doc;
  const open = (blocks, media) => {
    let saved;
    const source = createJinshuSource({ key: 'w', defaultDoc: createDocument({ blocks }), format, media,
      save: async ({ text }) => (saved = text, { status: 'saved', version: '2' }) });
    const save = async () => {
      const result = await source.save();
      assert.equal(result.status, 'saved', JSON.stringify(result));
      return read(saved ?? source.file());
    };
    return { source, save };
  };
  test(format + ' cell edits, suggestions and unfinished fields follow the same row and column', async () => {
    for (const [name, ops, index, turn] of [
      ['equal columns', [swap], 2], ['equal undone', [swap], 1, 'undo'],
      ['move twice', [swap, column('move', 2, 0)], 0], ['move', [swap], 2], ['insert', [column('insert', 0)], 2], ['delete before', [column('delete', 0)], 0],
      ['move row', [row('move', 'ben', 'ann')], 1], ['insert row', [row('insert', 'eve', 'ann')], 1],
      ['move both', [row('move', 'ben', 'ann'), swap], 2], ['replace', [replace(grid('Tax', 'Pay'))], 2],
      ['undo', [swap], 1, 'undo'], ['redo', [swap], 2, 'redo'],
      ['delete then insert', [column('delete', 1), column('insert', 1)]],
      ['delete undone', [column('delete', 1)], 1, 'undo'],
      ['delete row', [row('delete', 'ann')]], ['delete column', [column('delete', 1)]],
      ['replace the column', [replace(grid('Net'))]], ['paste over it', [{ ...words, insert: [{ text: '400' }] }]],
    ]) for (const how of ['field', 'sent', 'followed', 'agent', 'suggest', 'waiting']) {
      const why = name + ' ' + how;
      const { source, save } = open([name.startsWith('equal') ? grid('Pay', 'Pay') : grid()]);
      const agent = source.agent({ id: 'helper' });
      const base = agent.read().revision;
      const page = channelOf(source);
      if (how === 'field' || how === 'followed') page.emit({ t: 'typing', typed: { base, ops: [words] } });
      if (how === 'waiting') assert.equal(agent.apply([edit], { base }).status, 'suggested', why);
      assert.equal(source.apply(ops, person).status, 'applied', why);
      if (turn) assert.equal(source.undo().status, 'applied', why);
      if (turn === 'redo') assert.equal(source.redo().status, 'applied', why);
      const gone = index === undefined;
      if (how === 'sent') {
        page.emit({ t: 'ops', batch: { origin: { kind: 'person', id: 'me' }, batchId: 'typed', base, ops: [words] } });
        assert.equal(page.sent.findLast(m => m.batchId === 'typed')?.t, gone ? 'reject' : 'ack', why);
      }
      if (how === 'followed' && !gone) {
        const moved = { ...words, target: { blockId: 't', field: { cell: ['ann', index] } } };
        page.emit({ t: 'ops', batch: { origin: { kind: 'person', id: 'me' }, batchId: 'followed', base: source.getState().revision, ops: [moved] } });
      }
      await page.close();
      if (how === 'followed' && !gone) assert.equal(asideOf(source) ?? null, null, why);
      if (how === 'agent' || how === 'suggest') {
        const answer = agent.apply([edit], { base, mode: how === 'agent' ? 'direct' : 'suggest' });
        assert.equal(answer.status, gone ? 'refused' : how === 'agent' ? 'applied' : 'suggested', why);
        if (gone) assert.equal(answer.reason, 'changed-since', why);
      }
      if (how === 'waiting' || (how === 'suggest' && !gone)) {
        assert.equal(suggestionsOf(source)[0]?.status, gone ? 'outdated' : 'pending', why);
        if (!gone) assert.equal(source.answerAllSuggestions('accept').status, 'applied', why);
      }
      if (gone && ['sent', 'field', 'followed'].includes(how)) assert.match(asideOf(source)?.text ?? '', /800/, why);
      for (const doc of [source.getState().doc, await save()]) {
        const rows = doc.blocks[0].rows.map(r => r.cells.map(c => plainText(c.runs)));
        assert.equal(rows.flat().filter(value => value === '800').length, gone ? 0 : 1, why);
        if (!gone) assert.deepEqual([rows[0][index], rows[name.includes('row') || name === 'move both' ? 2 : 1][index]], ['Pay', '800'], why);
      }
    }
  });

  test(format + ' a document edge counts from the last whole read, including after a partial read', async () => {
    for (const at of [{ start: 'doc' }, { end: 'doc' }]) for (const mode of ['suggest', 'direct']) {
      const { source, save } = open([heading(1, 'Private'), paragraph('End', { id: 'p' })]);
      const agent = source.agent({ id: 'helper' });
      const base = agent.read().revision;
      source.apply([{ op: 'insert', at: { end: 'doc' }, blocks: [heading(1, 'Public')] }], person);
      agent.read({ range: { from: 'p', to: 'p' } });
      const ops = [{ op: 'insert', at, blocks: [paragraph('Payroll')] }];
      const result = agent.apply(ops, { mode });
      assert.equal(result.status, at.end ? 'refused' : mode === 'direct' ? 'applied' : 'suggested');
      if (at.end) assert.equal(result.reason, 'changed-since');
      assert.equal(source.apply([{ op: 'insert', at, blocks: [paragraph('Mine')] }], { ...person, base }).status, 'applied');
      for (const doc of [source.getState().doc, await save()]) {
        assert.match(JSON.stringify(doc), /Mine/);
        assert.equal(JSON.stringify(doc).includes('Payroll'), !!at.start && mode === 'direct');
      }
    }
  });

  test(format + ' a reused version never restores a draft over another file', async () => {
    for (const how of ['restart', 'second window', 'move', 'refresh']) {
      const device = new Map();
      const storage = { get: async k => structuredClone(device.get(k)), set: async (k, v) => void device.set(k, structuredClone(v)), delete: async k => void device.delete(k) };
      const file = text => {
        const doc = createDocument({ blocks: [heading(1, 'Notes', { id: 'h' }), paragraph(text, { id: 'p' })] });
        return format === 'json' ? JSON.stringify(doc) : documentToMarkdown(doc).text;
      };
      let text = file('Payroll');
      const writes = [];
      const start = (saveMode = 'auto') => createJinshuSources(() => ({ format, storage, saveMode, load: async () => ({ text, version: '1' }),
        ...(!['second window', 'refresh'].includes(how) ? { getVersion: async () => ({ version: '1' }) } : {}), save: async request => (writes.push(request.text), { status: 'saved', version: '2' }) }));
      const docs = start('manual');
      const first = await docs.open('k');
      const id = first.getState().doc.blocks[1].id;
      first.apply([{ op: 'edit', id, find: 'Payroll', replace: 'Secret' }], person);
      await wait(5);
      const next = start();
      if (how === 'move') assert.equal((await docs.moveDraft('k', 'new')).status, 'moved');
      let source;
      if (how === 'refresh') source = await next.open('k');
      text = file('Minutes');
      if (how === 'second window') {
        assert.equal((await first.refresh()).status, 'conflict');
        assert.equal((await first.save()).status, 'conflict');
      }
      if (source) await source.refresh();
      else source = await next.open(how === 'move' ? 'new' : 'k');
      assert.doesNotMatch(JSON.stringify(source.getState().doc), /Secret/, how);
      assert.equal(asideOf(source)?.reason, 'other-document', how);
      assert.match(asideOf(source).text, /Secret/, how);
      await wait(2000);
      assert.equal(writes.length, 0, how);
    }
  });

  test(format + ' equivalent files restore the draft and a version check skips the next loads', async () => {
    for (const way of format === 'json' ? ['text', 'doc'] : ['text']) {
      const disk = new Map();
      const storage = { get: async k => structuredClone(disk.get(k)), set: async (k, v) => void disk.set(k, structuredClone(v)), delete: async k => void disk.delete(k) };
      let loads = 0;
      let file = createDocument({ blocks: [paragraph('One'), paragraph('Two')] });
      let text = format === 'json' ? JSON.stringify(file) : documentToMarkdown(file).text;
      const open = () => createJinshuSources(() => ({
        format, storage, saveMode: 'manual',
        getVersion: async () => ({ version: '1' }),
        load: async () => (++loads, { version: '1', ...(way === 'doc' ? { doc: file } : { text }) }),
        save: async () => ({ status: 'saved', version: '2' }),
      })).open('w');
      const first = await open();
      const id = first.getState().doc.blocks[1].id;
      first.apply([{ op: 'edit', id, find: 'Two', replace: 'Unsaved' }], person);
      await wait(5);
      if (format === 'json') {
        file = JSON.parse(text, (_, v) => v && typeof v === 'object' && !Array.isArray(v) ? Object.fromEntries(Object.entries(v).reverse()) : v);
        text = JSON.stringify(file);
      } else text = text.trimEnd().replaceAll('\n', '\r\n');
      const next = await open();
      assert.equal(plainText(next.getState().doc.blocks[1].runs), 'Unsaved', way);
      assert.equal(asideOf(next), undefined);
      for (const s of [first, next, next]) assert.equal((await s.refresh()).status, 'unchanged');
      assert.equal(loads, 2, way);
    }
  });

  test(format + ' a local file brought back from another draft still asks for its upload', async () => {
    const disk = new Map();
    const storage = { get: async k => structuredClone(disk.get(k)), set: async (k, v) => void disk.set(k, structuredClone(v)), delete: async k => void disk.delete(k) };
    let body = 'One';
    const open = () => createJinshuSources(() => ({
      format, storage, saveMode: 'manual',
      media: { pick: async () => null, upload: () => new Promise(() => {}) },
      load: async () => ({ version: '1', text: format === 'json' ? JSON.stringify(createDocument({ blocks: [paragraph(body, { id: 'p' })] })) : body }),
    })).open('w');
    const first = await open();
    channelOf(first).emit({ t: 'media', action: 'files', at: { end: 'doc' }, files: [{ path: 'lx://temp/pic', name: 'pic', size: 1, type: 'image/png' }] });
    await wait(10);
    body = 'Another';
    await open();
    await wait(10);
    const again = await open();
    const { id, kind } = asideOf(again);
    channelOf(again).emit({ t: 'answer', id, kind, answer: 'insert' });
    await wait(0);
    const photo = again.getState().doc.blocks.find(b => b.type === 'image');
    assert.equal(again.getState().waiting.find(w => w.kind === 'failed-upload')?.id, photo.id);
  });

  test(format + ' a conflict keeps its answer through formatting changes alone', async () => {
    const file = value => {
      const doc = createDocument({ blocks: [paragraph(value, { id: 'p' })] });
      return format === 'json' ? JSON.stringify(doc) : documentToMarkdown(doc).text;
    };
    let text = file('One');
    const source = await createJinshuSources(() => ({
      format, saveMode: 'manual', load: async () => ({ text, version: '1' }),
      save: async () => ({ status: 'saved', version: '2' }),
    })).open('w');
    const id = source.getState().doc.blocks[0].id;
    source.apply([{ op: 'edit', id, find: 'One', replace: 'Mine' }], person);
    text += '\n';
    assert.equal((await source.refresh()).status, 'unchanged');
    text = file('Theirs');
    const first = await source.refresh();
    assert.equal(first.status, 'conflict');
    text += '\n';
    assert.deepEqual(await source.refresh(), first);
    text = file('Third');
    const later = await source.refresh();
    assert.notEqual(later.id, first.id);
    assert.equal((await source.answerConflict(later.id, 'theirs')).status, 'settled');
    assert.equal(plainText(source.getState().doc.blocks[0].runs), 'Third');
    assert.equal((await source.refresh()).status, 'unchanged');
  });

  test(format + ' a second choice only warns a different page', async () => {
    for (const upload of [false, true]) for (const same of [false, true]) {
      const block = image(url('old'));
      const answers = [];
      const pending = () => new Promise(resolve => answers.push(resolve));
      const { source, save } = open([block], { pick: async () => upload ? { file: { path: 'lx://temp/' + answers.length, name: 'pic', size: 1, type: 'image/png' } } : pending(), upload: pending });
      const [a, b, observer] = [channelOf(source), channelOf(source), channelOf(source)];
      for (const page of [a, same ? a : b]) {
        page.emit({ t: 'media', action: 'pick', kind: 'image', replacingId: block.id });
        await wait(0);
      }
      for (const i of [1, 0]) {
        answers[i]({ src: url(String(i)) });
        await wait(0);
      }
      assert.deepEqual([a, b, observer].map(c => c.sent.filter(m => m.t === 'refused' && m.action === 'pick').length), [same ? 0 : 1, 0, 0]);
      assert.equal(asideOf(source), undefined);
      assert.equal((await save()).blocks[0].src, url('1'));
    }
  });

  test(format + ' only the current choice can replace a file', async () => {
    const blocks = [image(url('old')), ...(format === 'json' ? [audio(url('old'), { cover: url('cover') }), video(url('old'), { poster: url('poster') }), fileBlock(url('old'), 'notes')] : [])];
    for (const block of blocks) for (const how of ['picker', 'local', 'app', 'agent', 'upload']) {
      let answer;
      const pending = () => new Promise(resolve => { answer = resolve; });
      const local = { file: { path: 'lx://temp/earlier', name: 'earlier', type: 'image/png', size: 10 } };
      const { source, save } = open([block], { pick: async () => how === 'upload' ? local : answer ? { src: url('later') } : pending(), upload: pending });
      const a = channelOf(source);
      const b = channelOf(source);
      const pick = { t: 'media', action: 'pick', kind: block.type, replacingId: block.id };
      a.emit(pick);
      await wait(0);
      const ops = [{ op: 'update', id: block.id, attributes: { src: url('later') } }];
      if (how === 'picker' || how === 'local') b.emit(pick);
      else if (how === 'agent') source.agent({ id: 'other' }).apply(ops, { mode: 'direct', base: source.getState().revision });
      else source.apply(ops);
      await wait(0);
      answer(how === 'local' ? local : { src: url('earlier') });
      await wait(0);
      assert.equal(source.getState().doc.blocks[0].src, url('later'), how);
      assert.ok(a.sent.some(msg => msg.t === 'refused' && msg.action === 'pick') || asideOf(source)?.text.includes('earlier'), how);
      assert.equal((await save()).blocks[0].src, url('later'), how);
    }
    for (const block of blocks.slice(1)) {
      let answer;
      const { source, save } = open([block], { pick: () => new Promise(resolve => { answer = resolve; }) });
      const key = { audio: 'cover', video: 'poster', file: 'name' }[block.type];
      channelOf(source).emit({ t: 'media', action: 'pick', kind: block.type, replacingId: block.id });
      await wait(0);
      source.apply([{ op: 'update', id: block.id, attributes: { [key]: url('mine') } }], person);
      answer({ src: url('new'), poster: url('other'), name: 'other' });
      await wait(0);
      for (const doc of [source.getState().doc, await save()]) assert.deepEqual([doc.blocks[0].src, doc.blocks[0][key]], [url('new'), url('mine')]);
    }
  });
}
