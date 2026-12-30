import assert from 'node:assert/strict';
import { test } from 'node:test';
import { openerOf, renderPage } from '../testing/harness.mjs';
import { createDocument, paragraph, table } from '../schema/index.ts';
import { agentAs, applyBatch, createJinshuSource, serveOn } from '../testing/source.mjs';

const desk = { pointer: 'fine', sizeClass: 'regular', viewport: { width: 1200, height: 800 } };
const report = () => createDocument({ title: 'Report', blocks: [
  paragraph('First', { id: 'p' }), paragraph('Second', { id: 'q' }),
  table(['Heading', 'Unit'], [['Value', 'm'], ['Next', 's']], { id: 't' }),
] });

/** The editor on `source`, as a person without a pointer meets it. */
async function open(source, attributes = '') {
  const page = await renderPage(linked => `
import { useView } from '@lingxia/view';
import { JinshuEditor } from ${JSON.stringify(`${linked}/src/JinshuEditor/JinshuEditor`)};
export function render() {
  const { actions } = useView();
  return <page>{actions?.syncDoc && <JinshuEditor channel={actions.syncDoc} docKey="report" ${attributes} />}</page>;
}`, { env: desk, channels: { syncDoc: (params, channel) => serveOn(source, params, channel) } });
  await page.settle();
  const named = name => page.queryAll(node => node.props.ariaLabel === name)[0];
  const role = name => page.queryAll(node => node.props.role === name);
  const pressText = async text => {
    let node = page.getByText(text);
    while (node.tag !== 'button') node = node.parent;
    page.press(node);
    await page.settle();
  };
  const press = async name => {
    page.press(named(name));
    await page.settle();
  };
  const type = async (id, text) => {
    page.press(openerOf(page, id));
    await page.settle();
    page.type(named('Edit paragraph'), text);
    await page.settle();
  };
  /** What the lines that are read as they change say now. */
  const said = () => role('status').map(node => node.text ?? node.props.text ?? '').filter(text => text !== '');
  return { page, named, role, press, pressText, type, said };
}
const started = (options = {}) => createJinshuSource({ key: 'report', defaultDoc: report(), ...options });
const untilSaved = async (source, page, saving) => {
  await page.settle();
  await saving;
  await new Promise(resolve => setTimeout(resolve, 0));
  await page.settle();
  assert.equal(source.getState().saveStatus, 'saved');
};

test('the keyboard is where the work goes on: after a title, an answer, a notice, Find, and a deleted block', async () => {
  const source = started();
  const { page, named, press, pressText, role } = await open(source);
  await press('Edit document title');
  page.key(named('Document title'), 'Escape');
  await page.settle();
  assert.ok(named('Edit document title').props.focusRequest, 'the title');

  const suggest = (id, find, replace) => agentAs(source, { kind: 'agent', id: 'writer' }).apply([{ op: 'edit', id, find, replace }], { base: source.getState().revision, mode: 'suggest' });
  suggest('q', 'Second', 'Last');
  suggest('p', 'First', 'Opening');
  await page.settle();
  const editor = () => role('group').find(node => node.props.ariaLabel === 'Report').props.focusRequest ?? 0;
  for (const answer of ['Accept', 'Reject']) {
    const before = editor();
    await press(answer);
    assert.ok(editor() > before, `${answer}: on to the editor, whose first stop is the next question`);
  }

  page.press(openerOf(page, 'p'));
  await page.settle();
  const field = () => named('Edit paragraph');
  const before = field().props.focusRequest ?? 0;
  await press('Find and replace');
  await press('Close find');
  assert.ok(field().props.focusRequest > before, 'the field Find was opened from');

  const text = field().props.inputValue;
  await press('Block actions');
  await pressText('Delete block');
  const gap = named('Between blocks');
  assert.ok(gap.props.autoFocus || gap.props.focusRequest);
  page.key(gap, 'ArrowDown');
  await page.settle();
  assert.notEqual(field().props.inputValue, text, 'the arrows go on from the gap');
});

test('a table in the editor is one grid: each closed cell a single node with its role, and a chosen row says so', async () => {
  const { page, named, role, press } = await open(started());
  assert.deepEqual([role('grid').length, role('row').length, role('columnheader').length, role('gridcell').length], [1, 3, 2, 4]);
  assert.ok([...role('columnheader'), ...role('gridcell')].every(node => node.tag === 'button'), 'the arrows move between cells that take the focus themselves');
  await press('Select row 1');
  assert.equal(named('Select row 1').props.ariaPressed, 1);
  assert.deepEqual(role('gridcell').map(node => Boolean(node.props.ariaSelected)), [true, true, false, false]);
  await press('Delete row');
  assert.ok(role('group').find(node => node.props.ariaLabel.startsWith('Table')).props.focusRequest, 'the table, its row gone');
});

test('Saved is read aloud after a save that was asked for, not each time a document saves itself', async () => {
  for (const saveMode of ['manual', 'auto']) {
    const source = started({ saveMode, save: async () => ({ status: 'saved', version: 'v2' }) });
    const { page, type, said } = await open(source);
    await type('p', 'First, longer');
    await untilSaved(source, page, saveMode === 'auto' ? source.save() : void page.command('Mod+S'));
    assert.deepEqual(said().filter(text => text === 'Saved'), saveMode === 'auto' ? [] : ['Saved'], saveMode);
    applyBatch(source, { batchId: 'x', origin: { kind: 'app', id: 'sync' }, base: source.getState().revision, ops: [{ op: 'edit', id: 'q', find: 'Second', replace: 'Other' }] });
    await page.settle();
    await untilSaved(source, page, source.save());
    assert.deepEqual(said().filter(text => text === 'Saved'), [], `${saveMode}: the next one is not asked for`);
  }
});

test("a page's own save that fails says so, until the next one goes through", async () => {
  const page = await renderPage(linked => `
import { JinshuEditor } from ${JSON.stringify(`${linked}/src/JinshuEditor/JinshuEditor`)};
import { createDocument, paragraph } from ${JSON.stringify(`${linked}/src/schema/index`)};
import { useLocal } from '@lingxia/view';
const doc = createDocument({ blocks: [paragraph('Draft', { id: 'p' })] });
export function render() {
  const tries = useLocal(0);
  const save = async () => {
    tries.set(tries.value + 1);
    if (tries.value < 2) throw Error('away');
  };
  return <page><JinshuEditor doc={doc} onChange={() => {}} saveStatus="dirty" saveAction={save} confirmLeave={false} /></page>;
}`, { env: desk });
  const failed = () => page.queryAll(node => node.text === "Couldn't save your changes").length;
  for (const left of [1, 0]) {
    page.press(page.queryAll(node => node.props.ariaLabel === 'Save')[0]);
    await page.settle();
    assert.equal(failed(), left);
  }
});

test('a change shown by color and a line through it is also read as one', async () => {
  const source = started();
  const { page } = await open(source);
  const writer = agentAs(source, { kind: 'agent', id: 'writer' });
  writer.apply([{ op: 'edit', id: 'q', find: 'Second', replace: 'Last' }], { base: source.getState().revision, mode: 'suggest' });
  writer.apply([{ op: 'edit', id: 'p', find: 'First', replace: 'First of all' }], { base: source.getState().revision, mode: 'suggest' });
  await page.settle();
  const read = page.queryAll(node => node.tag === 'text' && node.props.ariaLabel).map(node => node.props.ariaLabel);
  assert.ok(read.includes('From “Second” to “Last”'), JSON.stringify(read));
  assert.ok(read.includes('From “First” to “First of all”'), JSON.stringify(read));
});

test('leaving with words no document took and nothing keeps: the dialog says to copy them', async () => {
  const source = started({ save: async () => ({ status: 'saved', version: 'v2' }) });
  const { page, named, type } = await open(source);
  await type('q', 'Second, mine');
  applyBatch(source, { batchId: 'x', origin: { kind: 'app', id: 'sync' }, base: source.getState().revision, ops: [{ op: 'edit', id: 'q', find: 'Second', replace: 'Second, theirs' }] });
  await page.settle();
  page.key(named('Edit paragraph'), 'Escape');
  await page.settle();
  page.requestLeave('back');
  await page.settle();
  assert.ok(page.queryAll(node => node.text?.includes('Copy it before you leave')).length > 0);
});

test('a title longer than a field holds says so when it is pressed', async () => {
  const { page, press } = await open(started({ defaultDoc: createDocument({ title: 'Long title. '.repeat(6000), blocks: [paragraph('First', { id: 'p' })] }) }));
  await press('Edit document title');
  assert.ok(page.getByText('This text is too long to edit in one field'));
});

test('the reader reads the number of an item, a picture without words as one, and an equation once', async () => {
  const page = await renderPage(linked => `
import { JinshuView } from ${JSON.stringify(`${linked}/src/JinshuView/JinshuView`)};
import { createDocument, image, list, listItem, mathBlock } from ${JSON.stringify(`${linked}/src/schema/index`)};
const doc = createDocument({ blocks: [image('https://example.com/a.png'), mathBlock('x^2'), list('ordered', [listItem('One')]), list('bullet', [listItem('Two')])] });
export function render() { return <page><JinshuView doc={doc} /></page>; }`);
  const picture = page.queryAll(node => node.tag === 'button' && node.children?.some(child => child.tag === 'image'))[0];
  assert.equal(picture.props.ariaLabel, 'View image: Image without a description');
  const math = page.queryAll(node => node.props.role === 'img' && node.props.ariaLabel?.includes('x'));
  assert.equal(math.length, 1);
  assert.deepEqual(['1.', '•'].map(marker => page.queryAll(node => node.text === marker)[0].props.ariaHidden === 1), [false, true]);
});
