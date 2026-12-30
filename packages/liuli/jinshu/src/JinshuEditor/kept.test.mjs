import { test } from 'node:test';
import assert from 'node:assert/strict';
import { labelOf, open } from '../testing/editor.mjs';
import { agentAs, conflictOf, suggestionsOf } from '../testing/source.mjs';
import { audio, codeBlock, createDocument, details, fileBlock, image, paragraph, plainText, table } from '../schema/internal.ts';

const formats = ['json', 'markdown'];
const address = 'https://example.org/fruit';
const press = async (e, ...names) => {
  for (const name of names) {
    let node = typeof name === 'function' ? name(e) : e.byLabel(name) ?? e.screen.getByText(name);
    while (node && node.tag !== 'button') node = node.parent;
    assert.ok(node, name);
    e.screen.press(node);
    await e.settle();
  }
};
const change = async (e, op) => {
  assert.equal(e.source.apply([op], { by: 'person' }).status, 'applied');
  await e.settle();
};
const words = doc => doc.blocks.map(b => plainText(b.runs));

test('a copied block keeps the way its author wrote the Markdown in the saved file', async () => {
  const e = await open('markdown', 'Pick __one__\n\nEnd\n');
  await e.into('Pick one');
  await e.key('Escape');
  e.screen.copy(e.held());
  await e.settle();
  await e.into('End');
  await e.key('Escape');
  await e.paste(e.screen.clipboard.at(-1));
  await e.save();
  assert.equal(e.file.text, 'Pick __one__\n\nEnd\n\nPick __one__\n');
  e.close();
});

test('a warning while typing lets you correct a language name before saving Markdown', async () => {
  for (const format of formats) {
    const e = await open(format, createDocument({ blocks: [codeBlock('run')] }));
    await press(e, 'Edit code');
    const type = async language => {
      e.screen.type(e.byLabel('Language'), language);
      await e.settle();
    };
    const alerts = () => e.screen.queryAll(n => n.props.role === 'alert').length;
    const before = alerts();
    await type('plain text');
    assert.equal(alerts(), before + (format === 'markdown' ? 1 : 0), format);
    if (format === 'markdown') {
      await type(' plain ');
      assert.equal(alerts(), before);
    }
    await e.save();
    assert.equal(e.stored().blocks[0].language, format === 'markdown' ? 'plain' : 'plain text');
    e.close();
  }
});

const fields = [
  ['code', 'Code', codeBlock('red'), ['Edit code']],
  ['language', 'Language', codeBlock('run', { language: 'red' }), ['Edit code']],
  ['cell', 'Row 1, column 1', table(['Color'], [['red']]), ['red']],
  ['alt', 'Alt text', image(address, { alt: 'red' }), ['red', e => e.screen.getByText('red')], 'markdown'],
  ['filename', 'File name', codeBlock('run', { filename: 'red' }), ['Edit code'], 'json'],
  ['caption', 'Caption', image(address, { alt: 'Map', caption: 'red' }), ['Map', 'red'], 'json'],
  ['summary', 'Summary', details('red', [paragraph('Map')]), ['red'], 'json'],
  ['document', 'Document title', paragraph('Map'), ['Edit document title'], 'json'],
  ['alt', 'Alt text', image(address, { alt: 'red' }), ['red', 'More', 'Alt text'], 'json'],
  ['title', 'Title', audio(address, { title: 'red' }), ['Audio: red', 'More', 'Title'], 'json'],
  ['name', 'File name', fileBlock(address, 'red'), ['File: red', 'More', 'Name and description'], 'json'],
  ['description', 'File description', fileBlock(address, 'Map', { description: 'red' }), ['File: Map', 'More', 'Name and description'], 'json'],
];

async function eachField(check) {
  for (const [key, name, block, steps, only] of fields) for (const format of only ? [only] : formats) {
    const where = [format, block.type, name].join(' ');
    const e = await open(format, createDocument({ blocks: [block], ...(key === 'document' ? { title: 'red' } : {}) }));
    const field = () => e.screen.queryAll(n => ['input', 'textarea'].includes(n.tag) && labelOf(n) === name)[0];
    const read = doc => {
      const [first] = doc.blocks;
      if (key === 'document') return doc.title;
      if (key === 'cell') return plainText(first.rows[1].cells[0].runs);
      return Array.isArray(first[key]) ? plainText(first[key]) : first[key];
    };
    const other = text => {
      const [{ id, rows }] = e.doc().blocks;
      if (key === 'document') return change(e, { op: 'set-meta', title: text });
      if (['cell', 'summary', 'caption'].includes(key)) {
        const field = key === 'cell' ? { cell: [rows[1].id, 0] } : key;
        return change(e, { op: 'edit', id, field, find: 'red', replace: text });
      }
      return change(e, { op: 'update', id, attributes: { [key]: text } });
    };
    const done = async () => { if (steps.includes('More')) await press(e, 'Done'); };
    await press(e, ...steps);
    await check({ e, where, field, read, other, done });
    e.close();
  }
}

test('one Undo removes the pasted words and picture together and keeps what you typed before', () =>
  eachField(async ({ e, where, field, read, done }) => {
    e.screen.type(field(), 'reds');
    await e.settle();
    e.screen.paste(field(), {
      text: 'blue', selection: { start: 0, end: 3 },
      files: [{ name: 'map.png', type: 'image/png', path: 'lx://temp/map', size: 51 }],
    });
    await e.settle();
    await done();
    await e.save();
    const result = doc => [read(doc), ...doc.blocks.slice(1).map(b => b.src)];
    assert.deepEqual(result(e.stored()), ['blues', 'https://cdn.example/map.png'], where);
    await e.undo();
    assert.deepEqual(result(e.doc()), ['reds'], where);
  }));

test('pasting over a selection while composing keeps the prefix another writer added', () =>
  eachField(async ({ e, where, field, read, other, done }) => {
    e.screen.type(field(), 'reds', { composing: true });
    await e.settle();
    await other('darkred');
    e.screen.paste(field(), { text: 'blue', selection: { start: 0, end: 3 } });
    await e.settle();
    await done();
    await e.save();
    assert.equal(read(e.stored()), 'darkblues', where);
  }));

test('indenting stops when someone else changed the same code and both versions can be kept', async () => {
  for (const format of formats) {
    const e = await open(format, createDocument({ blocks: [codeBlock('run')] }));
    await press(e, 'Edit code');
    await e.type('One', { by: 'word' });
    await change(e, { op: 'update', id: e.doc().blocks[0].id, attributes: { code: 'runTwo' } });
    await e.key('Tab', [0, 0]);
    assert.equal(e.value(), 'runTwo', format);
    await press(e, 'Insert below');
    await e.save();
    assert.deepEqual(e.stored().blocks.map(b => b.code), ['runTwo', 'runOne'], format);
    e.close();
  }
});

test('a link opened while composing follows its word or gives the address back if the word changes', async () => {
  for (const format of formats) for (const [find, replace] of [['apples', 'pears'], ['Pick', 'Always pick']]) {
    const e = await open(format, createDocument({ blocks: [paragraph('Pick')] }));
    await e.into('Pick');
    e.screen.type(e.field(), 'Pick apples', { composing: true });
    await e.settle();
    await e.key('Mod+K', [5, 11]);
    e.screen.type(e.byLabel('Link address'), address);
    await e.settle();
    await change(e, { op: 'edit', id: e.doc().blocks[0].id, find, replace });
    if (find === 'apples') {
      assert.ok(!e.byLabel('Link address'), format);
      await press(e, 'Insert below');
      await e.save();
      assert.deepEqual(words(e.stored()), ['Pick pears', address], format);
    } else {
      e.screen.key(e.byLabel('Link address'), 'Enter');
      await e.settle();
      await e.save();
      assert.deepEqual(e.stored().blocks[0].runs, [{ text: 'Always pick ' }, { text: 'apples', link: address }], format);
    }
    e.close();
  }
});

test('when a paragraph disappears, you can recover what you typed in a panel', async () => {
  for (const format of formats) for (const [name, text] of [
    ['Link address', address], ['Link text', 'Oranges'], ['LaTeX equation', 'x+y'],
  ]) {
    const e = await open(format, createDocument({ blocks: [paragraph('Fruit'), paragraph('End')] }));
    await e.into('Fruit');
    if (name === 'LaTeX equation') await press(e, 'Equation');
    else await e.key('Mod+K', [0, 5]);
    e.screen.type(e.byLabel(name), text);
    await e.settle();
    await change(e, { op: 'delete', id: e.doc().blocks[0].id });
    await press(e, 'Insert below');
    await e.save();
    assert.deepEqual(words(e.stored()), ['End', text], name);
    e.close();
  }
});

async function overlap(e) {
  await e.into('Pick');
  await e.type(' apples', { by: 'word' });
  await change(e, { op: 'edit', id: e.doc().blocks[0].id, find: 'Pick', replace: 'Pick pears' });
}

test('the app learns when overlapping edits stop a save', () =>
  eachField(async ({ e, where, field, read, other, done }) => {
    e.screen.type(field(), 'reds');
    await e.settle();
    await other('redder');
    assert.deepEqual(await e.save(), { status: 'refused', reason: 'unfinished-text' }, where);
    assert.equal(e.file.saves, 0, where);
    assert.equal(read(e.doc()), 'redder', where);
    await done();
    await press(e, 'Dismiss', 'Insert below');
    await e.save();
    const saved = e.stored();
    assert.equal(read(saved), 'redder', where);
    assert.ok(saved.blocks.some(b => (b.code ?? plainText(b.runs ?? [])) === 'reds'), where);
  }));

test('rejecting a suggestion waits while you recover an overlapping edit', async () => {
  for (const format of formats) {
    const e = await open(format, createDocument({ blocks: [paragraph('Pick'), paragraph('End')] }));
    agentAs(e.source, { kind: 'agent', id: 'a' }).apply([
      { op: 'edit', id: e.doc().blocks[1].id, find: 'End', replace: 'Finish' },
    ], { mode: 'suggest', base: e.source.getState().revision });
    await e.settle();
    await overlap(e);
    await press(e, 'Reject');
    assert.equal(suggestionsOf(e.source).length, 1, format);
    await press(e, 'Insert below', 'Reject');
    assert.equal(suggestionsOf(e.source).length, 0);
    assert.deepEqual(words(e.doc()), ['Pick pears', 'Pick apples', 'End']);
    e.close();
  }
});

test('comparing or taking the saved version waits while you recover an overlapping edit', async () => {
  for (const format of formats) for (const action of ['Compare', 'Use saved version']) {
    const e = await open(format, createDocument({ blocks: [paragraph('Pick'), paragraph('End')] }));
    await e.into('End');
    await e.type(' here', { by: 'word' });
    await e.key('Escape');
    e.file.text = e.file.text.replace('End', 'Done');
    e.file.version++;
    assert.equal((await e.save()).status, 'conflict');
    await overlap(e);
    await press(e, action);
    assert.ok(conflictOf(e.source), action);
    assert.equal(e.screen.queryAll(n => n.props.role === 'dialog').length, 0, action);
    await press(e, 'Insert below');
    assert.deepEqual(words(e.doc()), ['Pick pears', 'Pick apples', 'End here']);
    await press(e, action);
    if (action === 'Compare') assert.equal(e.screen.queryAll(n => n.props.role === 'dialog').length, 1);
    else assert.deepEqual(words(e.doc()), ['Pick', 'Done']);
    e.close();
  }
});
