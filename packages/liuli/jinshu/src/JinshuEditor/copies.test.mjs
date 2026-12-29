// What is copied arrives whole: every block and every field of it that holds words, into every place a paste can go.
import '../testing/clock.mjs';
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { openerOf, renderPage } from '../testing/harness.mjs';
import { createJinshuSource, serveOn } from '../testing/source.mjs';
import { fullBlocks } from '../testing/fullBlocks.mjs';
import { codeBlock, createDocument, documentToMarkdown, heading, image, markdownToDocument, list, listItem, paragraph, plainText, table } from '../schema/internal.ts';

const desk = { sizeClass: 'regular', pointer: 'fine', viewport: { width: 1280, height: 900 } };
const PAGE = linked => `import { useView } from '@lingxia/view';
import { JinshuEditor } from ${JSON.stringify(`${linked}/src/JinshuEditor/JinshuEditor`)};
function Editors() {
  const { actions } = useView();
  if (!actions?.syncDoc) return <view />;
  return <view>
    <view data-testid="from"><JinshuEditor channel={actions.syncDoc} docKey="from" confirmLeave={false} /></view>
    <view data-testid="to"><JinshuEditor channel={actions.syncDoc} docKey="to" confirmLeave={false} /></view>
  </view>;
}
export function render() { return <page><Editors /></page>; }
`;

const labelOf = node => node.props.ariaLabel ?? node.props['aria-label'] ?? '';

const without = value => (Array.isArray(value) ? value.map(without) : value && typeof value === 'object' ? Object.fromEntries(Object.entries(value).filter(([key]) => key !== 'id').map(([key, held]) => [key, without(held)])) : value);

/** The target, and where in it a paste goes: the field that opens at a press on what reads so. */
const target = isJson => createDocument({ ...(isJson ? { title: 'Notes' } : {}), blocks: [paragraph('Before', { id: 'p' }), list('bullet', [listItem('Item', { id: 'i' })], { id: 'l' }), table(['Head', 'To'], [['cell', 'ten']], { id: 't' }), codeBlock('let', { id: 'c' }), paragraph('After', { id: 'z' })] });
const PLACES = {
  'an open paragraph': { opens: 'Before', whole: type => type !== 'paragraph' && type !== 'heading' },
  'between blocks': { opens: 'Before', isPicked: true, whole: () => true },
  'a list item': { opens: 'Item', whole: type => type === 'code' || type === 'image' },
  'a table cell': { opens: 'cell' },
  'code': { opens: /^Edit code$/ },
  'the title': { opens: 'Notes', isJson: true },
};

for (const format of ['json', 'markdown']) {
  for (const [place, { opens, isPicked, whole, ...only }] of Object.entries(PLACES)) {
    if (only.isJson && format !== 'json') continue;
    test(`every block arrives with all its words wherever it is pasted, copied or cut, and one Undo takes it out (${format}, ${place})`, async () => {
      const all = fullBlocks();
      const isJson = format === 'json';
      const from = createJinshuSource({ key: 'from', defaultDoc: createDocument({ blocks: all.flatMap(({ block }, i) => [block, paragraph(`gap ${i}`, { id: `gap${i}` })]) }) });
      const asStored = new Map(from.getState().doc.blocks.map(one => [one.id, JSON.stringify(without(one))]));
      const to = createJinshuSource({ key: 'to', format, defaultDoc: target(isJson) });
      const start = JSON.stringify(to.getState().doc);
      const screen = await renderPage(PAGE, { env: desk, channels: { syncDoc: (params, channel) => serveOn(params.doc === 'from' ? from : to, params, channel) } });
      await screen.settle();
      const within = (id, test) => screen.queryAll(node => {
        if (!test(node)) return false;
        for (let at = node; at; at = at.parent) if (at.testId === id) return true;
        return false;
      });
      const areas = id => within(id, node => node.tag === 'textarea' || node.tag === 'input');
      const heldIn = id => within(id, node => node.tag === 'textarea' && /selected$/.test(labelOf(node)))[0];
      const press = async (node, said) => {
        // The button around it, or the one laid over it.
        while (node && node.tag !== 'button') node = node.parent?.children.find(({ tag }) => tag === 'button') ?? node.parent;
        assert.ok(node, `${said}; on the page: ${screen.nodes.filter(n => n.text).map(n => n.text).join(' | ').slice(0, 600)}`);
        screen.press(node);
        await screen.settle();
      };
      const textIn = (id, text) => within(id, node => node.tag === 'text' && node.text === text)[0];
      const button = (id, label) => within(id, node => node.tag === 'button' && labelOf(node) === label && node.props.enabled !== 0)[0];
      const close = async () => {
        const open = areas('to').at(-1);
        if (open && open !== heldIn('to')) screen.key(open, 'Escape');
        await screen.settle();
      };
      for (const [i, { type, block, words }] of all.entries()) for (const isCut of [false, true]) {
        const said = `${isCut ? 'cut' : 'copied'} ${type} into ${place}`;
        // The block and nothing else: from the paragraph below it up, and that one let go.
        await press(textIn('from', `gap ${i}`), said);
        screen.key(areas('from')[0], 'Escape');
        await screen.settle();
        screen.key(heldIn('from'), 'ArrowUp');
        await screen.settle();
        if (isCut) screen.cut(heldIn('from'));
        else screen.copy(heldIn('from'));
        const clip = screen.clipboard.at(-1);
        assert.ok(clip.html.includes('data-jinshu-copy'), said);
        if (isCut) {
          await screen.settle();
          assert.ok(!JSON.stringify(from.getState().doc).includes(`"id":"${block.id}"`), `${said}: is out`);
        }
        await press(typeof opens === 'string' ? textIn('to', opens) : within('to', node => node.tag === 'button' && opens.test(labelOf(node)))[0], `${said}: the way in`);
        if (isPicked) {
          screen.key(areas('to')[0], 'Escape');
          await screen.settle();
        }
        const field = isPicked ? heldIn('to') : areas('to').at(-1);
        assert.ok(field, `${said}: a field`);
        // A line of its own takes a paste as letters, without the breaks.
        if (field.tag === 'input' || field.props.ariaLabel === 'Document title') screen.paste(field, { text: ' ' + clip.text.replace(/\s*\n\s*/g, ' ') });
        else {
          if (!isPicked) screen.selectText(field, field.props.inputValue.length, field.props.inputValue.length);
          screen.paste(field, clip);
        }
        await screen.settle();
        await close();
        const { doc } = to.getState();
        const stands = JSON.stringify(doc);
        assert.deepEqual(words.filter(([, one]) => !stands.includes(one)), [], `${said}: missing in ${stands}`);
        if (isJson && whole?.(type)) {
          const same = asStored.get(block.id);
          assert.ok([...doc.blocks, ...doc.blocks.flatMap(({ items = [] }) => items.flatMap(({ blocks = [] }) => blocks))].some(one => JSON.stringify(without(one)) === same), `${said}: as it was, in ${stands}`);
        } else if (place !== 'code' && place !== 'the title') assert.doesNotMatch(stands, /```|!\[|!\\\\\[|⟦/, `${said}: no Markdown for letters`);
        // A line across says nothing a cell could hold.
        if (words.length > 0 || stands !== start) await press(button('to', 'Undo'), `${said}: Undo`);
        assert.equal(JSON.stringify(to.getState().doc), start, `${said}: one Undo takes it out`);
        await close();
        if (isCut) from.undo();
        await screen.settle();
      }
    });
  }
}

for (const format of ['json', 'markdown']) test(format + ' copies with words and files go to the selected place', async () => {
  const isJson = format === 'json';
  const shots = [];
  const media = { pick: async () => null, upload: async file => {
    shots.push(file.name);
    return { src: 'https://cdn.example/' + file.name };
  } };
  const files = [{ type: 'image/png', path: 'lx://temp/order', name: 'order.png', size: 10 }];
  const first = target(isJson);
  const doc = { ...first, blocks: [...first.blocks, image('https://cdn.example/old.png', { alt: 'Old' })] };
  const cases = [
    ['Edit paragraph', b => plainText(b[0].runs)],
    ['Edit item 1', b => plainText(b[1].items[0].runs)],
    ['Edit row 1, column 1', b => plainText(b[2].rows[1].cells[0].runs)],
    ['Edit code', b => b[3].code],
    ['selected', b => plainText(b[1].runs)],
    ['Old', b => isJson ? plainText(b[5].caption) : b[5].alt],
    ...(isJson ? [['Edit document title', (_, title) => title]] : []),
  ];
  for (const [place, read] of cases) {
    const source = createJinshuSource({ key: 'to', format, defaultDoc: doc, media });
    const screen = await renderPage(linked => `import { useView } from '@lingxia/view';
import { JinshuEditor } from ${JSON.stringify(linked + '/src/JinshuEditor/JinshuEditor')};
export function render() {
  const { actions } = useView();
  return <page>{actions?.syncDoc && <JinshuEditor channel={actions.syncDoc} docKey="to" confirmLeave={false} />}</page>;
}`, { env: desk, channels: { syncDoc: (params, channel) => serveOn(source, params, channel) } });
    await screen.settle();
    const by = name => screen.queryAll(n => n.tag === 'button' && labelOf(n).startsWith(name))[0];
    const field = () => screen.queryAll(n => n.tag === 'textarea' || n.tag === 'input').at(-1);
    const picked = place === 'selected';
    const button = by(picked ? 'Edit paragraph' : place) ?? (place === 'Old' ? by('Image: Old') : undefined);
    assert.ok(button, place);
    screen.press(button);
    await screen.settle();
    if (picked) screen.key(field(), 'Escape');
    if (place === 'Old') screen.press(screen.getByText(isJson ? 'Add a caption' : 'Old').parent);
    await screen.settle();
    const sheet = place.startsWith('Edit row');
    const illustrated = picked || place.startsWith('Edit item');
    shots.length = 0;
    const html = sheet ? '<table><tr><td>West</td><td>East</td></tr></table>' : illustrated ? '<p>West</p><img src="file:///order.png">' : '<p>West</p>';
    screen.paste(field(), { text: sheet ? 'West\tEast' : 'West', html, files, selection: { start: 0, end: 0 } });
    await screen.settle();
    if (!picked && field()) screen.blur(field());
    await screen.settle();
    const after = source.getState().doc;
    assert.match(read(after.blocks, after.title), /^West/, place);
    if (sheet) assert.equal(plainText(after.blocks[2].rows[1].cells[1].runs), 'East');
    assert.deepEqual(shots, illustrated ? ['order.png'] : [], place);
    if (illustrated) {
      const picture = picked ? after.blocks[2] : after.blocks[1].items[0].blocks[0];
      assert.equal(picture.src, 'https://cdn.example/order.png', place);
    }
    source.undo();
    await screen.settle();
    assert.deepEqual(source.getState().doc, doc, place);
  }
});

for (const format of ['json', 'markdown']) for (const page of [false, true]) {
  test(format + (page ? ' page' : ' source') + ' copies from the other format with literal signs, links and boxes', async () => {
    const other = format === 'markdown' ? 'json' : 'markdown';
    const mark = other === 'json' ? { highlight: 'accent' } : {};
    const words = 'Flags ++verbose++ C++17 and C++20';
    const signs = paragraph([{ text: 'Flags', ...mark }, { text: words.slice(5) }], { id: 'signs' });
    const tasks = list('task', [listItem('Done', { checked: true }), listItem('Open')], { id: 'tasks' });
    const link = paragraph([{ text: 'Go', link: '#summary' }], { id: 'link' });
    const title = heading(2, [{ text: 'Summary', ...mark }], { id: 'summary' });
    for (const place of ['inline', 'selected', 'reference', 'item']) {
      const blocks = place === 'reference' ? [link, title] : place === 'item' ? [tasks] : [signs];
      const from = createJinshuSource({ key: 'from', format: other, defaultDoc: createDocument({ blocks }) });
      const first = createDocument({ blocks: [paragraph('Start', { id: 'start' }), list('bullet', [listItem('Item'), listItem('After')])] });
      let file;
      const to = createJinshuSource({ key: 'to', format, defaultDoc: first, saveMode: 'manual',
        save: async ({ text }) => { file = text; return { status: 'saved', version: '2' }; } });
      const screen = await renderPage(linked => `import { useLocal, useView } from '@lingxia/view';
import { JinshuEditor } from ${JSON.stringify(linked + '/src/index')};
export function render() {
  const { actions, data } = useView();
  const doc = useLocal<any>(JSON.parse(data.first));
  const copying = useLocal(true);
  return <page>
    <button data-testid="switch" onClick={() => copying.set(false)}><text>Switch</text></button>
    <text data-testid="output">{JSON.stringify(doc.value)}</text>
    {actions?.syncDoc && (copying.value ? <JinshuEditor key="from" channel={actions.syncDoc} docKey="from" confirmLeave={false} />
      : data.page ? <JinshuEditor key="page" doc={doc.value} format={data.format} onChange={d => doc.set(d)} confirmLeave={false} />
      : <JinshuEditor key="to" channel={actions.syncDoc} docKey="to" confirmLeave={false} />)}
  </page>;
}`, { env: desk, data: { first: JSON.stringify(first), page, format },
        channels: { syncDoc: (params, channel) => serveOn(params.doc === 'from' ? from : to, params, channel) } });
      const field = () => screen.queryAll(n => n.tag === 'textarea')[0];
      const open = async (id, label) => {
        screen.press(label ? screen.queryAll(n => labelOf(n).startsWith(label))[0] : openerOf(screen, id));
        await screen.settle();
      };
      const select = async () => {
        screen.key(field(), 'Escape');
        await screen.settle();
      };
      await screen.settle();
      await open(blocks[0].id, place === 'item' ? 'Edit to-do 1, done' : null);
      await select();
      if (place === 'reference' || place === 'item') {
        screen.key(field(), 'Shift+ArrowDown');
        await screen.settle();
      }
      screen.copy(field());
      const clip = screen.clipboard.at(-1);
      screen.press(screen.getByTestId('switch'));
      await screen.settle();
      await open('start', place === 'item' ? 'Edit item 1' : null);
      if (place !== 'inline' && place !== 'item') await select();
      const end = place === 'item' ? 4 : 5;
      screen.paste(field(), { ...clip, selection: { start: place === 'inline' ? 0 : end, end } });
      await screen.settle();
      if (place === 'item') assert.ok(screen.queryAll(n => labelOf(n).startsWith('Edit to-do 1, done')).length);
      else assert.ok(screen.nodes.some(n => (n.text ?? n.props.inputValue ?? '').includes(place === 'reference' ? 'Summary' : 'C++17')), place);
      let doc;
      if (page) doc = JSON.parse(screen.getByTestId('output').text);
      else {
        const saving = to.save();
        await screen.settle();
        assert.equal((await saving).status, 'saved');
        doc = format === 'json' ? JSON.parse(file) : markdownToDocument(file).doc;
      }
      if (format === 'markdown' && page) doc = markdownToDocument(documentToMarkdown(doc).text).doc;
      if (place === 'item') {
        assert.deepEqual(doc.blocks.slice(1).map(b => b.style), ['bullet', 'task', 'bullet']);
        assert.deepEqual(doc.blocks[2].items.map(item => !!item.checked), [true, false]);
      } else if (place === 'reference') {
        assert.equal(doc.blocks[2].type, 'heading');
        assert.equal(doc.blocks[1].runs[0].link, '#' + doc.blocks[2].id);
      } else assert.equal(plainText(doc.blocks[place === 'inline' ? 0 : 1].runs), words);
    }
  });
}
