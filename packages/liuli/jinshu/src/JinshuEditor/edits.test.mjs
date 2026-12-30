import '../testing/clock.mjs';
import { stepOps } from './pageHistory.ts';
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { openerOf, renderPage } from '../testing/harness.mjs';
import { applyBatch, createJinshuSource, serveOn } from '../testing/source.mjs';
import { applyOps, codeBlock, documentToMarkdown, list, listItem, createDocument, details, heading, image, table, markdownToDocument, paragraph, plainText } from '../schema/internal.ts';

const label = n => n.props.ariaLabel ?? n.props['aria-label'];
const imageFile = { name: 'chart.png', path: 'lx://temp/chart', type: 'image/png', size: 12 };
const url = 'https://example.org/chart.png';

async function editor(format, page, blocks, options = {}, language = 'en') {
  const first = createDocument({ blocks, ...(format === 'json' ? { title: '  Sales  in\u00a0June  ' } : {}) });
  let file;
  const uploads = [];
  const source = page ? null : createJinshuSource({
    key: 'w', format, defaultDoc: first, defaultVersion: '1', saveMode: 'manual',
    media: { pick: async () => null, upload: async file => { uploads.push(file.name); return { src: url }; } },
    save: async ({ text }) => { file = text; return { status: 'saved', version: '2' }; },
    ...options,
  });
  const screen = await renderPage(linked => `import { useView, useLocal } from '@lingxia/view';
import { JinshuEditor } from ${JSON.stringify(linked + '/src/JinshuEditor/JinshuEditor')};
export function render() {
  const { actions } = useView<any>();
  const doc = useLocal<any>(JSON.parse(useView().data.first || 'null'));
  const saved = useLocal('');
  const visible = useLocal(true);
  const update = () => doc.set({ ...doc.value, blocks: doc.value.blocks.map((b: any) => b.type === 'table'
    ? { ...b, rows: b.rows.map((r: any) => ({ ...r, cells: [...r.cells].reverse() })) }
    : b.id === 'lead' ? { ...b, runs: [{ text: 'Updated' }] } : b) });
  return <page>
    <text>{'saved=' + saved.value}</text>
    <button data-testid="change" onClick={update}><text>Change</text></button>
    <button data-testid="hide" onClick={() => visible.set(!visible.value)}><text>Toggle</text></button>
    <button data-testid="banner" onClick={() => doc.set({ ...doc.value, blocks: [${JSON.stringify(heading(2, 'Preface', { id: 'pre' }))}, ...doc.value.blocks] })}><text>Add heading</text></button>
    <button data-testid="publish" onClick={() => doc.set({ ...doc.value, title: 'Published' })}><text>Publish</text></button>
    <text data-testid="state">{JSON.stringify(doc.value.blocks)}</text>
    {visible.value && <view>${page ? '<JinshuEditor doc={doc.value} onChange={next => doc.set(next)} saveStatus="dirty" saveAction={() => saved.set(JSON.stringify(doc.value))}' : '{actions?.syncDoc && <JinshuEditor docKey="w" channel={actions.syncDoc}'}
      format="${format}" tools={['markdown', 'history']} confirmLeave={false} />${page ? '' : '}'}</view>}
  </page>;
}`, {
    env: { language, sizeClass: 'regular', pointer: 'fine', viewport: { width: 1280, height: 900 } },
    data: { first: JSON.stringify(first) },
    channels: source ? { syncDoc: (params, channel) => serveOn(source, params, channel) } : {},
  });
  const settle = () => screen.settle();
  await settle();
  const by = name => screen.queryAll(n => label(n) === name && n.props.enabled !== 0)[0];
  const press = async node => { assert.ok(node); screen.press(node); await settle(); };
  const open = id => press(openerOf(screen, id));
  const field = () => screen.queryAll(n => n.tag === 'textarea')[0];
  const key = async (key, node = field()) => { screen.key(node, key); await settle(); };
  const paste = async (data, node = field()) => { screen.paste(node, { selection: { start: 0, end: 0 }, ...data }); await settle(); };
  const shown = () => screen.nodes.filter(n => n.testId !== 'state').flatMap(n => [n.text, n.props.inputValue]).filter(Boolean);
  const save = async () => {
    if (page) {
      screen.command('Mod+S');
      await settle();
      return JSON.parse(shown().find(text => text.startsWith('saved=')).slice(6));
    }
    const saving = source.save();
    await settle();
    assert.equal((await saving).status, 'saved');
    await settle();
    return format === 'json' ? JSON.parse(file) : markdownToDocument(file).doc;
  };
  return { screen, source, uploads, by, field, open, press, paste, shown, settle, key, save };
}

for (const format of ['json', 'markdown']) for (const page of [false, true]) {
  const where = format + (page ? ' page' : ' source');
  const json = format === 'json';
  const blank = () => paragraph('', { id: 'blank' });
  const end = () => paragraph('End', { id: 'end' });
  const show = (blocks, options) => editor(format, page, blocks, options);

  const clickWord = async (t, word) => {
    let button = t.screen.queryAll(n => n.text === word)[0];
    while (button.tag !== 'button') button = button.parent;
    await t.press(button);
  };
  const keyAt = async (t, key, at) => {
    t.screen.selectText(t.field(), at, at);
    t.screen.key(t.field(), key, { selection: { start: at, end: at } });
    await t.settle();
  };
  const quiet = t => assert.doesNotMatch(t.shown().join(' '), /not applied|Copy the text|Couldn't get a file/);

  test(where + ' undo and redo move the paragraph with its new words', async () => {
    const t = await show([paragraph('Lead', { id: 'lead' }), end()]);
    await t.open('lead');
    t.screen.command('Mod+Shift+ArrowDown');
    await t.settle();
    if (page) await t.press(t.screen.getByTestId('change'));
    else {
      t.source.apply([{ op: 'edit', id: 'lead', find: 'Lead', replace: 'Updated' }]);
      await t.settle();
    }
    for (const action of ['Undo', 'Redo']) {
      await t.press(t.by(action));
      const blocks = page ? JSON.parse(t.screen.getByTestId('state').text) : t.source.getState().doc.blocks;
      assert.deepEqual(blocks.map(b => plainText(b.runs)), action === 'Undo' ? ['Updated', 'End'] : ['End', 'Updated']);
    }
  });

  test(where + ' keeps spaces and task boxes when pasting into words', async () => {
    const t = await show([paragraph('23', { id: 'line' }), table(['Total'], [['cost']]), end()]);
    await t.open('line');
    await t.paste({ text: ' 10 ', html: '<b>10</b>', selection: { start: 1, end: 1 } });
    assert.match(t.field().props.inputValue, /^2 .*10.* 3$/);
    await t.press(t.screen.queryAll(n => label(n)?.startsWith('Edit row 1, column 1'))[0]);
    await t.paste({ text: '> - [x] Fare\n> - [ ] Food' });
    const [line, grid] = (await t.save()).blocks;
    assert.equal(plainText(line.runs), '2 10 3');
    assert.match(plainText(grid.rows[1].cells[0].runs), /\[x\] Fare\s+\[ \] Foodcost/);
    quiet(t);
  });

  test(where + ' checkboxes in HTML go into code with their labels', async () => {
    const t = await show([codeBlock(''), end()]);
    await t.press(t.by('Edit code'));
    await t.paste({ text: 'Rent\nTax', html: '<ul><li><input type="checkbox" checked>Rent</li><li><input type="checkbox">Tax</li></ul>' }, t.by('Code'));
    const text = '[x] Rent\n[ ] Tax';
    assert.equal(t.by('Code').props.inputValue, text);
    assert.equal((await t.save()).blocks[0].code, text);
    quiet(t);
  });

  test(where + ' keeps a checked label through paste, split and Undo', async () => {
    const t = await show([list('task', [listItem('Paid', { checked: true, id: 'paid' }), listItem('Open')]), end()]);
    await clickWord(t, 'Paid');
    await t.paste({ text: 'Fare\n\nHotel', selection: { start: 0, end: 4 } });
    const items = (await t.save()).blocks[0].items;
    assert.deepEqual(items.map(i => [plainText(i.runs), !!i.checked]), [['Fare', true], ['Hotel', false], ['Open', false]]);
    await clickWord(t, 'Fare');
    await keyAt(t, 'Enter', 2);
    assert.equal(t.field().props.inputValue, 're');
    await t.press(t.by('Undo'));
    assert.equal((await t.save()).blocks[0].items[0].checked, true);
    quiet(t);
  });

  test(where + ' Backspace and Enter take a checked box away, never a word', async () => {
    const cases = [
      ['Backspace', 'Paid', 0, ['o Zero', 'x Paid'], ['o ZeroPaid', 'o Open']],
      ['Backspace', '', 0, ['o Zero', 'x Paid'], ['Zero', 'Open']],
      ['Enter', '', 0, ['o Zero', 'x Paid'], ['Zero', 'Open']],
      ['Backspace', '', 0, ['x Paid'], ['Open']],
    ];
    for (const [key, words, at, above, expected] of cases) {
      const t = await show([list('task', [...above, 'o Open'].map(line => listItem(line.slice(2), { checked: line[0] === 'x' }))), end()]);
      await clickWord(t, 'Paid');
      if (!words) t.screen.type(t.field(), '');
      await t.settle();
      await keyAt(t, key, at);
      const { blocks } = await t.save();
      const lines = blocks.flatMap(b => b.type === 'list' ? b.items.map(i => (i.checked ? 'x ' : 'o ') + plainText(i.runs)) : []);
      assert.ok(!lines.includes('x '), key + ' ' + lines);
      for (const line of expected) assert.ok(lines.some(l => l.endsWith(line)), key + ' ' + lines);
      await t.press(t.by('Undo'));
      assert.match(JSON.stringify((await t.save()).blocks), /"checked":true/);
      quiet(t);
    }
  });

  test(where + ' Shift+Tab keeps later lists and their boxes below the lifted item', async () => {
    const t = await show([list('bullet', [listItem('Trip', { blocks: [
      list('bullet', [listItem('Pay'), listItem('Print')]), list('task', [listItem('Pack', { checked: true })]),
    ] })]), end()]);
    await clickWord(t, 'Pay');
    await keyAt(t, 'Shift+Tab', 0);
    assert.equal(t.field().props.inputValue, 'Pay');
    const { blocks } = await t.save();
    assert.match(documentToMarkdown({ version: 1, blocks }).text, /Trip[\s\S]*Pay[\s\S]*Print[\s\S]*\[x\] Pack/);
    quiet(t);
  });

  test(where + ' typing preserves stored heading marks and Backspace keeps code with a file name', async () => {
    const mark = json ? { script: 'super' } : { bold: true };
    const t = await show([heading(2, [{ text: '10' }, { text: '6', ...mark }], { id: 'h' }), codeBlock('', { language: 'js' }), end()]);
    await t.open('h');
    t.screen.type(t.field(), '106 cases', { composing: true });
    await t.settle();
    await t.press(t.by('Edit code'));
    if (json) t.screen.type(t.by('File name'), 'sales.js', { composing: true });
    await t.settle();
    await keyAt(t, 'Backspace', 0);
    const [h, c] = (await t.save()).blocks;
    // What follows bold goes on in it; what follows raised text does not.
    assert.deepEqual(h.runs.slice(1), json ? [{ text: '6', ...mark }, { text: ' cases' }] : [{ text: '6 cases', ...mark }]);
    assert.deepEqual([c.type, c.language, c.filename], json ? ['code', 'js', 'sales.js'] : ['paragraph', undefined, undefined]);
    await t.open('h');
    await keyAt(t, 'Enter', 3);
    const [upper, lower] = (await t.save()).blocks;
    assert.deepEqual(upper.runs[1], { text: '6', ...mark });
    assert.equal(plainText(lower.runs).trim(), 'cases');
    quiet(t);
  });

  const panels = [['Link', 'Link address', 'https://kept.example/path'], ['Equation', 'LaTeX equation', 'x^2']];
  test(where + ' leaving link and equation panels hands back only changed words', async () => {
    for (const [button, name, words] of panels) {
      const t = await show([paragraph('Start', { id: 'lead' }), end()]);
      await t.open('lead');
      await t.press(t.by(button));
      t.screen.type(t.by(name), words, { composing: true });
      await t.settle();
      await t.open('end');
      assert.ok(t.shown().includes(words), t.shown().join(' '));
      assert.ok(t.shown().includes('Copy the text'));
      assert.equal(plainText((await t.save()).blocks[0].runs), 'Start');
    }
  });

  test(where + ' media selection closes the typed field and Undo takes back only its words', async () => {
    const t = await show([image(url), image(url, { alt: 'Next' }), end()]);
    await t.press(t.by('Select: Image without a description'));
    await clickWord(t, json ? 'Add a caption' : 'Add alt text');
    t.screen.type(t.by(json ? 'Caption' : 'Alt text'), 'Sales', { composing: true });
    await t.settle();
    await t.press(t.by('Next'));
    assert.equal(t.by(json ? 'Caption' : 'Alt text'), undefined);
    const [photo] = (await t.save()).blocks;
    assert.equal(photo.alt || plainText(photo.caption), 'Sales');
    await t.press(t.by('Undo'));
    assert.doesNotMatch(JSON.stringify((await t.save()).blocks), /Sales/);
    quiet(t);
  });

  if (page) test(where + ' hiding the editor hands the open panel to the page', async () => {
    for (const [button, name, words] of panels) {
      const t = await show([paragraph('Start', { id: 'lead' }), end()]);
      await t.open('lead');
      await t.press(t.by(button));
      t.screen.type(t.by(name), words, { composing: true });
      await t.settle();
      await t.press(t.screen.getByTestId('hide'));
      const saved = t.screen.getByTestId('state').text;
      assert.ok(saved.includes('Start') && saved.includes(words), saved);
    }
  });

  if (page) test(where + ' an unanswered Markdown conflict stays unanswered on close', async () => {
    const t = await show([paragraph('Old', { id: 'lead' }), end()]);
    await t.press(t.by('Edit as Markdown'));
    t.screen.type(t.field(), t.field().props.inputValue.replace('Old', 'Local'), { composing: true });
    await t.settle();
    await t.press(t.screen.getByTestId('change'));
    await t.press(t.by('Back to blocks'));
    assert.match(t.shown().join(' '), /These blocks changed/);
    await t.press(t.screen.getByTestId('hide'));
    assert.equal(plainText(JSON.parse(t.screen.getByTestId('state').text)[0].runs), 'Updated');
  });

  if (page) test(where + ' a cell follows the column the page moves', async () => {
    const t = await show([table(['Pay', 'Tax'], [['0', '0']]), end()]);
    await t.press(t.screen.queryAll(n => label(n)?.startsWith('Edit row 1, column 1'))[0]);
    t.screen.type(t.field(), '800', { composing: true });
    await t.settle();
    await t.press(t.screen.getByTestId('change'));
    assert.equal(t.by('Row 1, column 2')?.props.inputValue, '800');
    await t.open('end');
    assert.deepEqual((await t.save()).blocks[0].rows[1].cells.map(c => plainText(c.runs)), ['0', '800']);
    quiet(t);
  });

  if (!page) test(where + ' the last empty line takes a paste, a file, a command and a picked picture', async () => {
    for (const how of ['file', 'paste', 'command', 'button']) {
      const t = await show([end(), codeBlock('run')], {
        media: { pick: async () => ({ src: url }), upload: async () => ({ src: url }) },
      });
      await t.press(t.by('Continue writing at the end'));
      if (how === 'command') {
        t.screen.type(t.field(), '/image', { composing: true });
        await t.settle();
        await t.key('Enter');
      } else if (how === 'button') await t.press(t.by('Insert Image'));
      else await t.paste(how === 'file' ? { text: '', files: [imageFile] } : { text: '## North\n\nSouth' });
      const { blocks } = await t.save();
      if (how === 'paste') assert.deepEqual(blocks.slice(-2).map(b => plainText(b.runs)), ['North', 'South']);
      else assert.equal(blocks.at(-1).src, url);
      quiet(t);
    }
  });

  test(where + ' keeps a web picture by address without an upload', async () => {
    const t = await show([blank(), end()], { media: undefined });
    await t.open('blank');
    await t.paste({ text: '', html: '<img src="' + url + '" alt="Chart">', files: [imageFile] });
    assert.ok(t.by('Chart') || t.shown().includes('Chart'));
    assert.equal((await t.save()).blocks[0].src, url);
    quiet(t);
  });

  test(where + ' pastes words around a picture once and ignores a preview', async () => {
    for (const [src, middle, expected] of [[url, [url], []], ['file:///chart.png', [page ? '[Chart]' : url], page ? [] : ['chart.png']], [null, [], []]]) {
      const { open, paste, shown, save, uploads } = await show([blank(), end()]);
      await open('blank');
      await paste({ text: 'West\nEast', html: '<p>West</p>' + (src ? '<img src="' + src + '" alt="Chart">' : '') + '<p>East</p>', files: [imageFile] });
      assert.match(shown().join(' '), /West/);
      const { blocks } = await save();
      assert.deepEqual(blocks.map(b => b.src ?? plainText(b.runs)), ['West', ...middle, 'East', 'End']);
      assert.deepEqual(uploads, expected);
    }
  });

  test(where + ' pastes filenames, attachments and words in order', async () => {
    const pdf = { ...imageFile, name: 'report.pdf', type: 'application/pdf', path: 'lx://temp/report' };
    const other = { ...imageFile, name: 'new chart.png', path: 'lx://temp/other' };
    for (const [text, files, words, html] of [
      ['chart.png', [imageFile], ''],
      ['chart.png\r\nnew chart.png', [imageFile, other], ''],
      ['Look here', [imageFile], 'Look here'],
      ...page ? [] : [['Look here', [imageFile, other], 'Look here', '<p>Look here</p><img src="file:///chart.png">']],
      ['report.pdf', [pdf], ''],
      ['report.pdf\nsecond.pdf', [pdf, { ...pdf, name: 'second.pdf', path: 'lx://temp/second' }], ''],
      ['Both', [imageFile, pdf], 'Both'],
    ]) {
      const t = await show([paragraph('Start', { id: 'a' }), end()]);
      await t.open('a');
      await t.paste({ text, files, html, selection: { start: 5, end: 5 } });
      assert.ok(t.shown().includes('Start' + words));
      if (page) assert.ok(t.shown().includes("Couldn't get a file to add"));
      else if (!json && files.includes(pdf)) {
        const count = files.filter(file => file.type === pdf.type).length;
        assert.ok(t.shown().includes(count === 1 ? 'This document can only keep the name of “report.pdf”' : 'This document can only keep the names of these 2 files'), t.shown().join(' '));
      }
      const { blocks } = await t.save();
      if (page) {
        assert.deepEqual(blocks.map(b => plainText(b.runs)), ['Start' + words, 'End']);
        continue;
      }
      assert.deepEqual([...t.uploads].sort(), files.filter(file => json || file.type !== pdf.type).map(file => file.name).sort());
      assert.deepEqual(blocks.map(b => b.name ?? b.src ?? plainText(b.runs)), ['Start' + words, ...files.map(file => file.type === pdf.type ? file.name : url), 'End']);
    }
  });

  test(where + ' splits a list again when a cut task comes back', async () => {
    const outer = list('ordered', [listItem('First', { id: 'a' }), listItem('Last')], { id: 'outer' });
    const tasks = list('task', [listItem('Done', { checked: true, id: 'tick' })]);
    const once = applyOps(createDocument({ blocks: [outer] }), [{ op: 'insert', at: { after: 'a' }, blocks: [tasks] }], { format });
    const t = await show([...once.doc.blocks, end()]);
    const open = async text => {
      let button = t.screen.getByText(text);
      while (button.tag !== 'button') button = button.parent;
      await t.press(button);
    };
    await open('Done');
    await t.key('Escape');
    t.screen.cut(t.field());
    const clip = t.screen.clipboard.at(-1);
    await t.settle();
    await open('First');
    t.screen.selectText(t.field(), 5, 5);
    await t.key('Enter');
    t.screen.type(t.field(), 'Added');
    await t.settle();
    await open('First');
    await t.key('Escape');
    await t.paste(clip);
    assert.match(t.shown().join(' '), /Done/);
    const { blocks } = await t.save();
    assert.equal(blocks[1].style, 'task');
    assert.equal(blocks[1].items[0].checked, true);
    assert.equal(plainText(blocks[2].items[0].runs), 'Added');
    assert.equal(plainText(blocks[3].items[0].runs), 'Last');
    assert.notEqual(blocks[2].id, blocks[3].id);
  });

  test(where + ' keeps both boxes and continues numbering across list changes', async () => {
    const tasks = () => list('task', [listItem('Paid', { checked: true }), listItem('Pending')]);
    const outer = blocks => list('ordered', [listItem('First', { blocks }), listItem('Last')], { start: 7, id: 'outer' });
    for (const how of ['Tab', 'Shift+Tab', 'Paste', 'Selected', 'Backspace']) {
      const start = how === 'Tab' ? list('task', [listItem('First', { blocks: [list('bullet', [listItem('Note')])] }), ...tasks().items])
        : how === 'Backspace' ? tasks() : outer(how === 'Shift+Tab' ? [tasks()] : []);
      const t = await show([start, end()]);
      let button = t.screen.getByText(['Paste', 'Selected'].includes(how) ? 'First' : 'Paid');
      while (button.tag !== 'button') button = button.parent;
      await t.press(button);
      if (how === 'Selected') await t.key('Escape');
      if (how === 'Paste' || how === 'Selected') await t.paste({ text: '- [x] Paid\n- [ ] Pending', selection: { start: 5, end: 5 } });
      else {
        t.screen.selectText(t.field(), 0, 0);
        t.screen.key(t.field(), how, { selection: { start: 0, end: 0 } });
        await t.settle();
      }
      if (how === 'Tab' || how === 'Shift+Tab') assert.equal(t.field().props.inputValue, 'Paid');
      assert.match(t.shown().join(' '), /Pending/);
      const { blocks } = await t.save();
      if (how === 'Backspace') {
        assert.equal(blocks[0].type, 'paragraph');
        assert.equal(plainText(blocks[0].runs), 'Paid');
        continue;
      }
      const task = how === 'Tab' ? blocks[0].items[0].blocks[1] : blocks[1];
      assert.equal(task?.style, 'task', how);
      assert.equal(task.items[0].checked, true);
      if (how !== 'Tab') assert.equal(blocks[2].start, 8);
      assert.match(documentToMarkdown({ version: 1, blocks }).text, /\[x\] Paid[\s\S]*\[ \] Pending/);
    }
  });

  test(where + ' a heading link follows the copied heading in either order', async () => {
    for (const first of [true, false]) {
      const t = await show([blank(), end()]);
      await t.open('blank');
      const parts = ['## Overview', 'See [Overview](#overview)'];
      await t.paste({ text: (first ? parts : parts.reverse()).join('\n\n') });
      assert.match(t.shown().join(' '), /Overview/);
      const { blocks } = await t.save();
      assert.equal(blocks[first ? 1 : 0].runs.at(-1).link, '#' + blocks[first ? 0 : 1].id);
    }
  });

  if (page) test(where + ' Undo and Redo stay below a new first block', async () => {
    for (const action of ['delete', 'move']) {
      const t = await show([paragraph('Intro', { id: 'a' }), end()]);
      await t.open('a');
      if (action === 'move') t.screen.command('Mod+Shift+ArrowDown');
      else {
        await t.key('Escape');
        t.screen.key(t.field(), 'Backspace');
      }
      await t.settle();
      await t.press(t.screen.getByTestId('banner'));
      for (const key of ['Undo', 'Redo']) {
        await t.press(t.by(key));
        assert.ok(t.shown().includes('Preface'));
        const after = action === 'move' ? ['End', 'Intro'] : ['End'];
        assert.deepEqual((await t.save()).blocks.map(b => plainText(b.runs)), ['Preface', ...(key === 'Undo' ? ['Intro', 'End'] : after)]);
      }
    }
  });

  if (page && json) test(where + ' a refused Undo leaves the published title open', async () => {
    const t = await show([end()]);
    await t.press(t.by('Edit document title'));
    t.screen.type(t.by('Document title'), 'Plan');
    await t.key('Escape', t.by('Document title'));
    await t.press(t.screen.getByTestId('publish'));
    await t.press(t.by('Edit document title'));
    await t.press(t.by('Undo'));
    assert.equal(t.by('Document title').props.inputValue, 'Published');
    assert.equal((await t.save()).title, 'Published');
  });

  test(where + ' leaving Markdown asks before writing over a changed start', async () => {
    for (const move of [false, true]) {
      const t = await show([heading(2, 'Results'), end()]);
      await t.press(t.by('Edit as Markdown'));
      if (page) await t.press(t.screen.getByTestId('banner'));
      else {
        const result = applyBatch(t.source, { batchId: 'pre', origin: { kind: 'person' }, base: t.source.getState().revision,
          ops: [{ op: 'insert', at: { start: 'doc' }, blocks: [heading(2, 'Preface')] }] });
        assert.equal(result.status, 'applied');
        await t.settle();
      }
      const text = t.field().props.inputValue;
      const body = move ? text.replace(/End\s*$/, '') : text;
      const next = body.replace('## Results', (move ? 'End' : 'Lead') + '\n\n## Results');
      t.screen.type(t.field(), next);
      await t.settle();
      await t.press(t.by('Back to blocks'));
      assert.ok(t.shown().some(s => s.includes('These blocks changed')), t.shown().join(' '));
      assert.equal(t.field().props.inputValue, next);
      const blocks = page ? JSON.parse(t.screen.getByTestId('state').text) : t.source.getState().doc.blocks;
      assert.deepEqual(blocks.map(b => plainText(b.runs)), ['Preface', 'Results', 'End']);
    }
  });

  test(where + ' a paste after a marked word keeps the mark when the last caret was before it', async () => {
    const { screen, field, open, paste, save, settle } = await show([paragraph([{ text: 'ice', bold: true }], { id: 'p' })]);
    await open('p');
    screen.selectText(field(), 0, 0);
    screen.type(field(), 'K9' + field().props.inputValue);
    await settle();
    const end = field().props.inputValue.length;
    await paste({ text: 'K10', selection: { start: end, end } });
    assert.deepEqual((await save()).blocks[0].runs, [{ text: 'K9' }, { text: 'ice', bold: true }, { text: 'K10' }]);
  });

  test(where + ' pastes fence names and a picture title', async () => {
    const { open, paste, shown, save } = await show([blank(), end()]);
    await open('blank');
    const info = ['js filename=west.js', 'js title="East gate"', "js filename='By train'", 'js title=Ride', 'js:map.js', 'js log.js'];
    const names = ['west.js', 'East gate', 'By train', 'Ride', 'map.js', 'log.js'];
    await paste({ text: [...info.map(line => '~~~' + line + '\nrun\n~~~'), '![Chart](' + url + ' "Our sales")'].join('\n\n') });
    assert.match(shown().join(' '), /west.js/);
    const { blocks } = await save();
    assert.deepEqual(blocks.filter(b => b.type === 'code').map(b => b.language), info.map(() => 'js'));
    const words = blocks.flatMap(b => b.filename ?? (b.caption || b.runs ? plainText(b.caption ?? b.runs) : []));
    assert.deepEqual(words, [...names, 'Our sales', 'End']);
    if (json) assert.deepEqual(blocks.slice(0, names.length).map(b => b.filename), names);
  });

  test(where + ' undo separates code fields and a one-line paste from typing', async () => {
    for (const name of json ? ['File name', 'Language', 'Document title'] : ['Language']) {
      const { screen, press, by, paste, save, settle } = await show([codeBlock('old')]);
      const title = name === 'Document title';
      await press(by(title ? 'Edit document title' : 'Edit code'));
      const initial = by(name).props.inputValue ?? '';
      await paste({ text: 'New' }, by(name));
      assert.equal(by(name).props.inputValue, 'New' + initial);
      screen.type(by(name), 'Next');
      await settle();
      await press(by('Undo'));
      const saved = await save();
      assert.equal(title ? saved.title : saved.blocks[0][name === 'Language' ? 'language' : 'filename'], 'New' + initial);
    }
    const { screen, press, by, save, settle } = await show([codeBlock('old')]);
    const field = json ? 'File name' : 'Language';
    await press(by('Edit code'));
    screen.type(by(field), 'New');
    await settle();
    screen.type(by('Code'), 'other');
    await settle();
    await press(by('Undo'));
    const block = (await save()).blocks[0];
    assert.deepEqual([block.code, block[json ? 'filename' : 'language']], ['old', 'New']);
  });

  test(where + ' undo keeps the paste in a caption, alt text or summary', async () => {
    for (const name of json ? ['Caption', 'Summary'] : ['Alt text']) {
      const summary = name === 'Summary';
      const { screen, press, by, paste, settle, save } = await show([summary ? details('Old', [end()]) : image(url)]);
      if (summary) await press(screen.queryAll(n => n.tag === 'button' && label(n)?.startsWith('Summary'))[0]);
      else {
        await press(by('Select: Image without a description'));
        await press(screen.getByText(json ? 'Add a caption' : 'Add alt text').parent);
      }
      await paste({ text: 'New' }, by(name));
      const pasted = summary ? 'NewOld' : 'New';
      assert.equal(by(name).props.inputValue, pasted);
      screen.type(by(name), pasted + 'X');
      await settle();
      await press(by('Undo'));
      const [block] = (await save()).blocks;
      assert.equal(block.alt ?? plainText(block.summary ?? block.caption), pasted);
    }
  });

  if (!page) test(where + ' refuses an open edit, then accepts a different one without losing the first', async () => {
    for (const name of ['Edit paragraph', 'Language', 'Code', ...(json ? ['File name', 'Document title'] : [])]) {
      let locked = true;
      const { screen, source, by, press, open, key, shown, save, settle } = await show([paragraph('Intro', { id: 'a' }), codeBlock('old'), end()], {
        beforeApply: () => locked ? { accept: false, message: 'Locked' } : { accept: true },
      });
      if (name === 'Edit paragraph') await open('a');
      else await press(by(name === 'Document title' ? 'Edit document title' : 'Edit code'));
      screen.type(by(name), 'Refused');
      const saving = source.save();
      await settle();
      await saving;
      await settle();
      assert.notEqual(source.getState().unsaved, 'none', name);
      if (shown().includes('Not saved')) await press(by('Dismiss') ?? screen.getByText('Dismiss').parent);
      assert.ok(shown().includes('Refused'), name + JSON.stringify(shown()));
      locked = false;
      await open('end');
      screen.type(by('Edit paragraph'), 'Later');
      await key('Escape');
      assert.equal(plainText((await save()).blocks.at(-1).runs), 'Later');
      assert.ok(shown().includes('Refused'), name);
      assert.notEqual(source.getState().unsaved, 'none', name);
    }
  });

  if (!json || !page) test(where + ' Escape returns the actual refused field', async () => {
    for (const name of json ? ['File name', 'Language', 'Code'] : ['Language']) {
      const { screen, source, press, by, key, shown, settle } = await show([codeBlock('old'), end()], json ? { beforeApply: () => ({ accept: false, message: 'Locked' }) } : {});
      await press(by('Edit code'));
      screen.type(by(name), 'Visual Basic');
      await settle();
      await key('Escape', by(name));
      assert.ok(shown().includes('Visual Basic'), name);
      assert.ok(shown().includes('Copy the text'), name);
      if (source) {
        assert.equal(source.getState().doc.blocks[0].code, 'old');
        assert.notEqual(source.getState().unsaved, 'none');
      }
    }
  });

  test(where + ' pastes a heading and its reference into an open empty paragraph', async () => {
    const { screen, field, by, open, key, press, settle, paste, save } = await show([heading(2, 'North', { id: 'h' }), paragraph([{ text: 'Back', link: '#h' }, { text: ' to ann@x.dev *here*' }]), blank()]);
    await open('h');
    await key('Escape');
    screen.key(field(), 'Shift+ArrowDown');
    await settle();
    await press(by('Copy'));
    const text = screen.clipboard.at(-1).text;
    assert.match(text, /North.*Back/s);
    await open('blank');
    await paste(screen.clipboard.at(-1));
    const { blocks } = await save();
    assert.equal(blocks[2].type, 'heading');
    assert.notEqual(blocks[2].id, blocks[0].id);
    assert.equal(blocks[3].runs[0].link, '#' + blocks[2].id);
    assert.equal(plainText(blocks[3].runs), 'Back to ann@x.dev *here*');
  });

  if (!page) test(where + ' a refusal while entering Markdown keeps the blocks and the rejected words', async () => {
    const { screen, press, by, shown, open, settle, source } = await show([paragraph('Intro', { id: 'a' })], {
      beforeApply: () => ({ accept: false, message: 'Locked' }),
    });
    await open('a');
    screen.type(by('Edit paragraph'), 'New words');
    await settle();
    await press(by('Edit as Markdown'));
    assert.ok(!by('Back to blocks'));
    assert.ok(shown().includes('New words'));
    assert.equal(plainText(source.getState().doc.blocks[0].runs), 'Intro');
    assert.notEqual(source.getState().unsaved, 'none');
  });

  test(where + ' entering Markdown checks new typing and preserves an untouched title', async () => {
    for (const kind of json ? ['code', 'underline', 'words'] : ['words']) {
      const { screen, open, press, by, field, save, settle } = await show([paragraph('Body', { id: 'a' }), codeBlock('old'), end()]);
      if (kind === 'code') await press(by('Edit code'));
      else await open('a');
      screen.type(kind === 'code' ? by('File name') : field(), kind === 'code' ? 'notes.js' : kind === 'underline' ? '++Report++' : 'Report');
      await settle();
      await press(by('Edit as Markdown'));
      if (kind !== 'words') {
        assert.ok(!by('Back to blocks'));
        const { blocks } = await save();
        if (kind === 'code') assert.equal(blocks[1].filename, 'notes.js');
        else assert.equal(blocks[0].runs[0].underline, true);
        continue;
      }
      assert.match(field().props.inputValue, /Report/);
      screen.type(field(), field().props.inputValue.replace('End', 'Tail'));
      await settle();
      await press(by('Back to blocks'));
      const saved = await save();
      assert.equal(plainText(saved.blocks.at(-1).runs), 'Tail');
      if (json) assert.equal(saved.title, '  Sales  in\u00a0June  ');
    }
  });
}

test('inserting or moving tasks beside an item or at a list boundary preserves the list and its id', () => {
  for (const format of ['json', 'markdown']) for (const how of ['insert', 'move']) {
    for (const at of [{ start: 'l' }, { before: 'b' }, { after: 'a' }, { end: 'l' }]) {
      const tasks = list('task', [listItem('Done', { checked: true }), listItem('Open')], { id: 'tasks' });
      const numbered = list('ordered', [listItem('First', { id: 'a' }), listItem('Last', { id: 'b' })], { id: 'l', start: 7 });
      const doc = createDocument({ blocks: how === 'move' ? [numbered, paragraph('Gap'), tasks] : [numbered] });
      const op = how === 'move' ? { op: how, id: tasks.id, to: at } : { op: how, at, blocks: [tasks] };
      const result = applyOps(doc, [op], { format });
      assert.equal(result.status, 'applied');
      const blocks = result.doc.blocks;
      assert.deepEqual(blocks[at.start ? 0 : 1], tasks);
      if (!at.start && !at.end) assert.equal(blocks[2].start, 8);
      assert.match(documentToMarkdown(result.doc).text, /\[x\] Done\n- \[ \] Open/);
    }
  }
});

test('page history uses either neighbor and refuses a lost or divided gap', () => {
  const doc = ids => createDocument({ blocks: [...ids].map(id => paragraph(id, { id })) });
  for (const move of [false, true]) {
    const from = doc(move ? 'abdx' : 'abd');
    const restore = ids => stepOps(doc(ids + (move ? 'x' : '')), from, doc('axbd'));
    for (const ids of ['bd', 'ad']) {
      const result = applyOps(doc(ids + (move ? 'x' : '')), restore(ids));
      assert.equal(result.doc.blocks.map(b => b.id).join(''), ids === 'bd' ? 'xbd' : 'axd');
    }
    for (const ids of ['d', 'acbd', 'bad']) assert.equal(restore(ids), null);
  }
});

test('Markdown says in Chinese which file or how many files it kept by name', async () => {
  const first = { name: 'one.pdf', type: 'application/pdf', path: 'lx://temp/one', size: 5 };
  for (const count of [1, 2]) {
    const t = await editor('markdown', false, [paragraph('Start', { id: 'a' })], {}, 'zh-CN');
    await t.open('a');
    const files = [first, { ...first, name: 'two.pdf', path: 'lx://temp/two' }].slice(0, count);
    await t.paste({ text: '', files });
    assert.ok(t.shown().includes(count === 1 ? '此文档只能保留“one.pdf”的文件名' : '此文档只能保留这 2 个文件的文件名'), t.shown().join(' '));
    assert.deepEqual((await t.save()).blocks.slice(1).map(b => plainText(b.runs)), files.map(file => file.name));
  }
});
