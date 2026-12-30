// The editor in a scroll of the page's own, once the document is longer than a page can hold.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { openerOf, renderPage } from '../testing/harness.mjs';
import { engineLists } from '../testing/engineLists.mjs';
import { codeBlock, createDocument, details, heading, paragraph, plainText } from '../schema/index.ts';
import { agentAs, applyBatch, createJinshuSource, serveOn } from '../testing/source.mjs';

const desk = { sizeClass: 'regular', pointer: 'fine', viewport: { width: 1100, height: 760 } };
const phone = { sizeClass: 'compact', pointer: 'coarse', viewport: { width: 390, height: 844 } };
const MOST = 4_096;
const lines = (count, prefix = 'p') => Array.from({ length: count }, (_, i) => paragraph(`Line ${prefix}${i} of some length.`, { id: `${prefix}${i}` }));
const agent = { kind: 'agent', id: 'a', label: 'Ada' };

async function open(blocks, { env = desk, props = '', act } = {}) {
  const source = createJinshuSource({ key: 'd', defaultDoc: createDocument({ blocks }) });
  act?.(source);
  const page = await renderPage(linked => `import { useView } from '@lingxia/view';
import { JinshuEditor, useJinshuNav } from ${JSON.stringify(`${linked}/src/index`)};
export function render() {
  const { actions } = useView();
  const nav = useJinshuNav();
  return actions?.syncDoc ? <page><button aria-label="Jump" onClick={() => nav.scrollTo('p850')} /><JinshuEditor channel={actions.syncDoc} docKey="d" nav={nav} confirmLeave={false} data-testid="ed" ${props} /></page> : <view />;
}`, { env, channels: { syncDoc: (params, channel) => serveOn(source, params, channel) } });
  await page.settle();
  const lists = engineLists(page, env.viewport);
  const rest = async move => {
    const stop = await (move ?? lists.scrollBy(0));
    assert.ok(stop.nodes < MOST && stop.settled, `${stop.nodes} nodes`);
    return stop;
  };
  const press = async (label, at = 0) => {
    page.press(page.queryAll(n => n.tag === 'button' && n.props.ariaLabel === label)[at]);
    await page.settle();
  };
  const blocksOf = () => page.getByTestId('ed-blocks');
  return { page, source, lists, rest, press, blocksOf };
}
const field = page => page.queryAll(n => n.tag === 'textarea')[0];
const caretOf = page => Array.from(field(page).props.selectionRequest ?? []).slice(1, 3);
const rowOf = (page, id) => page.queryAll(n => String(n.props.elementId ?? '').endsWith(`-r-${id}`))[0];
/** Where the page was asked to go since this was last read, once what waits for it has run. */
async function wentTo({ page, rest }) {
  const ids = [];
  for (let i = 0; i < 8; i++) {
    ids.push(...JSON.parse(page.host.__lingxiaTakeReveals() || '[]').map(each => String(each.id ?? each)));
    await rest();
    await page.advance(100);
  }
  return ids;
}
const textOf = (source, id) => plainText(source.getState().doc.blocks.find(block => block.id === id).runs);

test('a field scrolled far away comes back with its text and its caret', async () => {
  for (const env of [desk, phone]) {
    const { page, source, lists, rest } = await open(lines(1_000), { env });
    await rest(lists.scrollTo(400));
    page.press(openerOf(page, 'p402'));
    await rest();
    page.type(field(page), 'Written here.');
    page.selectText(field(page), 7, 7, { line: 0, lineCount: 1 });
    await rest();
    lists.focus(field(page));
    await rest(lists.scrollTo(700));
    assert.equal(field(page).props.inputValue, 'Written here.');
    assert.ok(rowOf(page, 'p402'));
    assert.equal(rowOf(page, 'p403'), undefined);
    page.key(field(page), 'Mod+B');
    await rest();
    assert.equal(field(page).props.inputValue, '**Written** here.');
    assert.deepEqual(caretOf(page), [9, 9]);
    page.key(field(page), 'Mod+B', { selection: { start: 9, end: 9 } });
    await rest();
    assert.deepEqual(caretOf(page), [7, 7]);
    await rest(lists.scrollTo(401));
    assert.equal(field(page).props.inputValue, 'Written here.');
    lists.focus(null);
    page.key(field(page), 'Escape');
    await rest();
    assert.equal(textOf(source, 'p402'), 'Written here.');
  }
});

test('Find, a jump, the block to open at and an agent\'s View reach a block that is not built', async () => {
  const last = (ids, id) => assert.match(ids.at(-1) ?? 'nowhere', new RegExp(`-[brs]-${id}$`));
  for (const env of [desk, phone]) {
    const found = await open(lines(1_000), { env });
    await found.rest(found.lists.scrollTo(0));
    assert.equal(rowOf(found.page, 'p850'), undefined);
    await found.press('Jump');
    last(await wentTo(found), 'p850');
    if (env === desk) {
      found.page.command('Mod+F');
      await found.page.settle();
      found.page.type(found.page.queryAll(n => n.props.ariaLabel === 'Find text')[0], 'Line p640 ');
      last(await wentTo(found), 'p640');
      // The keys of a selected block stay while it is scrolled away.
      await found.rest(found.lists.scrollTo(300));
      found.page.press(openerOf(found.page, 'p302'));
      await found.rest();
      found.page.key(field(found.page), 'Escape');
      await found.rest(found.lists.scrollTo(700));
      assert.equal(rowOf(found.page, 'p303'), undefined);
      found.page.key(found.page.queryAll(n => n.props.ariaLabel === '1 block selected' && n.tag === 'textarea')[0], 'ArrowDown');
      last(await wentTo(found), 'p303');
    }
    for (const [id, mode] of [['p930', 'suggest'], ['p120', 'direct']]) {
      agentAs(found.source, agent).apply([{ op: 'edit', id, find: 'some', replace: 'any' }], { base: found.source.getState().revision, mode });
      await found.page.settle();
      await wentTo(found);
      await found.press('View');
      last(await wentTo(found), id);
    }

    const opened = await open(lines(1_000), { env, props: 'openAt="p710"' });
    last(await wentTo(opened), 'p710');
  }
});

test('a document that grows past what a page holds, and shrinks back, leaves the open field its text and caret', async () => {
  for (const env of [desk, phone]) {
    const { page, source, rest, blocksOf } = await open(lines(300), { env });
    await rest();
    assert.equal(blocksOf().tag, 'view');
    page.press(openerOf(page, 'p4'));
    await rest();
    page.type(field(page), 'Written here.');
    page.selectText(field(page), 7, 7, { line: 0, lineCount: 1 });
    await rest();
    const { batchId } = agentAs(source, agent).apply([{ op: 'insert', at: { after: 'p9' }, blocks: lines(900, 'n') }], { mode: 'direct', base: source.getState().revision });
    await rest();
    assert.equal(blocksOf().tag, 'list');
    assert.equal(field(page).props.inputValue, 'Written here.');
    assert.deepEqual(caretOf(page), [7, 7]);
    page.type(field(page), 'Written right here.');
    page.selectText(field(page), 13, 13, { line: 0, lineCount: 1 });
    await rest();
    assert.equal(source.getState().doc.blocks.length, 1200);
    source.undo(batchId);
    await rest();
    assert.equal(source.getState().doc.blocks.length, 300);
    assert.equal(field(page).props.inputValue, 'Written right here.');
    assert.ok([7, 13].includes(caretOf(page)[0]), 'asked for where it is, if at all');
    page.key(field(page), 'Escape');
    await rest();
    assert.equal(textOf(source, 'p4'), 'Written right here.');
  }
});

test('as the blocks move into a list, code not yet saved, an open toggle and the selected block stay', async () => {
  const { page, source, rest } = await open([codeBlock('one', { id: 'c' }), details('More', [paragraph('Inside.', { id: 'in' })], { id: 't' }), ...lines(300)]);
  await rest();
  const shows = text => page.nodes.some(n => n.tag === 'text' && n.text === text);
  page.press(page.queryAll(n => n.tag === 'button' && /^(Show|Expand|Open)/.test(n.props.ariaLabel ?? ''))[0]);
  await rest();
  assert.ok(shows('Inside.'));
  page.press(page.queryAll(n => n.props.ariaLabel === 'Edit code')[0]);
  await rest();
  page.type(field(page), 'one, two');
  page.selectText(field(page), 3, 3, { line: 0, lineCount: 1 });
  agentAs(source, agent).apply([{ op: 'insert', at: { after: 'p9' }, blocks: lines(900, 'n') }], { base: source.getState().revision });
  await rest();
  assert.equal(page.getByTestId('ed-blocks').tag, 'list');
  assert.equal(field(page).props.inputValue, 'one, two');
  assert.deepEqual(caretOf(page), [3, 3]);
  assert.ok(shows('Inside.'));
  page.key(field(page), 'Escape');
  await rest();
  assert.equal(source.getState().doc.blocks[0].code, 'one, two');
  assert.ok(page.queryAll(n => /1 block selected/.test(n.props.ariaLabel ?? n.text ?? '')).length > 0);
});

test('a paste that takes the document past the limit puts the caret after it, and the page there', async () => {
  const opened = await open(lines(300), { env: phone });
  const { page, source, rest } = opened;
  page.press(openerOf(page, 'p100'));
  await rest();
  page.paste(field(page), { text: Array.from({ length: 900 }, (_, i) => `Pasted ${i}`).join('\n\n'), selection: { start: 0, end: 0 } });
  await rest();
  assert.equal(source.getState().doc.blocks.length, 1_200);
  const ids = await wentTo(opened);
  const { blocks } = source.getState().doc;
  const end = blocks.findIndex(block => plainText(block.runs) === 'Pasted 899');
  assert.equal(blocks[end + 1].id, 'p100', 'before the paragraph it was pasted at');
  assert.ok(ids.some(id => id.endsWith('-p100')), String(ids));
  await rest(opened.lists.scrollTo(end + 1));
  assert.equal(field(page).props.inputValue, plainText(blocks[end + 1].runs));
  assert.deepEqual(caretOf(page), [0, 0]);
});

test('a block dragged in the list lands where it is dropped; a stream and a suggestion show in it', async () => {
  const { page, source, lists, rest, blocksOf } = await open(lines(1_000), {
    act: source => applyBatch(source, { batchId: 's', origin: agent, base: source.getState().revision, mode: 'suggest', ops: [{ op: 'edit', id: 'p900', find: 'some', replace: 'any' }] }),
  });
  await rest(lists.scrollTo(500));
  await rest(lists.lift(502));
  await rest(lists.scrollBy(3_000));
  assert.ok(lists.rowAt(502), 'held, it stays built');
  await rest(lists.lift());
  page.reorder(blocksOf(), 502, 505);
  await rest();
  assert.deepEqual(source.getState().doc.blocks.slice(501, 507).map(block => block.id), ['p501', 'p503', 'p504', 'p505', 'p502', 'p506']);
  const stream = agentAs(source, agent).stream({ at: { after: 'p20' } });
  stream.push('<p>Coming in.</p>');
  await new Promise(resolve => setTimeout(resolve, 150));
  await rest(lists.scrollTo(19));
  assert.ok(page.nodes.some(n => n.text === 'Coming in.'));
  await rest(lists.scrollTo(899));
  assert.ok(page.queryAll(n => /^Accept/.test(n.props.ariaLabel ?? '')).length > 0);
});

test('typewriter scrolling follows the caret\'s line in a document of any length', async () => {
  for (const props of ['typewriterMode', 'scrollable typewriterMode']) {
    const { page, lists, rest } = await open([heading(1, 'Top', { id: 'h' }), ...lines(1_000)], { props });
    await rest(lists.scrollTo(400));
    page.press(openerOf(page, 'p401'));
    await rest();
    page.layout(field(page).parent, { width: 600, height: 90 });
    page.host.__lingxiaTakeReveals();
    page.selectText(field(page), 3, 3, { line: 1, lineCount: 3 });
    await rest();
    const [asked] = JSON.parse(page.host.__lingxiaTakeReveals());
    const marker = page.queryAll(n => n.props.elementId === asked.id)[0];
    assert.match(asked.id, /-caret-line$/);
    assert.equal(marker.props.insetTop + marker.props.height / 2, 45);
  }
});
