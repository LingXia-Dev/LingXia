import { test } from 'node:test';
import assert from 'node:assert/strict';
import { labelOf, open, pageOn, world } from '../testing/editor.mjs';
import { applyBatch, createJinshuSource, serveOn, suggestionsOf } from '../testing/source.mjs';
import { openerOf, renderPage } from '../testing/harness.mjs';
import { codeBlock, createDocument, createRegistry, defineBlock, heading, image, list, listItem, paragraph, plainText } from '../schema/internal.ts';

const words = doc => doc.blocks.map(b => b.code ?? b.src ?? plainText(b.runs));
const openAt = async (e, i) => { e.screen.press(openerOf(e.screen, e.doc().blocks[i].id)); await e.settle(); };
const opens = (e, text) => e.screen.queryAll(n => n.tag === 'button' && labelOf(n).includes(text))[0];
const button = (e, text) => e.screen.queryAll(n => n.tag === 'button' && n.props.enabled !== 0 && (labelOf(n) === text || (!labelOf(n) && n.children.some(c => c.text === text))))[0];
const press = async (e, node) => { assert.ok(node); e.screen.press(node); await e.settle(); };
/** The open field of a text, a title or code. */
const area = e => e.screen.queryAll(n => (n.tag === 'textarea' || n.tag === 'input') && /^(Edit |Code$|Document title$)/.test(labelOf(n)))[0];
const handedBack = e => e.texts().some(text => /your (text|last change) was not applied|could not be applied/.test(text));

for (const format of ['json', 'markdown']) {
  const two = async (doc, more) => {
    const a = await open(format, doc, more);
    return [a, await pageOn(a.source, { format, file: a.file })];
  };
  const settle = async (...pages) => { for (const e of [...pages, ...pages]) await e.settle(); };

  const files = [{ name: 'plot.png', path: 'lx://temp/plot.png', size: 42, type: 'image/png' }];

  test(`${format}: an attachment follows its note even when the empty line is gone`, async () => {
    const e = await open(format, createDocument({ blocks: [paragraph('Intro'), paragraph('')] }));
    if (format === 'markdown') { await e.into('Intro'); await e.key('Enter'); }
    else await openAt(e, 1);
    await e.paste({ text: '# Changes\n\nSee below', files });
    await e.rest(200);
    assert.deepEqual(words(e.doc()), ['Intro', 'Changes', 'See below', 'https://cdn.example/plot.png']);
    const placed = e.doc().blocks.slice(1).map(b => b.id), step = e.source.getState().history.at(-1);
    assert.ok(placed.every(id => step.blockIds.includes(id)), 'the step names the words and the picture');
    await e.undo();
    assert.deepEqual(words(e.doc()), ['Intro', '']);
    e.close();
  });

  test(`${format}: pasting a task and plain text splits the list before placing its attachment`, async () => {
    const e = await open(format, createDocument({ blocks: [list('bullet', [listItem('Old'), listItem('Next')]), paragraph('End')] }));
    await press(e, opens(e, 'Old'));
    await e.paste({ text: '- [x] Done\n\nNotes', html: '<ul><li><input type="checkbox" checked>Done</li></ul><p>Notes</p>', files: [{ name: 'notes.pdf', path: 'lx://temp/notes.pdf', size: 42, type: 'application/pdf' }] }, 0, 3);
    await e.rest(200);
    const [tasks, bullets, attached, end] = e.doc().blocks;
    assert.equal(tasks.style, 'task');
    assert.equal(tasks.items[0].checked, true);
    assert.equal(bullets.style, 'bullet');
    assert.deepEqual(bullets.items.map(i => [plainText(i.runs), i.checked]), [['Notes', undefined], ['Next', undefined]]);
    assert.equal(attached.src ?? plainText(attached.runs), format === 'json' ? 'https://cdn.example/notes.pdf' : 'notes.pdf');
    assert.equal(plainText(end.runs), 'End');
    e.close();
  });

  test(`${format}: clearing a changed field stops the key and explains why`, async () => {
    for (const key of ['Backspace', 'Enter', 'Undo']) {
      const [a, b] = await two(createDocument({ blocks: [paragraph('First'), paragraph('Pick')] }));
      await a.into('First'); await a.type(' step'); await a.key('Escape');
      await a.into('Pick'); a.screen.type(a.field(), ''); await a.settle();
      await b.into('Pick'); await b.type(' pears'); await b.key('Escape'); await settle(a, b);
      if (key === 'Undo') await a.undo(); else await a.key(key, [0, 0]);
      assert.deepEqual(words(a.doc()), ['First step', 'Pick pears'], key);
      assert.ok(handedBack(a), key);
      a.close(); b.close();
    }
  });

  test(`${format}: handing back words stops picking or pasting a picture`, async () => {
    for (const how of ['pick', 'paste']) {
      let called = false;
      const [a, b] = await two(createDocument({ blocks: [paragraph('Pick')] }), { media: {
        pick: async () => (called = true, { src: 'https://example.org/p.png' }),
        upload: async () => (called = true, { src: 'https://example.org/u.png' }),
      } });
      await a.into('Pick'); await a.type(' apples');
      await b.into('Pick'); await b.type(' pears'); await b.key('Escape'); await settle(a, b);
      if (how === 'pick') await press(a, a.byLabel('Insert Image'));
      else await a.paste({ text: '', files });
      await settle(a, b);
      assert.equal(called, false, how);
      assert.deepEqual(words(a.doc()), ['Pick pears']);
      assert.ok(handedBack(a));
      a.close(); b.close();
    }
  });

  test(`${format}: a panel writes the last word before following a prefix from a second window`, async () => {
    for (const link of [true, false]) {
      const [a, b] = await two(createDocument({ blocks: [paragraph('one')] }));
      await a.into('one'); await b.into('one');
      a.screen.type(a.field(), 'one jam', { composing: true }); await a.settle();
      if (link) await a.key('Mod+K', [4, 7]);
      else { a.screen.selectText(a.field(), 7, 7); await press(a, button(a, 'Equation')); }
      assert.deepEqual(words(a.doc()), ['one jam']);
      const input = link ? a.byLabel('Link address') : a.screen.queryAll(n => n.tag === 'textarea' && /LaTeX/i.test(labelOf(n)))[0];
      a.screen.type(input, link ? 'https://fruit.example' : 'x'); await a.settle();
      await b.type('fresh ', { at: 0, by: 'whole' }); await b.key('Escape'); await settle(a, b);
      if (link) a.screen.key(a.byLabel('Link address'), 'Enter');
      else await press(a, button(a, 'Inline'));
      await settle(a, b);
      const runs = a.doc().blocks[0].runs;
      assert.deepEqual(runs, link ? [{ text: 'fresh one ' }, { text: 'jam', link: 'https://fruit.example' }] : [{ text: 'fresh one jam' }, { math: 'x' }]);
      a.close(); b.close();
    }
  });

  test(`${format}: typing as a prefix arrives uses the text still on screen`, async () => {
    const e = await open(format, createDocument({ blocks: [paragraph('one')] }));
    await e.into('one');
    const field = e.field();
    e.source.apply([{ op: 'edit', id: e.doc().blocks[0].id, find: 'one', replace: 'fresh one' }]);
    e.screen.type(field, 'one jam');
    await e.settle(); await e.key('Escape');
    assert.deepEqual(words(e.doc()), ['fresh one jam']);
    e.close();
  });

  test(`${format}: a repeated prefix stays outside the selection and the caret stays in its word`, async () => {
    for (const [start, end] of [[0, 9], [2, 2]]) {
      const [a, b] = await two(createDocument({ blocks: [paragraph('The first item')] }));
      await openAt(a, 0); a.screen.selectText(a.field(), start, end); await a.settle();
      await openAt(b, 0); b.screen.selectText(b.field(), 0, 0); await b.type('The note: ', { at: 0, by: 'whole' }); await b.key('Escape'); await settle(a, b);
      await a.paste({ text: 'X', selection: a.field().props.selection });
      if (a.field()) await a.key('Escape');
      assert.deepEqual(words(a.doc()), [start ? 'The note: ThXe first item' : 'The note: X item']);
      a.close(); b.close();
    }
  });

  test(`${format}: a command stops when what was typed is handed back over another's words`, async () => {
    const places = {
      text: [() => createDocument({ blocks: [paragraph('First'), paragraph('red apple')] }), e => openerOf(e.screen, e.doc().blocks[1].id)],
      code: [() => createDocument({ blocks: [paragraph('First'), codeBlock('red apple')] }), e => opens(e, 'Edit code')],
      ...(format === 'json' ? { title: [() => createDocument({ title: 'red apple', blocks: [paragraph('First')] }), e => opens(e, 'Edit document title')] } : {}),
    };
    const commands = {
      undo: async e => e.undo(),
      bold: async e => { e.screen.key(area(e), 'Mod+B', { selection: { start: 10, end: 13 } }); },
      paste: async e => { const end = area(e).props.inputValue.length; e.screen.paste(area(e), { text: ' X', selection: { start: end, end } }); },
    };
    for (const [place, [doc, opener]] of Object.entries(places)) for (const [name, command] of Object.entries(commands)) {
      if (name === 'bold' && place !== 'text') continue;
      const [a, b] = await two(doc());
      const type = async (e, text) => { await press(e, opener(e)); e.screen.type(area(e), 'red apple' + text); await e.settle(); };
      const leave = async e => { if (place === 'title') e.screen.blur(area(e)); else e.screen.key(area(e), 'Escape'); await settle(a, b); };
      await a.into('First'); await a.type(' step'); await a.key('Escape');
      await type(a, ' pie');
      await type(b, ' juice'); await leave(b);
      await command(a); await settle(a, b);
      if (area(a)) await leave(a);
      const now = a.doc();
      assert.equal(place === 'title' ? now.title : words(now)[1], 'red apple juice', `${name} in a ${place}`);
      assert.equal(words(now)[0], 'First step', `${name} in a ${place}`);
      assert.ok(handedBack(a), `${name} in a ${place} says that "pie" is not in`);
      a.close(); b.close();
    }
  });

  test(`${format}: a command works on the text as another left it, also while a word composes`, async () => {
    const commands = {
      bold: [e => e.key('Mod+B', [e.value().length - 3, e.value().length]), 'fresh apples jam'],
      enter: [e => e.key('Enter', [e.value().length, e.value().length]), 'fresh apples jam'],
      paste: [e => e.paste({ text: '!', html: '<b>!</b>' }), 'fresh apples jam!'],
      'plain paste': [e => e.paste({ text: '!' }), 'fresh apples jam!'],
    };
    for (const composing of [false, true]) for (const [name, [command, expected]] of Object.entries(commands)) {
      const [a, b] = await two(createDocument({ blocks: [paragraph('apples'), paragraph('End')] }));
      await openAt(a, 0); a.screen.type(a.field(), 'apples jam', { composing }); await a.settle();
      await openAt(b, 0); await b.type('fresh ', { at: 0 }); await b.key('Escape'); await settle(a, b);
      await command(a); if (a.field()) await a.key('Escape'); await settle(a, b);
      assert.equal(words(a.doc())[0], expected, name);
      if (name === 'bold') assert.deepEqual(a.doc().blocks[0].runs.at(-1), { text: 'jam', bold: true });
      assert.ok(!handedBack(a), name);
      a.close(); b.close();
    }
  });

  test(`${format}: words another puts in at the caret leave it where it is`, async () => {
    const [a, b] = await two(createDocument({ blocks: [paragraph('apple')] }));
    await openAt(a, 0); a.screen.selectText(a.field(), 5, 5); await a.settle();
    await openAt(b, 0); await b.type(' pie'); await b.key('Escape'); await settle(a, b);
    assert.equal(a.value(), 'apple pie');
    const { start, end } = a.field().props.selection;
    await a.key('Enter', [start, end]);
    assert.deepEqual(words(a.doc()), ['apple', ' pie']);
    a.close(); b.close();
  });

  test(`${format}: a link goes on the words it was opened for`, async () => {
    const cases = { 'all apples': ['all ', 'apples'], 'fresh apples': ['fresh ', 'apples'], 'pears': null };
    for (const [text, linked] of Object.entries(cases)) for (const how of ['insert', 'autosave']) {
      const [a, b] = await two(createDocument({ blocks: [paragraph('apples'), paragraph('End')] }), how === 'autosave' ? { saveMode: 'auto' } : {});
      await openAt(a, 0); await a.key('Mod+K', [0, 6]);
      a.screen.type(a.byLabel('Link address'), 'https://fruit.example'); await a.settle();
      await openAt(b, 0); b.screen.type(b.field(), text); await b.settle(); await b.key('Escape'); await settle(a, b);
      if (how === 'insert' && a.byLabel('Link address')) { a.screen.key(a.byLabel('Link address'), 'Enter'); await settle(a, b); }
      if (how === 'autosave') for (let i = 0; i < 3; i++) await a.rest(1000);
      else { const saving = a.source.save(); await settle(a, b); assert.equal((await saving).status, 'saved'); }
      const [{ runs }] = a.stored().blocks;
      assert.equal(plainText(runs), text, how);
      if (linked) assert.deepEqual(runs.map(run => run.text), linked);
      else assert.ok(!a.byLabel('Link address') && a.texts().some(t => t.includes('fruit.example')), 'the address is handed back');
      a.close(); b.close();
    }
  });

  test(`${format}: a panel that is closed leaves nothing unsaved, and keeps an equation for the next time`, async () => {
    const e = await open(format, createDocument({ blocks: [paragraph('see site'), paragraph('Area is')] }));
    await openAt(e, 0); await e.key('Mod+K', [4, 8]);
    e.screen.type(e.byLabel('Link address'), 'exa'); await e.settle(); await e.rest(700);
    e.screen.escape('escape'); await e.settle(); await e.save(); await e.rest(700);
    assert.ok(!handedBack(e));
    assert.equal(e.source.getState().unsaved, 'none');
    await openAt(e, 1); await e.type(' '); await press(e, button(e, 'Equation'));
    const latex = () => e.screen.queryAll(n => n.tag === 'textarea' && /LaTeX/i.test(labelOf(n)))[0];
    e.screen.type(latex(), 'a^2'); await e.settle(); await e.rest(700);
    e.screen.escape('escape'); await e.settle();
    await press(e, button(e, 'Equation'));
    assert.equal(latex().props.inputValue, 'a^2');
    await press(e, button(e, 'Inline')); await e.save(); await e.rest(100);
    assert.deepEqual(e.stored().blocks[1].runs, [{ text: 'Area is ' }, { math: 'a^2' }]);
    assert.ok(!handedBack(e));
    e.close();
  });

  test(`${format}: Backspace joins an address to the heading above, and turns empty code into text`, async () => {
    const e = await open(format, createDocument({ blocks: [heading(2, 'Office'), paragraph([{ text: 'Main Street 1' }, { break: true }, { text: 'Oslo' }]), codeBlock('', { language: 'js' })] }));
    await press(e, opens(e, 'Edit code'));
    e.screen.key(e.byLabel('Code'), 'Backspace', { selection: { start: 0, end: 0 } }); await e.settle();
    assert.equal(e.doc().blocks[2].type, 'paragraph');
    await openAt(e, 1); await e.key('Backspace', [0, 0]);
    assert.equal(plainText(e.doc().blocks[0].runs), 'OfficeMain Street 1 Oslo');
    e.close();
  });

  test(`${format}: a line break at the edge of a paste keeps it off the words it meets`, async () => {
    const cases = [['10\n', 0, '10 20'], ['10\r\n', 0, '10 20'], ['10\n\n', 0, '10 20'], ['\n10', 2, '20 10'], ['10\n', 2, '2010'], ['\n10', 0, '1020']];
    for (const html of [undefined, '<p>10</p>', '<p><b>10</b></p>']) for (const [text, at, expected] of cases) for (const plain of html ? [false] : [false, true]) {
      const e = await open(format, createDocument({ blocks: [paragraph('20')] }));
      await openAt(e, 0); await e.paste({ text, html, plain }, at); if (e.field()) await e.key('Escape');
      assert.equal(words(e.doc()).join('\n').replace(/\n+/g, ' ').replace(/^ | $/g, ''), expected, JSON.stringify([text, at, html, plain]));
      e.close();
    }
  });

  test(`${format}: a picture in a link is pasted as the picture`, async () => {
    for (const [start, end] of [[8, 8], [4, 8]]) {
      const e = await open(format, createDocument({ blocks: [paragraph('See sale')] }));
      await openAt(e, 0);
      await e.paste({ text: 'https://example.org/shop', html: '<a href="https://example.org/shop"><img alt="Sale" src="https://example.org/sale.png"></a>' }, start, end);
      assert.ok(words(e.doc()).includes('https://example.org/sale.png'));
      e.close();
    }
  });

  test(`${format}: words and a file of one paste are one step`, async () => {
    const e = await open(format, createDocument({ blocks: [paragraph('Start')] }));
    await openAt(e, 0);
    await e.paste({ text: 'Note', files: [{ name: 'Ann.png', type: 'image/png', path: 'lx://temp/a', size: 51 }] }); await e.rest(200);
    assert.deepEqual(words(e.doc()), ['StartNote', 'https://cdn.example/Ann.png']);
    await e.undo();
    assert.deepEqual(words(e.doc()), ['Start']);
    await e.redo();
    assert.deepEqual(words(e.doc()), ['StartNote', 'https://cdn.example/Ann.png']);
    e.close();
  });

  test(`${format}: what replaces an item's whole label goes into the item`, async () => {
    const e = await open(format, createDocument({ blocks: [list('task', [
      listItem('Ship beta', { checked: true, blocks: [list('bullet', [listItem('Child')])] }), listItem('Write notes', { checked: true }), listItem('Open', { checked: false }),
    ])] }));
    const pastes = [['<h2>Ship 1.0</h2>', 'Ship 1.0'], ['<ul><li>Publish</li></ul>', 'Publish'], ['<ul><li><input type="checkbox" checked>Closed</li></ul>', 'Closed']];
    const ids = e.doc().blocks[0].items.map(item => item.id);
    for (const [i, [html, text]] of pastes.entries()) {
      await press(e, opens(e, ['Ship beta', 'Write notes', 'Open'][i]));
      await e.paste({ html, text }, 0, area(e).props.inputValue.length);
      await e.key('Escape');
    }
    const { items } = e.doc().blocks[0];
    assert.deepEqual(items.map(item => [item.id, plainText(item.runs), item.checked]), [[ids[0], 'Ship 1.0', true], [ids[1], 'Publish', true], [ids[2], 'Closed', true]]);
    assert.equal(plainText(items[0].blocks[0].items[0].runs), 'Child');
    e.close();
  });

  test(`${format}: a picked picture is not put under a heading that came or changed meanwhile`, async () => {
    for (const how of ['renamed', 'added']) {
      const picked = Promise.withResolvers();
      const [a, b] = await two(createDocument({ blocks: [heading(2, 'Private'), ...(how === 'added' ? [codeBlock('test')] : [paragraph(''), paragraph('End')])] }), { media: { pick: () => picked.promise } });
      if (how === 'added') await press(a, a.byLabel('Continue writing at the end')); else await openAt(a, 1);
      await press(a, a.byLabel('Insert Image'));
      if (how === 'added') { await press(b, b.byLabel('Continue writing at the end')); await b.type('## Public'); }
      else { await openAt(b, 0); b.screen.type(b.field(), 'Public'); await b.settle(); }
      await b.key('Escape'); await settle(a, b);
      picked.resolve({ src: 'https://cdn.example/payroll.png' }); await a.rest(200);
      assert.ok(!words(a.doc()).includes('https://cdn.example/payroll.png'), how);
      assert.ok(JSON.stringify(a.source.getState().waiting).includes('payroll.png'), 'the person is asked where it goes');
      a.close(); b.close();
    }
  });

  test(`${format}: an indented item keeps its kind`, async () => {
    const e = await open(format, createDocument({ blocks: [list('bullet', [
      listItem('Milestone', { blocks: [list('task', [listItem('Done', { checked: true })])] }), listItem('Plain note'),
    ])] }));
    await press(e, opens(e, 'Plain note')); await e.key('Tab');
    const nested = e.doc().blocks[0].items[0].blocks.map(({ style, items }) => [style, ...items.map(item => [plainText(item.runs), item.checked])]);
    assert.deepEqual(nested, [['task', ['Done', true]], ['bullet', ['Plain note', undefined]]]);
    e.close();
  });
}

test('typed words a draft cannot apply on reopening are asked about', async () => {
  for (const language of ['Visual Basic', 'typescript']) {
    const app = world('markdown', '```js\nlet a\n```\n');
    const p = await app.start();
    await press(p, p.byLabel('Edit code')); p.screen.type(p.byLabel('Language'), language); await p.settle(); await p.rest(600);
    const q = await app.start({ on: structuredClone(app.disk) }); await q.rest(200);
    const { doc, waiting } = q.source.getState();
    assert.ok(JSON.stringify([doc, waiting]).includes(language), language);
  }
});

test('Find and Replace change what is shown: custom blocks this version reads, never the words behind a fallback', async () => {
  const note = defineBlock({ type: 'x-app-note', version: 2, attributesSchema: { type: 'object' }, content: 'inline', upgrade: a => a, aiDescription: 'A note.', fallbackText: () => 'Note' });
  const own = (id, version, type = 'x-app-note') => ({ id, type, version, attributes: {}, runs: [{ text: 'alpha' }], fallback: 'Note' });
  for (const held of [false, true]) for (const [blocks, expected] of [
    [[own('read', 2)], ['omega', 'omega']],
    [[own('read', 2), own('newer', 3), own('unknown', 1, 'x-other')], ['omega', 'omega', 'alpha', 'alpha']],
  ]) {
    const start = createDocument({ blocks: [paragraph('alpha', { id: 'p' }), ...blocks] });
    const source = createJinshuSource({ key: 'w', defaultDoc: start, registry: createRegistry({ blocks: [note] }) });
    const screen = await renderPage(linked => `import { useLocal, useView } from '@lingxia/view';
import { JinshuEditor } from ${JSON.stringify(linked + '/src/index')};
import { createRegistry, defineBlock } from ${JSON.stringify(linked + '/src/schema/index')};
const registry = createRegistry({ blocks: [defineBlock({ type: 'x-app-note', version: 2, attributesSchema: { type: 'object' }, content: 'inline', upgrade: a => a, aiDescription: 'A note.', fallbackText: () => 'Note' })] });
export function render() {
  const { data, actions } = useView();
  const doc = useLocal(JSON.parse(data.start));
  return <page><text data-testid="stored">{JSON.stringify(doc.value)}</text>
    ${held ? '<JinshuEditor doc={doc.value} registry={registry} onChange={next => doc.set(next)} confirmLeave={false} />' : '{actions?.syncDoc && <JinshuEditor channel={actions.syncDoc} docKey="w" confirmLeave={false} />}'}</page>;
}`, { env: { sizeClass: 'regular', pointer: 'fine', viewport: { width: 1280, height: 900 } }, data: { start: JSON.stringify(start) }, channels: { syncDoc: (params, channel) => serveOn(source, params, channel) } });
    const by = name => screen.queryAll(n => labelOf(n) === name || (!labelOf(n) && n.children?.some(c => c.text === name)))[0];
    await screen.settle();
    for (const [name, text] of [['Find and replace'], ['Replace row'], ['Find text', 'alpha'], ['Replace with', 'omega'], ['Replace all']]) {
      if (text) screen.type(by(name), text); else screen.press(by(name));
      await screen.settle();
    }
    const doc = held ? JSON.parse(screen.getByTestId('stored').text ?? screen.getByTestId('stored').children[0].text) : source.getState().doc;
    assert.deepEqual(doc.blocks.map(b => plainText(b.runs)), expected, held ? 'page' : 'source');
    const count = expected.filter(text => text === 'omega').length;
    assert.ok(screen.nodes.some(n => new RegExp(`Replaced ${count}\\b`).test(n.text ?? '')), `says ${count}`);
  }
});

test('a suggestion to join two blocks is outdated once either is another text', async () => {
  for (const id of ['into', 'from']) {
    const source = createJinshuSource({ key: 'w', defaultDoc: createDocument({ blocks: [paragraph('Intro', { id: 'intro' }), paragraph('Lead', { id: 'into' }), paragraph(' tail', { id: 'from' })] }) });
    applyBatch(source, { batchId: 'ag', origin: { kind: 'agent', id: 'bot' }, base: source.getState().revision, mode: 'suggest', ops: [{ op: 'merge', id: 'from', into: 'into' }] });
    applyBatch(source, { batchId: 'u', origin: { kind: 'person', id: 'u' }, base: source.getState().revision, mode: 'direct', ops: [{ op: 'text', target: { blockId: id }, from: 0, to: 4, insert: [{ text: 'Chapter Two' }] }] });
    assert.equal(suggestionsOf(source)[0]?.status, 'outdated', id);
  }
});

test('a page that holds its document hears what is typed when typing pauses', async () => {
  for (const composing of [false, true]) {
    const start = createDocument({ blocks: [paragraph('a', { id: 'a' }), image('https://example.org/a.png', { alt: 'A', id: 'i' })] });
    const screen = await renderPage(linked => `import { useLocal, useView } from '@lingxia/view';
import { JinshuEditor } from ${JSON.stringify(linked + '/src/index')};
export function render() {
  const doc = useLocal(JSON.parse(useView().data.start));
  return <page><text data-testid="stored">{JSON.stringify(doc.value)}</text><JinshuEditor doc={doc.value} onChange={next => doc.set(next)} confirmLeave={false} /></page>;
}`, { env: { sizeClass: 'regular', pointer: 'fine', viewport: { width: 1280, height: 900 } }, data: { start: JSON.stringify(start) } });
    const stored = () => plainText(JSON.parse(screen.getByTestId('stored').text ?? screen.getByTestId('stored').children[0].text).blocks[0].runs);
    const field = () => screen.queryAll(n => n.tag === 'textarea')[0];
    await screen.settle(); screen.press(openerOf(screen, 'a')); await screen.settle();
    for (const text of ['ab', 'abc']) { screen.type(field(), text, { composing }); await screen.settle(); await screen.advance(60); }
    assert.equal(stored(), 'a');
    await screen.advance(600); await screen.settle();
    assert.equal(stored(), 'abc');
    screen.type(field(), 'abcd', { composing }); await screen.settle();
    assert.equal(field().props.inputValue, 'abcd');
    await screen.advance(600); screen.key(field(), 'Escape'); await screen.settle();
    screen.command('Mod+Z'); await screen.settle();
    assert.equal(stored(), composing ? 'a' : 'abc', 'a pause ends the step, but not inside a word');
  }
});

test('a Markdown file is announced by the heading it starts with', async () => {
  for (const [text, name] of [['# Orchard\n\nPears\n', 'Orchard'], ['Preface\n\n# Orchard\n', 'Untitled document']]) {
    const e = await open('markdown', text);
    assert.ok(e.byLabel(name), text);
    e.close();
  }
});
