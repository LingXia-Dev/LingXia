import { test } from 'node:test';
import assert from 'node:assert/strict';
import { renderExample, zh } from '../testing/harness.mjs';

const desk = { sizeClass: 'regular', pointer: 'fine', viewport: { width: 1280, height: 900 } };
const labeled = (screen, label) => screen.queryAll(node => node.props.ariaLabel === label);

test('Draft: the toolbar and its controls are named in the page language', async () => {
  const en = await renderExample('JinshuEditor/JinshuEditor', 'Draft', { env: desk });
  assert.equal(labeled(en, 'Document toolbar').length, 1);
  assert.equal(labeled(en, 'Find and replace').length, 1);
  const cn = await renderExample('JinshuEditor/JinshuEditor', 'Draft', { env: { ...desk, ...zh.env } });
  assert.equal(labeled(cn, '文档编辑工具栏').length, 1);
  assert.equal(labeled(cn, '查找与替换').length, 1);
});

test('Draft: every block is drawn', async () => {
  const screen = await renderExample('JinshuEditor/JinshuEditor', 'Draft', { env: desk });
  for (const text of ['What a limit says', 'A limit describes where a function heads.']) assert.ok(screen.getByText(text), text);
});


// ---------------------------------------------------------------------------------------------
// The editor on a live source, through the same channel messages Logic sends.

import { renderPage } from '../testing/harness.mjs';
import { audio, callout, codeBlock, columns, createDocument, details, fileBlock, findBlockById, heading, image, list, listItem, mathBlock, paragraph, plainText, quote, run, table, video } from '../schema/index.ts';
import { createJinshuSource } from '../source/index.ts';
import { agentCall, toolsOver } from '../testing/agent.mjs';

const flush = () => new Promise(resolve => setTimeout(resolve, 0));
const labelOf = n => n.props.ariaLabel ?? n.props['aria-label'];
const hasLabel = (screen, label) => screen.queryAll(n => labelOf(n) === label).length > 0;
const byLabel = (screen, label) => {
  const hit = screen.queryAll(n => labelOf(n) === label)[0];
  assert.ok(hit, `no element labeled "${label}"`);
  return hit;
};
const hasText = (screen, text) => screen.queryAll(n => n.props.text === text || n.text === text).length > 0 || (() => {
  try {
    return Boolean(screen.getByText(text));
  } catch {
    return false;
  }
})();
function pressText(screen, text) {
  let node = screen.getByText(text);
  while (node && node.tag !== 'button') node = node.parent;
  assert.ok(node, `no button around "${text}"`);
  screen.press(node);
}

const lessonDoc = () =>
  createDocument({
    title: 'Week 3',
    blocks: [heading(1, 'Week 3', { id: 'h' }), paragraph('First paragraph.', { id: 'p1' }), paragraph('Second paragraph.', { id: 'p2' }), paragraph('Third.', { id: 'p3' })],
  });

/** The editor on `source`, which answers its `syncDoc` channel as Logic does; `ask` records its argument. */
const SOURCE_TOOL = "tools={['find', 'history', 'source']}";

async function mountLive(source, env = desk, attributes = '') {
  const asked = [];
  const screen = await renderPage(
    linked => `import { useView } from '@lingxia/view';
import { JinshuEditor } from ${JSON.stringify(`${linked}/src/JinshuEditor/JinshuEditor`)};
function Editor() {
  const { actions } = useView();
  if (!actions?.syncDoc) return <view />;
  return <JinshuEditor channel={actions.syncDoc} docKey="w3" onAskAgent={ids => void actions.ask({ ids })} confirmLeave={false} data-testid="w3"${attributes ? ` ${attributes}` : ''} />;
}
export function render() {
  return <page><Editor /></page>;
}
`,
    {
      env,
      actions: { ask: async args => void asked.push(JSON.parse(JSON.stringify(args))) },
      channels: { syncDoc: (params, channel) => source.serve(params, channel) },
    },
  );
  const settle = () => screen.settle();
  await settle();
  return { screen, asked, settle };
}

test('agent change: a bar names the agent and the count, and undoes that batch only', async () => {
  const source = createJinshuSource({ key: 'w3', defaultDoc: lessonDoc() });
  const { screen, settle } = await mountLive(source);
  assert.ok(screen.getByText('Second paragraph.'));
  const tools = toolsOver({ w3: source });
  await tools.call('jinshu_edit', { doc: 'w3', base: 1, ops: [{ op: 'edit', id: 'p2', find: 'Second', replace: 'Agent' }] });
  await settle();
  assert.ok(screen.getByText('Codex changed 1 block'));
  // The bar's View steps through the changes; no floating pill covers the text.
  assert.ok(hasText(screen, 'View'));
  assert.ok(!hasLabel(screen, 'Go to the next change'));
  pressText(screen, 'Undo this change');
  await settle();
  assert.equal(plainText(source.getState().doc.blocks[2].runs), 'Second paragraph.');
  assert.ok(!hasText(screen, 'Codex changed 1 block'));
});

test('agent change on screen: View hides while every changed block shows, and comes back when one scrolls away', async () => {
  const source = createJinshuSource({ key: 'w3', defaultDoc: lessonDoc() });
  const screen = await renderPage(
    linked => `import { useView } from '@lingxia/view';
import { JinshuEditor, useJinshuNav } from ${JSON.stringify(`${linked}/src/index`)};
export function render() {
  const { actions } = useView();
  const nav = useJinshuNav();
  return <page><scroll data-testid="scroll" onVisibleChange={nav.onVisibleChange}>
    {actions?.syncDoc ? <JinshuEditor channel={actions.syncDoc} docKey="w3" nav={nav} confirmLeave={false} /> : <view />}
  </scroll></page>;
}
`,
    { env: desk, channels: { syncDoc: (params, channel) => source.serve(params, channel) } },
  );
  await screen.settle();
  // The nav's scope is the page's own `useId()`.
  const [row] = screen.queryAll(n => /^jinshu-.+-r-h$/.test(String(n.props.elementId ?? n.props.id ?? '')));
  const prefix = String(row.props.elementId ?? row.props.id).replace(/h$/, '');
  const at = (id, ratio, top) => ({ id: prefix + id, ratio, top });
  screen.visible(screen.getByTestId('scroll'), [at('h', 1, 0), at('p1', 1, 60)]);
  await toolsOver({ w3: source }).call('jinshu_edit', { doc: 'w3', base: 1, ops: [{ op: 'edit', id: 'p2', find: 'Second', replace: 'Agent' }] });
  await screen.settle();
  assert.ok(screen.getByText('Codex changed 1 block'));
  assert.ok(hasText(screen, 'View'), 'the change is below the screen');
  screen.visible(screen.getByTestId('scroll'), [at('p1', 1, 0), at('p2', 1, 80)]);
  assert.ok(!hasText(screen, 'View'), 'the change is on screen');
  assert.ok(screen.getByText('Codex changed 1 block'), 'the bar stays, with Undo');
  screen.visible(screen.getByTestId('scroll'), [at('p3', 1, 0)]);
  assert.ok(hasText(screen, 'View'), 'scrolled away, View steps back to it');
});

test('agent change while away: the next page opening shows it', async () => {
  const source = createJinshuSource({ key: 'w3', defaultDoc: lessonDoc() });
  await toolsOver({ w3: source }).call('jinshu_edit', { doc: 'w3', base: 1, ops: [{ op: 'edit', id: 'p1', find: 'First', replace: 'Away' }] });
  const { screen } = await mountLive(source, { ...desk, ...zh.env });
  assert.ok(screen.getByText('你不在时，Codex 修改了 1 处'));
});

test('approval queue: a suggestion and a save request wait in one bar, no dialog', async () => {
  const source = createJinshuSource({ key: 'w3', defaultDoc: lessonDoc(), agentSave: 'confirm' });
  const { screen, settle } = await mountLive(source);
  const tools = toolsOver({ w3: source });
  await tools.call('jinshu_save', { doc: 'w3', summary: 'Tidy the intro' });
  await tools.call('jinshu_edit', { doc: 'w3', base: 1, mode: 'suggest', ops: [{ op: 'edit', id: 'p1', find: 'First', replace: 'Opening', note: 'Stronger start' }] });
  await settle();
  assert.ok(screen.getByText('2 items need you'));
  assert.equal(screen.queryAll(n => n.tag === 'dialog' || n.props.role === 'dialog').length, 0);
  assert.ok(screen.getByText('Codex asks to save'));
  assert.ok(screen.getByText('Tidy the intro'));
  pressText(screen, 'Decline');
  await settle();
  assert.equal(source.getState().pendingAgentSave, undefined);
  assert.ok(screen.getByText('Codex suggests: Stronger start'));
  const before = source.getState().revision;
  source.review('accept');
  await settle();
  assert.ok(source.getState().revision > before);
  assert.equal(plainText(source.getState().doc.blocks[1].runs), 'Opening paragraph.');
  assert.ok(!hasText(screen, '1 item needs you'));
});

test('agent activity: a writing mark names the agent and Stop refuses its next edit', async () => {
  const source = createJinshuSource({ key: 'w3', defaultDoc: lessonDoc() });
  const { screen, settle } = await mountLive(source);
  const tools = toolsOver({ w3: source });
  await tools.call('jinshu_edit', { doc: 'w3', base: 1, ops: [{ op: 'edit', id: 'p3', find: 'Third', replace: 'More' }] });
  await settle();
  assert.ok(screen.getByText('Codex is writing…'));
  pressText(screen, 'Stop');
  await settle();
  const refused = await tools.call('jinshu_edit', { doc: 'w3', base: source.getState().revision, ops: [{ op: 'delete', id: 'p3' }] }, agentCall());
  assert.equal(refused.code, 'STOPPED');
  assert.ok(!hasText(screen, 'Codex is writing…'));
});

test('agent activity: a range read marks its first block without Stop; a stream shows its blocks with a Stop that aborts it', async () => {
  const source = createJinshuSource({ key: 'w3', defaultDoc: lessonDoc() });
  const { screen, settle } = await mountLive(source);
  await toolsOver({ w3: source }).call('jinshu_read', { doc: 'w3', range: { from: 'p2', to: 'p3' } });
  await settle();
  assert.ok(screen.getByText('Codex is reading…'));
  assert.ok(!hasText(screen, 'Stop'), 'a read has nothing to stop');
  const stream = source.agent({ kind: 'agent', id: 'helper/conv-2', label: 'Kimi' }).stream({ at: { after: 'p3' } });
  stream.push('<p>Streamed line.</p>');
  await settle();
  assert.ok(screen.getByText('Kimi is writing…'));
  assert.ok(screen.getByText('Streamed line.'));
  pressText(screen, 'Stop');
  await settle();
  assert.ok(!hasText(screen, 'Kimi is writing…'));
  assert.equal(source.getState().suggestions.length, 1, 'what the stream wrote waits as a suggestion');
});

test('approval queue: a large agent edit held by the guard says why, and a save conflict is settled in the bar', async () => {
  let calls = 0;
  const theirs = createDocument({ title: 'Week 3', blocks: [paragraph('Stored text.', { id: 'p1' })] });
  const source = createJinshuSource({
    key: 'w3',
    defaultDoc: lessonDoc(),
    save: async () => (++calls === 1 ? { status: 'conflict', remoteDoc: theirs, remoteVersion: 'v9' } : { status: 'saved', version: 'v10' }),
  });
  const { screen, settle } = await mountLive(source);
  const tools = toolsOver({ w3: source });
  await tools.call('jinshu_edit', { doc: 'w3', base: 1, ops: [{ op: 'delete', id: 'p1' }, { op: 'delete', id: 'p2' }, { op: 'delete', id: 'p3' }] });
  await settle();
  assert.ok(screen.getByText('Held as a suggestion: a large change'));
  source.review('reject');
  await settle();
  source.apply({ batchId: 'b1', origin: { kind: 'human', id: 'editor' }, base: source.getState().revision, ops: [{ op: 'edit', id: 'p1', find: 'First', replace: 'Mine' }] });
  await source.save();
  await settle();
  assert.ok(screen.getByText('The server has a newer version'));
  assert.equal(screen.queryAll(n => n.props.role === 'dialog').length, 0);
  const since = source.getState().revision;
  pressText(screen, 'Keep mine (overwrite)');
  await settle();
  await flush();
  assert.equal(source.getState().conflicts.length, 0);
  assert.ok(!hasText(screen, 'The server has a newer version'));
  const read = await tools.call('jinshu_read', { doc: 'w3', since });
  assert.deepEqual(read.data.reviews.map(r => [r.kind, r.resolution]), [['conflict', 'mine']]);
});

test('drag reorder: a block dropped by its grip lands there, as one undo step noted like the menu\'s move', async () => {
  const source = createJinshuSource({ key: 'w3', defaultDoc: lessonDoc() });
  const { screen, settle } = await mountLive(source);
  screen.press(byLabel(screen, 'Edit block p1'));
  await settle();
  // The active block's gutter carries its grip.
  assert.equal(byLabel(screen, 'Move block 2').props.reorderHandle, 1);
  const blocks = screen.getByTestId('w3-blocks');
  assert.equal(blocks.children.length, 4, 'the container holds the blocks alone');
  screen.reorder(blocks, 1, 3);
  await settle();
  assert.deepEqual(source.getState().doc.blocks.map(b => b.id), ['h', 'p2', 'p3', 'p1']);
  assert.ok(hasText(screen, 'Moved to place 4 of 4'), 'the move is announced');
  screen.reorder(screen.getByTestId('w3-blocks'), 2, 0);
  await settle();
  assert.deepEqual(source.getState().doc.blocks.map(b => b.id), ['p3', 'h', 'p2', 'p1']);
  source.undo();
  assert.deepEqual(source.getState().doc.blocks.map(b => b.id), ['h', 'p2', 'p3', 'p1'], 'one undo takes one drop');
  source.undo();
  assert.deepEqual(source.getState().doc.blocks.map(b => b.id), ['h', 'p1', 'p2', 'p3']);
  screen.press(byLabel(screen, 'History'));
  await settle();
  assert.ok(hasText(screen, 'Moved a block down'));
  assert.ok(hasText(screen, 'Moved a block up'));
});

test('drag reorder on a phone: a held block lifts, and the selected block\'s bar carries no grip', async () => {
  const doc = createDocument({ blocks: [paragraph('Intro', { id: 'p' }), fileBlock('./notes.pdf', 'notes.pdf', { id: 'f' }), paragraph('End', { id: 'e' })] });
  const source = createJinshuSource({ key: 'w3', defaultDoc: doc });
  const { screen, settle } = await mountLive(source, { pointer: 'coarse', sizeClass: 'compact' });
  assert.ok(screen.getByTestId('w3-blocks').props.onReorder, 'a held block lifts');
  screen.press(byLabel(screen, 'File: notes.pdf'));
  await settle();
  assert.equal(screen.queryAll(n => n.props.reorderHandle).length, 0);
  screen.reorder(screen.getByTestId('w3-blocks'), 1, 0);
  await settle();
  assert.deepEqual(source.getState().doc.blocks.map(b => b.id), ['f', 'p', 'e']);
});

test('readOnly locks editing: no toolbar, no drag, no dropped files, the document still shown', async () => {
  const draft = await renderExample('JinshuEditor/JinshuEditor', 'Draft', { env: desk });
  assert.equal(draft.queryAll(node => node.props.onReorder).length, 1);
  const { screen } = await mountLive(createJinshuSource({ key: 'w3', defaultDoc: lessonDoc() }), desk, 'readOnly');
  assert.equal(labeled(screen, 'Document toolbar').length, 0);
  assert.equal(screen.queryAll(node => node.props.onReorder || node.props.reorderHandle).length, 0);
  assert.equal(screen.queryAll(n => n.props.onDrop).length, 0);
  assert.ok(hasText(screen, 'Second paragraph.'));
  const { screen: phone } = await mountLive(createJinshuSource({ key: 'w3', defaultDoc: lessonDoc() }), { pointer: 'coarse', sizeClass: 'compact' }, 'readOnly');
  assert.equal(phone.queryAll(node => node.props.onReorder || node.props.reorderHandle).length, 0);
});

test('block menu: "Ask agent" hands the block ids to the app', async () => {
  const doc = createDocument({ blocks: [paragraph('Intro', { id: 'p' }), fileBlock('./notes.pdf', 'notes.pdf', { id: 'f' })] });
  const source = createJinshuSource({ key: 'w3', defaultDoc: doc });
  const { screen, asked, settle } = await mountLive(source, { pointer: 'coarse', sizeClass: 'compact' });
  screen.press(byLabel(screen, 'File: notes.pdf'));
  await settle();
  pressText(screen, 'More');
  await settle();
  pressText(screen, 'Ask agent');
  await settle();
  assert.deepEqual(asked, [{ ids: ['f'] }]);
});

test('history: editor notes are words in the reader\'s language, and the person is "you"', async () => {
  const source = createJinshuSource({ key: 'w3', defaultDoc: lessonDoc() });
  source.apply({ batchId: 'b1', origin: { kind: 'human', id: 'editor' }, base: 1, ops: [{ op: 'delete', id: 'p3', noteWord: { key: '@jinshu.note.delete' } }] });
  const { screen, settle } = await mountLive(source, { ...desk, ...zh.env });
  screen.press(byLabel(screen, '修改记录'));
  await settle();
  assert.ok(screen.getByText('删除块'));
  assert.ok(screen.getByText('你'));
});

test('table: the grid scrolls inside its frame, in the reader and in the editor', async () => {
  const doc = createDocument({ blocks: [table(['Package', 'Path', 'Role'], [['jinshu', '@liulidesign/jinshu/schema', 'types']], { id: 't' })] });
  const phone = await mountLive(createJinshuSource({ key: 'w3', defaultDoc: doc }), { pointer: 'coarse', sizeClass: 'compact' });
  assert.equal(phone.screen.getByTestId('w3-block-t-scroll').tag, 'scroll');
  const desktop = await mountLive(createJinshuSource({ key: 'w3', defaultDoc: doc }));
  assert.equal(desktop.screen.getByTestId('w3-table-editor-t-scroll').tag, 'scroll');
  assert.ok(hasLabel(desktop.screen, 'Edit cell 1-2'));
});

test('details: the editor draws the reader\'s chevron, and "starts open" is a block-menu choice', async () => {
  const doc = createDocument({ blocks: [details('Why limits', [paragraph('Because.', { id: 'dp' })], { id: 'd' })] });
  const source = createJinshuSource({ key: 'w3', defaultDoc: doc });
  const { screen, settle } = await mountLive(source);
  for (const text of ['▸', '▾', 'Starts open', 'Starts closed']) assert.ok(!hasText(screen, text), `no inline "${text}"`);
  const toggle = byLabel(screen, 'Show or hide the contents');
  assert.equal(toggle.tag, 'button');
  const row = screen.queryAll(n => String(n.props.elementId ?? n.props.id ?? '').endsWith('-r-d'))[0];
  screen.fire(row, 'onPointerEnter');
  await settle();
  screen.press(byLabel(screen, 'Block actions'));
  await settle();
  pressText(screen, 'Start open');
  await settle();
  screen.press(byLabel(screen, 'Block actions'));
  await settle();
  assert.ok(hasText(screen, 'Start closed'));
});

test('code: the preview and the open editor share the header and the line numbers', async () => {
  const doc = createDocument({ blocks: [codeBlock('const a = 1;\nconst b = 2;\nexport { a, b };', { language: 'ts', filename: 'limits.ts', id: 'c' })] });
  const { screen, settle } = await mountLive(createJinshuSource({ key: 'w3', defaultDoc: doc }));
  const numbers = () => screen.getByTestId('w3-block-c-numbers');
  assert.ok(hasText(screen, 'limits.ts · ts'));
  assert.equal(numbers().text ?? numbers().props.text, '1\n2\n3');
  pressText(screen, 'Edit');
  await settle();
  assert.ok(hasLabel(screen, 'Code'), 'the code field is open');
  assert.equal(numbers().text ?? numbers().props.text, '1\n2\n3');
});

test('table: an active cell offers Add row and Add column above the table', async () => {
  const doc = createDocument({ blocks: [table(['A'], [['1']], { id: 't' })] });
  const source = createJinshuSource({ key: 'w3', defaultDoc: doc });
  const { screen, settle } = await mountLive(source);
  assert.ok(!hasText(screen, 'Add row'), 'no toolbar on an idle table');
  screen.press(byLabel(screen, 'Edit cell 1-1'));
  await settle();
  pressText(screen, 'Add column');
  await settle();
  pressText(screen, 'Add row');
  await settle();
  const t = source.getState().doc.blocks[0];
  assert.equal(t.rows[0].cells.length, 2);
  assert.equal(t.rows.length, 3);
});

test('suggestion card: a marks-only change shows its new formatting, not the paragraph struck and retyped', async () => {
  const source = createJinshuSource({ key: 'w3', defaultDoc: lessonDoc() });
  const { screen, settle } = await mountLive(source);
  const tools = toolsOver({ w3: source });
  await tools.call('jinshu_edit', { doc: 'w3', base: 1, mode: 'suggest', ops: [{ op: 'edit', id: 'p1', find: 'First', replace: '<b>First</b>', note: 'Bold' }] });
  await settle();
  const sug = source.getState().suggestions[0];
  if (sug.kind === 'range') {
    assert.ok(hasText(screen, 'Formatting only'));
  } else {
    // A block suggestion keeps its op diff; the case this guards is the range form.
    assert.ok(hasText(screen, 'First'));
  }
  assert.ok(!hasText(screen, 'First paragraph.First paragraph.'));
});

test('paste: paragraphs or Markdown become blocks in one undo step; a soft line break stays text', async () => {
  const source = createJinshuSource({ key: 'w3', defaultDoc: lessonDoc() });
  const { screen, settle } = await mountLive(source);
  screen.press(byLabel(screen, 'Edit block p1'));
  await settle();
  const pasted = screen.paste(byLabel(screen, 'Edit paragraph'), { text: 'Intro\n\n- one\n- two', selection: { start: 0, end: 'First paragraph.'.length } });
  assert.equal(pasted.prevented, true);
  await settle();
  const blocks = source.getState().doc.blocks;
  assert.deepEqual(blocks.map(b => b.type), ['heading', 'paragraph', 'list', 'paragraph', 'paragraph']);
  assert.equal(blocks[1].id, 'p1', 'the edited block keeps its id');
  assert.equal(plainText(blocks[1].runs), 'Intro');
  source.undo();
  assert.equal(plainText(source.getState().doc.blocks[1].runs), 'First paragraph.');
  assert.equal(source.getState().doc.blocks.length, 4);

  screen.press(byLabel(screen, 'Edit block p2'));
  await settle();
  assert.equal(screen.paste(byLabel(screen, 'Edit paragraph'), { text: 'line one\nline two' }).prevented, false, 'the field takes it as text');
  await settle();
  assert.equal(source.getState().doc.blocks.length, 4);
});

const pastedPage = `<html><head><meta charset="utf-8"><style>h2 { color: red }</style></head><body><!--StartFragment-->
<h2 style="margin:0">Limits</h2><p>A <b>limit</b> <a href="https://example.com/l">explained</a><script>alert(1)</script></p>
<ul><li>one</li><li>two</li></ul><!--EndFragment--></body></html>`;

test('paste HTML: blocks split the paragraph at the caret and go in between, in one undo step', async () => {
  const source = createJinshuSource({ key: 'w3', defaultDoc: lessonDoc() });
  const { screen, settle } = await mountLive(source);
  screen.press(byLabel(screen, 'Edit block p1'));
  await settle();
  const at = 'First '.length;
  const res = screen.paste(byLabel(screen, 'Edit paragraph'), { text: 'Limits\nA limit explained\none\ntwo', html: pastedPage, selection: { start: at, end: at } });
  assert.equal(res.prevented, true);
  await settle();
  const blocks = source.getState().doc.blocks;
  assert.deepEqual(blocks.map(b => b.type), ['heading', 'paragraph', 'heading', 'paragraph', 'list', 'paragraph', 'paragraph', 'paragraph']);
  assert.equal(blocks[1].id, 'p1');
  assert.equal(plainText(blocks[1].runs), 'First ');
  assert.equal(blocks[2].level, 2);
  assert.equal(plainText(blocks[2].runs), 'Limits');
  assert.deepEqual(blocks[3].runs, [{ text: 'A ' }, { text: 'limit', bold: true }, { text: ' ' }, { text: 'explained', link: 'https://example.com/l' }]);
  assert.deepEqual(blocks[4].items.map(i => plainText(i.runs)), ['one', 'two']);
  assert.equal(plainText(blocks[5].runs), 'paragraph.', 'the text after the caret follows the pasted blocks');
  assert.ok(!JSON.stringify(blocks).includes('alert'), 'no script text');
  assert.ok(hasLabel(screen, 'Edit paragraph'), 'the caret stays in the text after the paste');
  source.undo();
  assert.deepEqual(source.getState().doc.blocks.map(b => b.id), ['h', 'p1', 'p2', 'p3']);
  assert.equal(plainText(source.getState().doc.blocks[1].runs), 'First paragraph.');
});

test('paste HTML: one paragraph goes in at the caret with its marks; an unsafe link keeps only its words', async () => {
  const source = createJinshuSource({ key: 'w3', defaultDoc: lessonDoc() });
  const { screen, settle } = await mountLive(source);
  screen.press(byLabel(screen, 'Edit block p2'));
  await settle();
  const at = 'Second '.length;
  const html = '<meta charset="utf-8"><b style="font-weight:normal" id="docs-internal-guid-1"><span style="font-weight:700">bold</span> <a href="javascript:alert(1)">and</a> <em>new</em> </b>';
  assert.equal(screen.paste(byLabel(screen, 'Edit paragraph'), { text: 'bold and new ', html, selection: { start: at, end: at } }).prevented, true);
  await settle();
  const blocks = source.getState().doc.blocks;
  assert.equal(blocks.length, 4, 'no new block');
  assert.deepEqual(blocks[2].runs, [{ text: 'Second ' }, { text: 'bold', bold: true }, { text: ' and ' }, { text: 'new', italic: true }, { text: 'paragraph.' }]);
  assert.equal(byLabel(screen, 'Edit paragraph').props.inputValue, 'Second **bold** and *new*paragraph.');
});

test('paste HTML that adds nothing to its text goes in as typed shorthand', async () => {
  const source = createJinshuSource({ key: 'w3', defaultDoc: lessonDoc() });
  const { screen, settle } = await mountLive(source);
  screen.press(byLabel(screen, 'Edit block p3'));
  await settle();
  const res = screen.paste(byLabel(screen, 'Edit paragraph'), { text: ' **more**', html: '<span> **more**</span>' });
  assert.equal(res.prevented, false);
  await settle();
  assert.equal(byLabel(screen, 'Edit paragraph').props.inputValue, 'Third. **more**');
});

test('markdown document: the menus and property editors offer only what Markdown holds', async () => {
  const doc = createDocument({ blocks: [paragraph('Intro', { id: 'p' }), callout('info', [paragraph('Note', { id: 'cp' })], { id: 'c' })] });
  const source = createJinshuSource({ key: 'w3', defaultDoc: doc, format: 'markdown', media: { pick: async () => null } });
  const { screen, settle } = await mountLive(source);
  screen.press(byLabel(screen, 'Edit block p'));
  await settle();
  screen.selectText(byLabel(screen, 'Edit paragraph'), 0, 5);
  await settle();
  assert.ok(hasLabel(screen, 'Bold'));
  for (const label of ['Underline', 'Highlight', 'Superscript', 'Subscript']) assert.ok(!hasLabel(screen, label), label);
  screen.type(byLabel(screen, 'Edit paragraph'), '/');
  await settle();
  for (const text of ['Image', 'Table', 'Callout']) assert.ok(hasText(screen, text), text);
  for (const text of ['Video', 'Audio', 'File', 'Toggle', 'Columns']) assert.ok(!hasText(screen, text), text);
  screen.press(byLabel(screen, 'Edit callout c'));
  await settle();
  assert.ok(!hasLabel(screen, 'Callout title'));
});

test('source mode: the document as Markdown, applied back as one batch of only the changed blocks', async () => {
  const source = createJinshuSource({ key: 'w3', defaultDoc: lessonDoc() });
  const { screen, settle } = await mountLive(source, desk, SOURCE_TOOL);
  screen.press(byLabel(screen, 'Edit as Markdown'));
  await settle();
  const field = () => byLabel(screen, 'Markdown source');
  const text = field().props.inputValue;
  assert.match(text, /^# Week 3\n/);
  screen.type(field(), text.replace('Second paragraph.', 'Second, rewritten.').replace('# Week 3', '# Week 4'));
  await settle();
  screen.press(byLabel(screen, 'Back to blocks'));
  await settle();
  const state = source.getState();
  assert.equal(state.doc.title, 'Week 4');
  assert.deepEqual(state.doc.blocks.map(b => b.id), ['h', 'p1', 'p2', 'p3']);
  assert.equal(plainText(state.doc.blocks[2].runs), 'Second, rewritten.');
  assert.equal(state.history.length, 1, 'one batch');
  assert.ok(!hasLabel(screen, 'Markdown source'), 'back to blocks');
  source.undo();
  assert.equal(source.getState().doc.title, 'Week 3');
});

test('source mode: an agent change meanwhile refuses the text and keeps it', async () => {
  const source = createJinshuSource({ key: 'w3', defaultDoc: lessonDoc() });
  const { screen, settle } = await mountLive(source, desk, SOURCE_TOOL);
  screen.press(byLabel(screen, 'Edit as Markdown'));
  await settle();
  await toolsOver({ w3: source }).call('jinshu_edit', { doc: 'w3', base: source.getState().revision, ops: [{ op: 'edit', id: 'p2', find: 'Second', replace: 'Agent' }] });
  await settle();
  const field = byLabel(screen, 'Markdown source');
  const mine = field.props.inputValue.replace('Second paragraph.', 'Mine.');
  screen.type(field, mine);
  await settle();
  screen.press(byLabel(screen, 'Back to blocks'));
  await settle();
  assert.equal(plainText(source.getState().doc.blocks[2].runs), 'Agent paragraph.');
  assert.ok(hasText(screen, 'Someone changed these blocks while you edited the text. Your text is kept.'));
  const kept = byLabel(screen, 'Markdown source');
  assert.equal(kept.props.inputValue, mine);
});

test('source mode: a document Markdown cannot hold offers it disabled, with the reason', async () => {
  const doc = createDocument({ blocks: [paragraph('Intro', { id: 'p' }), video('https://cdn.example/v.mp4', { id: 'v' })] });
  const { screen } = await mountLive(createJinshuSource({ key: 'w3', defaultDoc: doc }), desk, SOURCE_TOOL);
  const toggle = byLabel(screen, 'Edit as Markdown');
  // A Liuli Button disabled with a reason stays in the Tab order: aria-disabled, and no press.
  assert.equal(toggle.props.ariaDisabled, 1);
  assert.equal(toggle.props.onClick, undefined);
  assert.ok(toggle.props.ariaDescribedBy, 'the reason is its description');
});

test('input rules at line start: ordered from a number, checked task, alert callout, math, and a pipe row table', async () => {
  const source = createJinshuSource({ key: 'w3', defaultDoc: lessonDoc() });
  const { screen, settle } = await mountLive(source);
  const typeInto = async (id, text) => {
    screen.press(byLabel(screen, `Edit block ${id}`));
    await settle();
    screen.type(byLabel(screen, 'Edit paragraph'), text);
    await settle();
  };
  await typeInto('p1', '3) Third');
  let b = source.getState().doc.blocks[1];
  assert.equal(b.style, 'ordered');
  assert.equal(b.start, 3);
  await typeInto('p2', '- [x] Done');
  b = source.getState().doc.blocks[2];
  assert.equal(b.style, 'task');
  assert.equal(b.items[0].checked, true);
  await typeInto('p3', '> ');
  for (const step of ['> [', '> [!WARN', '> [!WARNING]']) {
    screen.type(byLabel(screen, 'Edit paragraph'), step);
    await settle();
    assert.equal(source.getState().doc.blocks[3].type, 'paragraph', `"${step}" could still become an alert`);
  }
  screen.type(byLabel(screen, 'Edit paragraph'), '> [!WARNING] Careful');
  await settle();
  b = source.getState().doc.blocks[3];
  assert.equal(b.type, 'callout');
  assert.equal(b.tone, 'warning');
  screen.press(byLabel(screen, 'Edit block h'));
  await settle();
  // A new empty paragraph for the last two rules.
  source.apply({ batchId: 'n', origin: { kind: 'human', id: 'editor' }, base: source.getState().revision, ops: [{ op: 'insert', at: { end: 'doc' }, blocks: [paragraph('', { id: 'm' }), paragraph('', { id: 't' })] }] });
  await settle();
  await typeInto('m', '$$');
  assert.equal(source.getState().doc.blocks[4].type, 'math');
  screen.press(byLabel(screen, 'Edit block t'));
  await settle();
  screen.type(byLabel(screen, 'Edit paragraph'), '| Week | Topic |');
  await settle();
  screen.key(byLabel(screen, 'Edit paragraph'), 'Enter');
  await settle();
  const grid = source.getState().doc.blocks[5];
  assert.equal(grid.type, 'table');
  assert.equal(grid.rows.length, 2);
  assert.equal(plainText(grid.rows[0].cells[1].runs), 'Topic');
});

test('lists: Enter continues a list; on an empty item it ends the list in one step', async () => {
  const doc = createDocument({ blocks: [list('bullet', [listItem('One', { id: 'a' }), listItem('', { id: 'b' }), listItem('Three', { id: 'c' })], { id: 'l' })] });
  const source = createJinshuSource({ key: 'w3', defaultDoc: doc });
  const { screen, settle } = await mountLive(source);
  screen.press(byLabel(screen, 'Edit item 2'));
  await settle();
  screen.key(byLabel(screen, 'Edit item 2'), 'Enter');
  await settle();
  const blocks = source.getState().doc.blocks;
  assert.deepEqual(blocks.map(x => x.type), ['list', 'paragraph', 'list']);
  assert.equal(blocks[0].id, 'l');
  assert.deepEqual(blocks[0].items.map(i => i.id), ['a']);
  assert.deepEqual(blocks[2].items.map(i => i.id), ['c']);
  assert.equal(source.getState().history.length, 1);
});

test('line-start rules typed key by key: the caret follows into the new block with no starter text', async () => {
  const doc = createDocument({ blocks: [paragraph('', { id: 'a' }), paragraph('', { id: 'b' }), paragraph('', { id: 'c' }), paragraph('', { id: 'd' })] });
  const source = createJinshuSource({ key: 'w3', defaultDoc: doc, format: 'markdown' });
  const { screen, settle } = await mountLive(source);
  // Each key goes to whichever field is open, appended to what it holds, as a keyboard types.
  const typeKeys = async (_field, text) => {
    for (const ch of text) {
      const fields = screen.queryAll(n => n.tag === 'input' || n.tag === 'textarea');
      assert.equal(fields.length, 1, `one open field before "${ch}"`);
      screen.type(fields[0], `${fields[0].props.inputValue ?? ''}${ch}`);
      await settle();
    }
  };

  screen.press(byLabel(screen, 'Edit block a'));
  await settle();
  await typeKeys('Edit paragraph', '- [x] ');
  let list = source.getState().doc.blocks[0];
  assert.equal(list.type, 'list');
  assert.equal(list.style, 'task', 'the box after "- " makes it a task list');
  assert.equal(list.items[0].checked, true);
  assert.deepEqual(list.items[0].runs, [], 'no starter text in the item');
  await typeKeys('Edit item 1', 'Tripod');
  screen.key(byLabel(screen, 'Edit item 1'), 'Enter');
  await settle();
  list = source.getState().doc.blocks[0];
  assert.equal(plainText(list.items[0].runs), 'Tripod');
  assert.ok(hasLabel(screen, 'Edit item 2'), 'Enter opened the next item');
  screen.key(byLabel(screen, 'Edit item 2'), 'Enter');
  await settle();
  assert.ok(hasLabel(screen, 'Edit paragraph'), 'Enter on the empty item leaves the list into a paragraph');

  screen.press(byLabel(screen, 'Edit block b'));
  await settle();
  await typeKeys('Edit paragraph', '> x');
  const quote = source.getState().doc.blocks.find(blk => blk.id === 'b');
  assert.equal(quote.type, 'quote');
  assert.equal(byLabel(screen, 'Quote text').props.inputValue, 'x', 'the quote opens holding what was typed');
  screen.blur(byLabel(screen, 'Quote text'));
  await settle();

  screen.press(byLabel(screen, 'Edit block c'));
  await settle();
  await typeKeys('Edit paragraph', '```py');
  assert.equal(source.getState().doc.blocks.find(blk => blk.id === 'c').type, 'paragraph', 'a fence waits for Enter');
  screen.key(byLabel(screen, 'Edit paragraph'), 'Enter');
  await settle();
  const code = source.getState().doc.blocks.find(blk => blk.id === 'c');
  assert.equal(code.type, 'code');
  assert.equal(code.language, 'py');
});

test('auto-save: text typed in an open paragraph saves after a pause, and the field stays open', async () => {
  const saves = [];
  const doc = createDocument({ blocks: [paragraph('Intro', { id: 'p' })] });
  const source = createJinshuSource({
    key: 'w3',
    defaultDoc: doc,
    format: 'markdown',
    saveMode: 'auto',
    save: async ({ doc: next, text }) => {
      saves.push(text);
      return { status: 'saved', version: `v${saves.length + 1}` };
    },
  });
  const { screen, settle } = await mountLive(source);
  assert.ok(!hasLabel(screen, 'Save'), 'an auto-saving document has no Save button');
  screen.press(byLabel(screen, 'Edit block p'));
  await settle();
  screen.type(byLabel(screen, 'Edit paragraph'), 'Intro, longer');
  await settle();
  assert.ok(hasText(screen, 'Saving…'), 'typed text counts as a change at once');
  assert.ok(!hasLabel(screen, 'Save'));
  await new Promise(resolve => setTimeout(resolve, 1700));
  await settle();
  assert.deepEqual(saves, ['Intro, longer\n']);
  assert.ok(hasLabel(screen, 'Edit paragraph'), 'still typing in the same field');
  assert.ok(hasText(screen, 'Saved'));
});

test('auto-save: closing the editor saves what is typed at once, without the pause', async () => {
  const saves = [];
  const doc = createDocument({ blocks: [paragraph('Intro', { id: 'p' })] });
  const source = createJinshuSource({
    key: 'w3',
    defaultDoc: doc,
    format: 'markdown',
    saveMode: 'auto',
    save: async ({ doc: next, text }) => (saves.push(text), { status: 'saved', version: `v${saves.length + 1}` }),
  });
  const screen = await renderPage(
    linked => `import { useLocal, useView } from '@lingxia/view';
import { JinshuEditor } from ${JSON.stringify(`${linked}/src/JinshuEditor/JinshuEditor`)};
export function render() {
  const { actions } = useView();
  const open = useLocal(true);
  return (
    <page>
      <button aria-label="Close editor" onClick={() => open.set(false)}><text>Close</text></button>
      {open.value && actions?.syncDoc ? <JinshuEditor channel={actions.syncDoc} docKey="w3" confirmLeave={false} /> : <view />}
    </page>
  );
}
`,
    { env: desk, channels: { syncDoc: (params, channel) => source.serve(params, channel) } },
  );
  await screen.settle();
  screen.press(byLabel(screen, 'Edit block p'));
  await screen.settle();
  screen.type(byLabel(screen, 'Edit paragraph'), 'Intro, then closed');
  await screen.settle();
  screen.press(byLabel(screen, 'Close editor'));
  await screen.settle();
  await flush();
  assert.deepEqual(saves, ['Intro, then closed\n']);
  assert.equal(source.getState().saveStatus, 'saved');
});

test('typewriter: the caret\'s line is brought to the middle of the scroll as it moves to another line', async () => {
  const doc = createDocument({ blocks: [paragraph('Intro', { id: 'p' }), paragraph('Next', { id: 'q' })] });
  const source = createJinshuSource({ key: 'w3', defaultDoc: doc });
  const { screen, settle } = await mountLive(source, desk, 'typewriterMode');
  const reveals = () => JSON.parse(screen.host.__lingxiaTakeReveals());
  const marker = () => screen.queryAll(n => /-caret-line$/.test(n.props.elementId ?? ''))[0];
  screen.press(byLabel(screen, 'Edit block p'));
  await settle();
  reveals();
  const field = () => byLabel(screen, 'Edit paragraph');
  screen.layout(field().parent, { width: 600, height: 90 });
  screen.selectText(field(), 3, 3, { line: 1, lineCount: 3 });
  await settle();
  const [asked] = reveals();
  assert.equal(asked.block, 'start');
  assert.equal(asked.id, marker().props.elementId);
  // The 900-point page: a box that tall, its middle on the second of three 30-point lines.
  assert.equal(marker().props.height, 900);
  assert.equal(marker().props.insetTop, 45 - 450);
  screen.selectText(field(), 4, 4, { line: 1, lineCount: 3 });
  await settle();
  assert.deepEqual(reveals(), [], 'the same line asks nothing');
  screen.selectText(field(), 9, 9, { line: 2, lineCount: 3 });
  await settle();
  assert.equal(reveals().length, 1);
  assert.equal(marker().props.insetTop, 75 - 450);

  const plain = await mountLive(createJinshuSource({ key: 'w3', defaultDoc: doc }));
  plain.screen.press(byLabel(plain.screen, 'Edit block p'));
  await plain.settle();
  plain.screen.selectText(byLabel(plain.screen, 'Edit paragraph'), 3, 3, { line: 1, lineCount: 3 });
  await plain.settle();
  assert.deepEqual(JSON.parse(plain.screen.host.__lingxiaTakeReveals()), [], 'off by default');
});

test('focus mode: while a block is edited the others are dimmed; at rest none is', async () => {
  const doc = createDocument({ blocks: [paragraph('Intro', { id: 'p' }), paragraph('Next', { id: 'q' }), list('bullet', [listItem('One', { id: 'i1' })], { id: 'l' })] });
  const dimmed = screen => screen.queryAll(n => /^jinshu-.*-r-/.test(n.props.elementId ?? '') && n.props.opacity !== undefined && n.props.opacity < 1).map(n => n.props.elementId.replace(/^.*-r-/, ''));
  const { screen, settle } = await mountLive(createJinshuSource({ key: 'w3', defaultDoc: doc }), desk, 'focusMode');
  assert.deepEqual(dimmed(screen), []);
  screen.press(byLabel(screen, 'Edit block q'));
  await settle();
  assert.deepEqual(dimmed(screen), ['p', 'l']);
  const plain = await mountLive(createJinshuSource({ key: 'w3', defaultDoc: doc }));
  plain.screen.press(byLabel(plain.screen, 'Edit block q'));
  await plain.settle();
  assert.deepEqual(dimmed(plain.screen), [], 'off by default');
});

test('word count: CJK by character, other text by word, beside the save state, when asked for', async () => {
  const doc = createDocument({ blocks: [paragraph('Hello brave world', { id: 'p' }), paragraph('锦书很好', { id: 'q' })] });
  const { screen } = await mountLive(createJinshuSource({ key: 'w3', defaultDoc: doc }), desk, "tools={['word-count']}");
  assert.ok(hasText(screen, '7 words'));
  assert.equal(labeled(screen, 'Find and replace').length, 0, 'only the tools named');
});

test('tools: find and history by default; source mode only for a Markdown document', async () => {
  const { screen: json } = await mountLive(createJinshuSource({ key: 'w3', defaultDoc: lessonDoc() }));
  assert.equal(labeled(json, 'Edit as Markdown').length, 0);
  assert.equal(hasText(json, 'words'), false);
  assert.ok(labeled(json, 'History').length > 0);
  const { screen: md } = await mountLive(createJinshuSource({ key: 'w3', format: 'markdown', defaultText: '# A\n\nB.\n' }));
  assert.ok(labeled(md, 'Edit as Markdown').length > 0);
});

test('source mode: a Markdown document shows its file as written, and an edit keeps the untouched bytes', async () => {
  const md = '---\ntags: [a]\n---\n\n# Notes\n\nA soft\nwrapped line.\n\n| A | B |\n|:--|--:|\n| 1 | 2 |\n\nLast.\n';
  const files = [];
  const source = createJinshuSource({ key: 'w3', format: 'markdown', defaultText: md, save: async ({ text }) => (files.push(text), { status: 'saved', version: 'v2' }) });
  const { screen, settle } = await mountLive(source);
  screen.press(byLabel(screen, 'Edit as Markdown'));
  await settle();
  const field = byLabel(screen, 'Markdown source');
  assert.equal(field.props.inputValue, md);
  screen.type(field, md.replace('Last.', 'End.'));
  await settle();
  screen.press(byLabel(screen, 'Back to blocks'));
  await settle();
  await source.save();
  assert.equal(files[0], md.replace('Last.', 'End.'));
});

test('table: columns size to their content, the same in the reader and the editor, and never below their widest word', async () => {
  const doc = createDocument({
    blocks: [
      table(
        ['时间', '光圈', '快门', 'ISO', '备注'],
        [
          ['17:02', 'f/8', '1/250', '100', '逆光，云边发亮'],
          ['17:31', 'f/2', '1/60', '800', '余晖，偏暖，人物轮廓更柔和'],
        ],
        { id: 't' },
      ),
    ],
  });
  for (const env of [{ pointer: 'coarse', sizeClass: 'compact' }, undefined]) {
    const { screen } = await mountLive(createJinshuSource({ key: 'w3', defaultDoc: doc }), env);
    const cells = screen.queryAll(n => n.props.grow !== undefined && n.props.minWidthCh !== undefined);
    const header = cells.slice(0, 5);
    const grows = header.map(c => c.props.grow);
    assert.ok(grows[4] > 3 * grows[0], `the notes column takes the room its text needs: ${grows}`);
    assert.ok(grows[3] <= grows[0], 'a short column stays short');
    for (let col = 0; col < 5; col++) assert.ok(cells.filter((_, i) => i % 5 === col).every(c => c.props.grow === grows[col]), 'every row splits the same way');
    const grid = screen.queryAll(n => n.props.widthPercent === 100 && n.props.minWidthCh !== undefined)[0];
    assert.equal(grid.props.minWidthCh, header.reduce((sum, c) => sum + c.props.minWidthCh, 0), 'it scrolls only below every column\'s minimum');
    assert.ok(grid.props.minWidthCh <= 60, 'five short columns fit a reading measure');
  }
});

test('loading: before the first snapshot the reader and the editor show a skeleton, and "unavailable" only when the channel fails', async () => {
  for (const [name, own] of [['JinshuView', ''], ['JinshuEditor', ' confirmLeave={false}']]) {
    const component = `${name}/${name}`;
    const mount = channel => renderPage(
      linked => `import { useView } from '@lingxia/view';
import { ${name} } from ${JSON.stringify(`${linked}/src/${component}`)};
function Doc() {
  const { actions } = useView();
  if (!actions?.syncDoc) return <view />;
  return <${name} channel={actions.syncDoc} docKey="w3"${own} />;
}
export function render() { return <page><Doc /></page>; }
`,
      { env: desk, channels: { syncDoc: (_params, served) => channel(served) } },
    );
    const waiting = await mount(() => {});
    await waiting.settle();
    assert.ok(!hasText(waiting, "This document isn't available"), `${name}: loading is not "unavailable"`);
    assert.equal(waiting.queryAll(n => n.props.ariaLabel === 'Loading document…').length, 1, `${name}: the skeleton says it is loading`);
    const failed = await mount(channel => void setTimeout(() => channel.close({ code: 'E_NOT_FOUND', message: 'no such document' }), 0));
    await failed.settle();
    assert.ok(hasText(failed, "This document isn't available"), `${name}: a failed channel says so`);
  }
});

test('toolbar inserts: the wide bottom pill offers quick inserts and `+`; an empty line becomes the block, an open block saves and closes first', async () => {
  const doc = createDocument({ blocks: [heading(2, 'Notes', { id: 'h' }), paragraph('Intro', { id: 'p' }), paragraph('', { id: 'e' })] });
  const source = createJinshuSource({ key: 'w3', defaultDoc: doc });
  const { screen, settle } = await mountLive(source);
  screen.press(byLabel(screen, 'Edit block e'));
  await settle();
  screen.press(screen.getByTestId('w3-toolbar-add'));
  await settle();
  pressText(screen, 'Quote');
  await settle();
  assert.equal(source.getState().doc.blocks[2].type, 'quote', 'the empty line became the quote');
  screen.type(byLabel(screen, 'Quote text'), 'Said');
  await settle();
  screen.press(byLabel(screen, 'Insert Table'));
  await settle();
  screen.press(byLabel(screen, 'Insert a table, 3 by 3'));
  await settle();
  const blocks = source.getState().doc.blocks;
  assert.deepEqual(blocks.map(b => b.type), ['heading', 'paragraph', 'quote', 'table']);
  assert.equal(plainText(blocks[2].blocks[0].runs), 'Said', 'the open quote saved, with no starter text');
  assert.ok(!hasLabel(screen, 'Quote text'), 'and closed, so the next field takes focus');

  const phone = await mountLive(createJinshuSource({ key: 'w3', defaultDoc: doc }), { sizeClass: 'compact', pointer: 'coarse', viewport: { width: 390, height: 844 } });
  assert.ok(!hasLabel(phone.screen, 'Insert Table'), 'a phone keeps the idle bottom bar short');
  assert.ok(hasLabel(phone.screen, 'Insert'));
});

test('auto-save: text typed in an open quote saves after a pause, and the quote stays open', async () => {
  const saves = [];
  const doc = createDocument({ blocks: [quote([paragraph('Said')], { id: 'q' })] });
  const source = createJinshuSource({
    key: 'w3',
    defaultDoc: doc,
    format: 'markdown',
    saveMode: 'auto',
    save: async ({ text }) => (saves.push(text), { status: 'saved', version: `v${saves.length + 1}` }),
  });
  const { screen, settle } = await mountLive(source);
  screen.press(byLabel(screen, 'Edit quote q'));
  await settle();
  screen.type(byLabel(screen, 'Quote text'), 'Said twice');
  await settle();
  await new Promise(resolve => setTimeout(resolve, 1700));
  await settle();
  assert.deepEqual(saves, ['> Said twice\n']);
  assert.ok(hasLabel(screen, 'Quote text'), 'still typing in the quote');
});

test('toolbars: every button that shows only an icon names itself in a hint', async () => {
  const doc = createDocument({ blocks: [paragraph('Intro', { id: 'p' }), table(['A', 'B'], [['1', '2']], { id: 't' })] });
  const { screen, settle } = await mountLive(createJinshuSource({ key: 'w3', defaultDoc: doc }));
  screen.press(byLabel(screen, 'Edit block p'));
  await settle();
  const inToolbar = node => {
    for (let at = node.parent; at; at = at.parent) if (at.props.role === 'toolbar' || at.props.ariaRole === 'toolbar') return true;
    return false;
  };
  const hasWords = node => (node.children ?? []).some(child => child.tag === 'text' && /\S/.test(child.props.text ?? child.text ?? ''));
  const iconOnly = screen.queryAll(node => node.tag === 'button' && inToolbar(node) && labelOf(node) && !hasWords(node));
  assert.ok(iconOnly.length >= 12, `the bottom pill holds its icon buttons (found ${iconOnly.length})`);
  const bare = iconOnly.filter(node => !node.props.interestFor).map(labelOf);
  assert.deepEqual(bare, [], 'each shows its name while a pointer rests on it');
  for (const label of ['Undo', 'Insert Table', 'Insert', 'Bold', 'Highlight', 'Link', 'Equation']) assert.ok(byLabel(screen, label).props.interestFor, label);
});

test('toolbar inserts with no block open land below the block last worked in, not at the end', async () => {
  const doc = createDocument({ blocks: [heading(2, 'Notes', { id: 'h' }), paragraph('Intro', { id: 'p' }), paragraph('Last', { id: 'z' })] });
  const source = createJinshuSource({ key: 'w3', defaultDoc: doc });
  const { screen, settle } = await mountLive(source);
  screen.press(byLabel(screen, 'Edit block h'));
  await settle();
  screen.key(byLabel(screen, 'Edit heading'), 'Escape');
  await settle();
  assert.ok(!hasLabel(screen, 'Edit heading'), 'nothing is open');
  screen.press(byLabel(screen, 'Insert Table'));
  await settle();
  screen.press(byLabel(screen, 'Insert a table, 3 by 3'));
  await settle();
  assert.deepEqual(source.getState().doc.blocks.map(b => b.type), ['heading', 'table', 'paragraph', 'paragraph']);
});

test('a block only started (a quote, list or code block closed with nothing in it) goes; one with text stays', async () => {
  const doc = createDocument({ blocks: [paragraph('Intro', { id: 'p' })] });
  const source = createJinshuSource({ key: 'w3', defaultDoc: doc });
  const { screen, settle } = await mountLive(source);
  for (const [kind, field] of [['Quote', 'Quote text'], ['Bulleted list', 'Edit item 1']]) {
    screen.press(byLabel(screen, 'Edit block p'));
    await settle();
    screen.press(screen.getByTestId('w3-toolbar-add'));
    await settle();
    pressText(screen, kind);
    await settle();
    assert.equal(source.getState().doc.blocks.length, 2, `${kind} made a block`);
    screen.blur(byLabel(screen, field));
    await settle();
    assert.deepEqual(source.getState().doc.blocks.map(b => b.id), ['p'], `${kind}: left empty, it went`);
  }
  screen.press(byLabel(screen, 'Edit block p'));
  await settle();
  screen.press(screen.getByTestId('w3-toolbar-add'));
  await settle();
  pressText(screen, 'Quote');
  await settle();
  screen.type(byLabel(screen, 'Quote text'), 'Kept');
  screen.key(byLabel(screen, 'Quote text'), 'Escape');
  await settle();
  assert.deepEqual(source.getState().doc.blocks.map(b => b.type), ['paragraph', 'quote']);
});

test('format buttons in the bottom pill act on the selected words, keep them selected, show which marks are on, and come off again', async () => {
  const doc = createDocument({ blocks: [paragraph('Jinshu stores documents as JSON', { id: 'p' })] });
  const source = createJinshuSource({ key: 'w3', defaultDoc: doc });
  const { screen, settle } = await mountLive(source);
  assert.equal(byLabel(screen, 'Bold').props.enabled, 0, 'marks stay disabled until a text block is edited');
  screen.press(byLabel(screen, 'Edit block p'));
  await settle();
  const field = () => byLabel(screen, 'Edit paragraph');
  screen.selectText(field(), 14, 23);
  await settle();
  assert.equal(byLabel(screen, 'Bold').props.keepFocus, 1, 'a press keeps the selection in the text');
  screen.press(byLabel(screen, 'Bold'));
  await settle();
  assert.equal(field().props.inputValue, 'Jinshu stores **documents** as JSON');
  assert.deepEqual(Array.from(field().props.selectionRequest).slice(1), [16, 25, 1], 'the same words stay selected, in the field\'s one undo step');
  assert.equal(byLabel(screen, 'Bold').props.ariaPressed, 1);
  assert.equal(byLabel(screen, 'Italic').props.ariaPressed, 0);
  assert.deepEqual(source.getState().doc.blocks[0].runs.map(r => r.text), ['Jinshu stores ', 'documents', ' as JSON']);
  screen.press(byLabel(screen, 'Bold'));
  await settle();
  assert.equal(field().props.inputValue, 'Jinshu stores documents as JSON');
  assert.equal(byLabel(screen, 'Bold').props.ariaPressed, 0);
});

test('Mod+B is one undo step of the open field: the page edits its text in place, so Mod+Z there restores text and selection', async () => {
  const doc = createDocument({ blocks: [paragraph('make this bold', { id: 'p' })] });
  const source = createJinshuSource({ key: 'w3', defaultDoc: doc });
  const { screen, settle } = await mountLive(source);
  screen.press(byLabel(screen, 'Edit block p'));
  await settle();
  const field = () => byLabel(screen, 'Edit paragraph');
  screen.selectText(field(), 10, 14);
  screen.key(field(), 'Mod+B');
  await settle();
  assert.equal(field().props.inputValue, 'make this **bold**');
  // The fourth part marks the value as the page's own edit: the editor records one undo step (replaceRange) instead of starting a new history (set).
  assert.deepEqual(Array.from(field().props.selectionRequest).slice(1), [12, 16, 1]);
  screen.selectText(field(), 12, 16);
  screen.key(field(), 'Mod+B');
  await settle();
  assert.equal(field().props.inputValue, 'make this bold');
  assert.deepEqual(Array.from(field().props.selectionRequest).slice(1), [10, 14, 1]);
});

test('an open paragraph draws its marks as the read view does, with the shorthand shown and dimmed; typing a closer makes the mark', async () => {
  const doc = createDocument({ blocks: [paragraph([run('a '), run('bold', { bold: true }), run(' and '), run('docs', { link: 'https://x.y' })], { id: 'p' })] });
  const source = createJinshuSource({ key: 'w3', defaultDoc: doc });
  const { screen, settle } = await mountLive(source);
  screen.press(byLabel(screen, 'Edit block p'));
  await settle();
  const field = () => byLabel(screen, 'Edit paragraph');
  const runs = () => field().children.map(r => r.text);
  const weight = text => field().children.find(r => r.text === text)?.props.fontWeight;
  const color = text => field().children.find(r => r.text === text)?.props.color;
  assert.equal(field().props.inputValue, 'a **bold** and [docs](https://x.y)');
  assert.equal(runs().join(''), field().props.inputValue, 'the runs spell the value');
  assert.deepEqual(runs(), ['a ', '**', 'bold', '**', ' and ', '[', 'docs', '](https://x.y)']);
  assert.ok(weight('bold') >= 600, 'bold is bold');
  assert.ok(weight('**') >= 600, 'its delimiters are part of the bold run');
  assert.notEqual(color('**'), color('a '), 'the shorthand is dimmed');
  assert.notEqual(color('docs'), color('a '), 'a link takes the accent');
  // Half-typed, `**` is text; the closer makes the mark.
  screen.type(field(), 'x **y');
  await settle();
  assert.deepEqual(runs(), ['x **y']);
  screen.type(field(), 'x **y**');
  await settle();
  assert.deepEqual(runs(), ['x ', '**', 'y', '**']);
  assert.ok(weight('y') >= 600);
});

test('an open paragraph hides each mark\'s shorthand as one group: both ends show together, and marks that meet share an edge', async () => {
  const doc = createDocument({ blocks: [paragraph([run('a '), run('bold', { bold: true }), run('code', { code: true }), run(' and '), run('docs', { link: 'https://x.y' }), run(' 2*3')], { id: 'p' })] });
  const source = createJinshuSource({ key: 'w3', defaultDoc: doc });
  const { screen, settle } = await mountLive(source);
  screen.press(byLabel(screen, 'Edit block p'));
  await settle();
  const field = () => byLabel(screen, 'Edit paragraph');
  assert.equal(field().props.inputValue, 'a **bold**`code` and [docs](https://x.y) 2\\*3');
  // A caret at 10 touches the bold (2..10) and the code (10..16): the engine shows both.
  assert.deepEqual(field().children.map(r => JSON.stringify([r.text, r.props.shorthand ?? null])), [
    ['a ', null], ['**', [2, 10]], ['bold', null], ['**', [2, 10]],
    ['`', [10, 16]], ['code', null], ['`', [10, 16]], [' and ', null],
    ['[', [21, 40]], ['docs', null], ['](https://x.y)', [21, 40]],
    [' 2', null], ['\\', [42, 44]], ['*', null], ['3', null],
  ].map(e => JSON.stringify(e)));
  assert.ok(field().children[1].props.fontWeight >= 600, 'a delimiter keeps its mark\'s look when shown');
});

test('list items and table cells draw their marks while open; a code field does not', async () => {
  const doc = createDocument({ blocks: [
    list('bullet', [listItem([run('one '), run('two', { italic: true })], { id: 'i1' })], { id: 'l' }),
    table(['h', [run('k', { bold: true })]], [['1', '2']], { id: 't' }),
  ] });
  const source = createJinshuSource({ key: 'w3', defaultDoc: doc });
  const { screen, settle } = await mountLive(source);
  screen.press(byLabel(screen, 'Edit item 1'));
  await settle();
  const item = byLabel(screen, 'Edit item 1');
  assert.deepEqual(item.children.map(r => r.text), ['one ', '*', 'two', '*']);
  assert.equal(item.children[2].props.fontStyle, 'italic');
  screen.press(byLabel(screen, 'Edit header 2'));
  await settle();
  const cell = screen.queryAll(n => n.tag === 'textarea' && n.props.inputValue === '**k**')[0];
  assert.ok(cell, 'the header cell is open');
  assert.deepEqual(cell.children.map(r => r.text), ['**', 'k', '**']);
  const code = await mountLive(createJinshuSource({ key: 'w3', defaultDoc: createDocument({ blocks: [codeBlock('a **b**', { language: 'js', id: 'c' })] }) }));
  pressText(code.screen, 'Edit');
  await code.settle();
  assert.equal(byLabel(code.screen, 'Code').props.inputValue, 'a **b**');
  assert.equal(byLabel(code.screen, 'Code').children.length, 0, 'code is not shorthand');
});

test('a format with only a caret marks the word it is in; Enter breaks the line at the caret', async () => {
  const doc = createDocument({ blocks: [paragraph('Hello world', { id: 'p' })] });
  const source = createJinshuSource({ key: 'w3', defaultDoc: doc });
  const { screen, settle } = await mountLive(source, { pointer: 'coarse', sizeClass: 'compact' });
  screen.press(byLabel(screen, 'Edit block p'));
  await settle();
  const field = () => byLabel(screen, 'Edit paragraph');
  screen.selectText(field(), 8);
  screen.press(byLabel(screen, 'Italic'));
  await settle();
  assert.equal(field().props.inputValue, 'Hello *world*');
  assert.deepEqual(Array.from(field().props.selectionRequest).slice(1), [9, 9, 1], 'the caret stays where it was in the word');
  screen.selectText(field(), 9);
  screen.key(field(), 'Enter');
  await settle();
  const blocks = source.getState().doc.blocks;
  assert.deepEqual(blocks.map(b => b.runs.map(r => r.text).join('')), ['Hello wo', 'rld']);
  assert.deepEqual(blocks.map(b => b.runs.at(-1).italic), [true, true], 'both halves stay italic');
  assert.equal(field().props.inputValue, '*rld*', 'the caret moved on with the rest of the line');
  assert.deepEqual(field().children.map(r => [r.text, r.props.fontStyle]), [['*', 'italic'], ['rld', 'italic'], ['*', 'italic']], 'drawn italic in the new field');
  assert.deepEqual(Array.from(field().props.selectionRequest).slice(1), [0, 0]);
});

test('a link or an inline formula takes the selected text as its own', async () => {
  const doc = createDocument({ blocks: [paragraph('see the docs here', { id: 'p' })] });
  const source = createJinshuSource({ key: 'w3', defaultDoc: doc });
  const { screen, settle } = await mountLive(source);
  screen.press(byLabel(screen, 'Edit block p'));
  await settle();
  const field = () => byLabel(screen, 'Edit paragraph');
  screen.selectText(field(), 8, 12);
  await settle();
  screen.press(byLabel(screen, 'Link'));
  await settle();
  assert.equal(byLabel(screen, 'Link text').props.inputValue, 'docs', 'the selection fills the link text');
  screen.type(byLabel(screen, 'Link address'), 'https://x.dev');
  await settle();
  const confirmInsert = () =>
    screen.queryAll(n => n.tag === 'button' && labelOf(n) === 'Insert' && n.props.enabled !== 0 && (n.children ?? []).some(c => c.tag === 'text'))[0];
  screen.press(confirmInsert());
  await settle();
  assert.equal(field().props.inputValue, 'see the [docs](https://x.dev) here');
  screen.type(field(), 'see the [docs](https://x.dev) here, area x^2');
  const at = field().props.inputValue.indexOf('x^2');
  screen.selectText(field(), at, at + 3);
  await settle();
  screen.press(byLabel(screen, 'Equation'));
  await settle();
  assert.equal(byLabel(screen, 'LaTeX source').props.inputValue, 'x^2', 'the selection fills the formula');
  screen.press(byLabel(screen, 'Inline'));
  await settle();
  assert.equal(field().props.inputValue, 'see the [docs](https://x.dev) here, area $x^2$', 'the formula takes the selection’s place');
  assert.equal(source.getState().doc.blocks.length, 1);
});

test('find and replace: Replace All changes every match Find counts, any case, as plain text keeping the marks', async () => {
  const doc = createDocument({
    title: 'Week 3',
    blocks: [{ ...paragraph('', { id: 'p1' }), runs: [{ text: 'Limit and ' }, { text: 'limit', bold: true }, { text: '.' }] }, codeBlock('const LIMIT = 1;', { language: 'js', id: 'k' })],
  });
  const source = createJinshuSource({ key: 'w3', defaultDoc: doc });
  const { screen, settle } = await mountLive(source);
  screen.press(byLabel(screen, 'Find and replace'));
  await settle();
  assert.equal(byLabel(screen, 'Replace row').props.ariaExpanded, 0);
  screen.press(byLabel(screen, 'Replace row'));
  await settle();
  assert.equal(byLabel(screen, 'Replace row').props.ariaExpanded, 1);
  screen.type(byLabel(screen, 'Find text'), 'limit');
  screen.type(byLabel(screen, 'Replace with'), 'a<b> & c');
  await settle();
  pressText(screen, 'Replace all');
  await settle();
  const [p, k] = source.getState().doc.blocks;
  assert.equal(plainText(p.runs), 'a<b> & c and a<b> & c.');
  assert.ok(p.runs.some(run => run.text === 'a<b> & c' && run.bold), JSON.stringify(p.runs));
  assert.equal(k.code, 'const a<b> & c = 1;');
});

test('source mode: deleting the front matter removes it, and replacing every block leaves no blank paragraph', async () => {
  const source = createJinshuSource({ key: 'w3', format: 'markdown', defaultText: '---\ntag: a\n---\n# Week 3\n\nFirst.\n\nSecond.\n' });
  const { screen, settle } = await mountLive(source);
  screen.press(byLabel(screen, 'Edit as Markdown'));
  await settle();
  screen.type(byLabel(screen, 'Markdown source'), '# Week 3\n\nOther.\n');
  await settle();
  screen.press(byLabel(screen, 'Back to blocks'));
  await settle();
  const { doc } = source.getState();
  assert.equal(doc.meta?.frontMatter, undefined);
  assert.deepEqual(doc.blocks.map(b => plainText(b.runs)), ['Week 3', 'Other.'], 'the leading heading is a heading');
});

test('block menu: duplicating an audio block gives its transcript new ids', async () => {
  const doc = createDocument({ blocks: [paragraph('Intro', { id: 'p' }), audio('https://cdn.example/a.mp3', { id: 'a', title: 'Recap', transcript: [paragraph('Said.', { id: 't1' })] })] });
  const source = createJinshuSource({ key: 'w3', defaultDoc: doc });
  const { screen, settle } = await mountLive(source, { pointer: 'coarse', sizeClass: 'compact' });
  screen.press(byLabel(screen, 'Audio: Recap'));
  await settle();
  pressText(screen, 'More');
  await settle();
  pressText(screen, 'Duplicate block');
  await settle();
  const { doc: after, problems } = source.getState();
  assert.deepEqual(problems.filter(p => p.severity === 'error'), []);
  const copies = after.blocks.filter(b => b.type === 'audio');
  assert.equal(copies.length, 2);
  assert.notEqual(copies[1].transcript[0].id, 't1');
  assert.equal(plainText(copies[1].transcript[0].runs), 'Said.');
});

test('auto-save: an open fold, column paragraph and formula save what they hold, and stay open', async () => {
  const doc = createDocument({
    blocks: [
      details('Hint', [paragraph('Look closer.')], { id: 'd' }),
      columns([{ id: 'c1', blocks: [paragraph('Left', { id: 'l' })] }, { id: 'c2', blocks: [paragraph('Right', { id: 'r' })] }], { id: 'cols' }),
      mathBlock('x^2', { id: 'm' }),
    ],
  });
  const source = createJinshuSource({ key: 'w3', defaultDoc: doc, saveMode: 'auto', save: async () => ({ status: 'saved', version: 'v2' }) });
  const { screen, settle } = await mountLive(source);
  const pause = async () => {
    await new Promise(resolve => setTimeout(resolve, 1700));
    await settle();
  };
  screen.type(byLabel(screen, 'Summary'), 'Hint, again');
  await settle();
  await pause();
  assert.equal(plainText(source.getState().doc.blocks[0].summary), 'Hint, again');

  screen.press(byLabel(screen, 'Edit column block l'));
  await settle();
  screen.type(byLabel(screen, 'Edit paragraph in column'), 'Left side');
  await settle();
  await pause();
  assert.equal(plainText(source.getState().doc.blocks[1].columns[0].blocks[0].runs), 'Left side');
  assert.ok(hasLabel(screen, 'Edit paragraph in column'), 'still typing in the column');

  screen.press(byLabel(screen, 'Edit block m'));
  await settle();
  screen.type(byLabel(screen, 'Edit math'), 'x^3');
  await settle();
  await pause();
  assert.equal(source.getState().doc.blocks[2].latex, 'x^3');
  assert.ok(hasLabel(screen, 'Edit math'), 'still typing in the formula');
});

const agentApply = (source, ops) => source.apply({ batchId: `a${Math.random().toString(36).slice(2, 8)}`, origin: { kind: 'agent', id: 'codex', label: 'Codex' }, base: source.getState().revision, ops });

test('details: an untouched fold follows the document, and a toolbar insert does not write old text over a change made elsewhere', async () => {
  const doc = createDocument({ blocks: [details('Why limits', [paragraph('Because.', { id: 'dp' })], { id: 'd', defaultOpen: true }), paragraph('End', { id: 'e' })] });
  const source = createJinshuSource({ key: 'w3', defaultDoc: doc });
  const { screen, settle } = await mountLive(source);
  agentApply(source, [{ op: 'replace', id: 'd', blocks: [details('Why limits matter', [paragraph('Because they do.', { id: 'dp' })], { id: 'd', defaultOpen: true })] }]);
  await settle();
  assert.equal(byLabel(screen, 'Summary').props.inputValue, 'Why limits matter');
  screen.press(byLabel(screen, 'Insert Table'));
  await settle();
  screen.press(byLabel(screen, 'Insert a table, 3 by 3'));
  await settle();
  const fold = source.getState().doc.blocks.find(b => b.id === 'd');
  assert.equal(plainText(fold.summary), 'Why limits matter', 'the insert left the change made elsewhere alone');
  assert.equal(plainText(fold.blocks[0].runs), 'Because they do.');

  // Typed, sent, then changed elsewhere: the field shows the newer text again.
  screen.type(byLabel(screen, 'Summary'), 'Mine');
  screen.blur(byLabel(screen, 'Summary'));
  await settle();
  assert.equal(plainText(source.getState().doc.blocks.find(b => b.id === 'd').summary), 'Mine');
  agentApply(source, [{ op: 'text', target: { blockId: 'd', field: 'summary' }, from: 0, to: 4, insert: [{ text: 'Theirs' }] }]);
  await settle();
  assert.equal(byLabel(screen, 'Summary').props.inputValue, 'Theirs');
});

test('turn into: typed text survives the change, and a type that would lose content is offered disabled, saying why', async () => {
  const phone = { pointer: 'coarse', sizeClass: 'compact' };
  const doc = createDocument({ blocks: [paragraph('Plain', { id: 'p' }), { ...paragraph('', { id: 'b' }), runs: [{ text: 'Very ' }, { text: 'bold', bold: true }] }] });
  const source = createJinshuSource({ key: 'w3', defaultDoc: doc });
  const { screen, settle } = await mountLive(source, phone);
  screen.press(byLabel(screen, 'Edit block p'));
  await settle();
  screen.type(byLabel(screen, 'Edit paragraph'), 'Plain, retyped');
  await settle();
  screen.press(screen.getByTestId('w3-turn-into'));
  await settle();
  pressText(screen, 'Heading 2');
  await settle();
  const made = source.getState().doc.blocks[0];
  assert.equal(made.type, 'heading');
  assert.equal(plainText(made.runs), 'Plain, retyped');
  assert.equal(byLabel(screen, 'Edit heading').props.inputValue, 'Plain, retyped', 'the field keeps what was typed');
  assert.equal(source.getState().history.length, 1, 'the text and the change are one step');

  screen.press(byLabel(screen, 'Edit block b'));
  await settle();
  screen.press(screen.getByTestId('w3-turn-into'));
  await settle();
  let item = screen.getByText('Heading 2');
  while (item && item.tag !== 'button') item = item.parent;
  assert.equal(item.props.enabled, 0, 'bold cannot become a heading');
  assert.ok(hasText(screen, 'Not possible without losing content'));
});

test('find and replace: text in lists, tables, quotes, callouts, folds and columns is found and replaced', async () => {
  const doc = createDocument({
    blocks: [
      list('bullet', [listItem('A limit item', { id: 'i' })], { id: 'l' }),
      table(['Limit'], [['no limit here']], { id: 't' }),
      quote([paragraph('Quoted limit', { id: 'qp' })], { id: 'q' }),
      callout('tip', [paragraph('Body limit', { id: 'cp' })], { title: 'Limit title', id: 'c' }),
      details('Limit summary', [paragraph('Folded limit', { id: 'dp' })], { id: 'd' }),
      columns([{ id: 'c1', blocks: [paragraph('Left limit', { id: 'lp' })] }, { id: 'c2', blocks: [paragraph('Right', { id: 'rp' })] }], { id: 'cols' }),
    ],
  });
  const source = createJinshuSource({ key: 'w3', defaultDoc: doc });
  const { screen, settle } = await mountLive(source);
  assert.ok(screen.command('Mod+H'), 'Mod+H opens find with replace');
  await settle();
  screen.type(byLabel(screen, 'Find text'), 'limit');
  screen.type(byLabel(screen, 'Replace with'), 'bound');
  await settle();
  assert.ok(hasText(screen, '1 of 9'));
  pressText(screen, 'Replace all');
  await settle();
  const [l, t, q, c, d, cols] = source.getState().doc.blocks;
  assert.equal(plainText(l.items[0].runs), 'A bound item');
  assert.deepEqual(t.rows.map(row => plainText(row.cells[0].runs)), ['bound', 'no bound here']);
  assert.equal(plainText(q.blocks[0].runs), 'Quoted bound');
  assert.equal(plainText(c.title), 'bound title');
  assert.equal(plainText(c.blocks[0].runs), 'Body bound');
  assert.equal(plainText(d.summary), 'bound summary');
  assert.equal(plainText(d.blocks[0].runs), 'Folded bound');
  assert.equal(plainText(cols.columns[0].blocks[0].runs), 'Left bound');
});

test('find and replace: an open field with a match takes the replacement, and leaving it keeps it', async () => {
  const source = createJinshuSource({ key: 'w3', defaultDoc: lessonDoc() });
  const { screen, settle } = await mountLive(source);
  screen.press(byLabel(screen, 'Edit block p1'));
  await settle();
  screen.type(byLabel(screen, 'Edit paragraph'), 'First paragraph, typed.');
  await settle();
  screen.press(byLabel(screen, 'Find and replace'));
  await settle();
  screen.press(byLabel(screen, 'Replace row'));
  await settle();
  screen.type(byLabel(screen, 'Find text'), 'paragraph');
  screen.type(byLabel(screen, 'Replace with'), 'line');
  await settle();
  pressText(screen, 'Replace all');
  await settle();
  assert.equal(byLabel(screen, 'Edit paragraph').props.inputValue, 'First line, typed.');
  screen.blur(byLabel(screen, 'Edit paragraph'));
  await settle();
  assert.deepEqual(source.getState().doc.blocks.slice(1, 3).map(b => plainText(b.runs)), ['First line, typed.', 'Second line.']);
});

/** The view drawn for top-level block `id`. */
const blockView = (screen, id) => screen.queryAll(n => typeof n.props.elementId === 'string' && n.props.elementId.endsWith(`-r-${id}`))[0];
/** The text of the span marked as the current match. */
const currentMatchText = screen => screen.queryAll(n => n.tag === 'span' && n.props.background === 'accent-soft').map(n => n.text ?? n.props.text);

test('find: Mod+F opens it; next and previous step through the matches, the current one marked and the rest fainter', async () => {
  const doc = createDocument({ blocks: [paragraph('A limit here.', { id: 'p1' }), paragraph('No.', { id: 'p2' }), paragraph('Limit two limit.', { id: 'p3' })] });
  const source = createJinshuSource({ key: 'w3', defaultDoc: doc });
  const { screen, settle } = await mountLive(source);
  assert.ok(screen.command('Mod+F'), 'Mod+F is bound');
  await settle();
  screen.type(byLabel(screen, 'Find text'), 'limit');
  await settle();
  assert.ok(hasText(screen, '1 of 3'));
  assert.equal(blockView(screen, 'p1').props.background, 'warning-soft', 'the current match’s block');
  assert.equal(blockView(screen, 'p3').props.background, 'warning-soft/30', 'another match’s block, fainter');
  assert.equal(blockView(screen, 'p2').props.background, undefined);
  assert.deepEqual(currentMatchText(screen), ['limit']);

  screen.press(byLabel(screen, 'Next match'));
  await settle();
  assert.ok(hasText(screen, '2 of 3'));
  assert.equal(blockView(screen, 'p3').props.background, 'warning-soft');
  assert.equal(blockView(screen, 'p1').props.background, 'warning-soft/30');
  assert.deepEqual(currentMatchText(screen), ['Limit']);
  screen.key(byLabel(screen, 'Find text'), 'Enter');
  await settle();
  assert.ok(hasText(screen, '3 of 3'), 'Enter in the field goes on');
  screen.press(byLabel(screen, 'Next match'));
  await settle();
  assert.ok(hasText(screen, '1 of 3'), 'past the last it starts over');
  screen.press(byLabel(screen, 'Previous match'));
  await settle();
  assert.ok(hasText(screen, '3 of 3'));
  screen.key(byLabel(screen, 'Find text'), 'Shift+Enter');
  await settle();
  assert.ok(hasText(screen, '2 of 3'), 'Shift+Enter goes back');
  assert.ok(screen.command('Mod+G'));
  await settle();
  assert.ok(hasText(screen, '3 of 3'), 'Mod+G goes on from anywhere');
  assert.ok(screen.command('Mod+Shift+G'));
  await settle();
  assert.ok(hasText(screen, '2 of 3'), 'Mod+Shift+G goes back');
});

test('find: opening it with words selected searches for them; a selection across marks keeps the last search', async () => {
  const doc = createDocument({ blocks: [paragraph([run('Push the '), run('limit', { bold: true }), run(' past the limit.')], { id: 'p' })] });
  const { screen, settle } = await mountLive(createJinshuSource({ key: 'w3', defaultDoc: doc }));
  screen.press(byLabel(screen, 'Edit block p'));
  await settle();
  const field = () => byLabel(screen, 'Edit paragraph');
  const text = field().props.inputValue;
  const plainAt = text.lastIndexOf('limit');
  screen.selectText(field(), plainAt, plainAt + 'limit'.length);
  await settle();
  assert.ok(screen.command('Mod+F'));
  await settle();
  assert.equal(byLabel(screen, 'Find text').props.inputValue, 'limit', 'the selected words');
  assert.ok(hasText(screen, '1 of 2'), 'searched at once');
  screen.press(byLabel(screen, 'Close find'));
  await settle();
  assert.ok(hasLabel(screen, 'Edit paragraph'), 'the block stays open');
  screen.selectText(field(), text.indexOf('**'), text.indexOf('**') + '**limit**'.length);
  await settle();
  assert.ok(screen.command('Mod+F'));
  await settle();
  assert.equal(byLabel(screen, 'Find text').props.inputValue, 'limit', 'shorthand is not searched as typed; the last search stays');
});

test('find: Replace changes the current match in one step and moves past it; Match case narrows the search', async () => {
  const doc = createDocument({ blocks: [paragraph('Limit and limit.', { id: 'p1' }), paragraph('limit', { id: 'p2' }), paragraph('a a', { id: 'p3' })] });
  const source = createJinshuSource({ key: 'w3', defaultDoc: doc });
  const { screen, settle } = await mountLive(source);
  assert.ok(screen.command('Mod+Shift+H'), '⇧⌘H opens find with replace where ⌘H hides the app');
  await settle();
  screen.type(byLabel(screen, 'Find text'), 'limit');
  screen.type(byLabel(screen, 'Replace with'), 'bound');
  await settle();
  assert.ok(hasText(screen, '1 of 3'));
  screen.press(byLabel(screen, 'Match case'));
  await settle();
  assert.ok(hasText(screen, '1 of 2'));
  const steps = source.getState().history.length;
  pressText(screen, 'Replace');
  await settle();
  assert.deepEqual(source.getState().doc.blocks.map(b => plainText(b.runs)), ['Limit and bound.', 'limit', 'a a']);
  assert.equal(source.getState().history.length, steps + 1, 'one step');
  assert.ok(hasText(screen, '1 of 1'));
  pressText(screen, 'Replace');
  await settle();
  assert.equal(plainText(source.getState().doc.blocks[1].runs), 'bound');
  assert.ok(hasText(screen, '0 matches'));

  // A replacement the search finds again is stepped past, not replaced again.
  screen.type(byLabel(screen, 'Find text'), 'a');
  screen.type(byLabel(screen, 'Replace with'), 'aa');
  await settle();
  const before = source.getState().doc.blocks.map(b => plainText(b.runs)).join('|').split('a').length - 1;
  for (let i = 0; i < before; i++) screen.press(byLabel(screen, 'Next match'));
  await settle();
  assert.ok(hasText(screen, `1 of ${before}`));
  // To the first match in "a a".
  for (let i = 0; i < before - 2; i++) screen.press(byLabel(screen, 'Next match'));
  await settle();
  pressText(screen, 'Replace');
  await settle();
  assert.equal(plainText(source.getState().doc.blocks[2].runs), 'aa a');
  assert.ok(hasText(screen, `${before + 1} of ${before + 1}`), 'on the next "a", after the new text');
});

test('find: a regular expression replaces with its groups in one step; a bad one says so and replaces nothing', async () => {
  const doc = createDocument({ blocks: [paragraph('Ada Lovelace, Alan Turing', { id: 'p1' })] });
  const source = createJinshuSource({ key: 'w3', defaultDoc: doc });
  const { screen, settle } = await mountLive(source);
  screen.press(byLabel(screen, 'Find and replace'));
  await settle();
  screen.press(byLabel(screen, 'Replace row'));
  await settle();
  screen.press(byLabel(screen, 'Regular expression'));
  screen.type(byLabel(screen, 'Find text'), '(\\w+ ');
  await settle();
  assert.ok(hasText(screen, 'Not a valid regular expression'));
  let replaceAll = screen.getByText('Replace all');
  while (replaceAll.tag !== 'button') replaceAll = replaceAll.parent;
  assert.equal(replaceAll.props.enabled, 0, 'nothing to replace');

  screen.type(byLabel(screen, 'Find text'), '(\\w+) (?<last>\\w+)');
  screen.type(byLabel(screen, 'Replace with'), '$<last> $1 ($$)');
  await settle();
  assert.ok(hasText(screen, '1 of 2'));
  const steps = source.getState().history.length;
  pressText(screen, 'Replace all');
  await settle();
  assert.equal(plainText(source.getState().doc.blocks[0].runs), 'Lovelace Ada ($), Turing Alan ($)');
  assert.equal(source.getState().history.length, steps + 1, 'Replace all is one step');
});

test('find: the count stops at 999+, and Replace all still replaces every match', async () => {
  const doc = createDocument({ blocks: [paragraph('x '.repeat(1200).trim(), { id: 'p1' })] });
  const source = createJinshuSource({ key: 'w3', defaultDoc: doc });
  const { screen, settle } = await mountLive(source);
  assert.ok(screen.command('Mod+H'), 'Mod+H opens find with replace');
  await settle();
  screen.type(byLabel(screen, 'Find text'), 'x');
  screen.type(byLabel(screen, 'Replace with'), 'y');
  await settle();
  assert.ok(hasText(screen, '1 of 999+'));
  pressText(screen, 'Replace all');
  await settle();
  assert.equal(plainText(source.getState().doc.blocks[0].runs), 'y '.repeat(1200).trim());
});

test('columns: Enter starts a paragraph below, the bar switches 2 and 3 columns without losing blocks, and a formula edits in place', async () => {
  const doc = createDocument({
    blocks: [columns([{ id: 'c1', blocks: [paragraph('Left side', { id: 'l' })] }, { id: 'c2', blocks: [paragraph('Right', { id: 'r' }), mathBlock('x^2', { id: 'm' })] }], { id: 'cols' })],
  });
  const source = createJinshuSource({ key: 'w3', defaultDoc: doc });
  const { screen, settle } = await mountLive(source);
  const cols = () => source.getState().doc.blocks[0].columns;
  screen.press(byLabel(screen, 'Edit column block l'));
  await settle();
  screen.selectText(byLabel(screen, 'Edit paragraph in column'), 4);
  screen.key(byLabel(screen, 'Edit paragraph in column'), 'Enter');
  await settle();
  assert.deepEqual(cols()[0].blocks.map(b => plainText(b.runs)), ['Left', ' side']);
  assert.equal(byLabel(screen, 'Edit paragraph in column').props.inputValue, ' side', 'the caret moved on with the rest');

  pressText(screen, 'Remove');
  await settle();
  assert.deepEqual(cols()[0].blocks.map(b => plainText(b.runs)), ['Left']);

  // The layout is the columns block's own: selected from its block menu, never on a child's bar.
  screen.press(byLabel(screen, 'Edit column block r'));
  await settle();
  assert.ok(!hasText(screen, '3 columns'));
  screen.fire(screen.queryAll(n => String(n.props.elementId ?? '').endsWith('-r-cols'))[0], 'onPointerEnter');
  await settle();
  screen.press(byLabel(screen, 'Block actions'));
  await settle();
  pressText(screen, 'Select');
  await settle();
  pressText(screen, '3 columns');
  await settle();
  assert.equal(cols().length, 3);
  pressText(screen, 'Equal widths');
  await settle();
  pressText(screen, 'Widen column 1');
  await settle();
  assert.deepEqual(source.getState().doc.blocks[0].widths, [2, 1, 1]);
  pressText(screen, '2 columns');
  await settle();
  assert.equal(cols().length, 2);
  assert.deepEqual(cols()[1].blocks.map(b => b.id).slice(0, 2), ['r', 'm'], 'the third column joined the second');
  assert.equal(source.getState().doc.blocks[0].widths, undefined);

  screen.press(byLabel(screen, 'Edit column block m'));
  await settle();
  screen.type(byLabel(screen, 'Edit math'), 'x^3');
  pressText(screen, 'Done');
  await settle();
  assert.equal(cols()[1].blocks.find(b => b.id === 'm').latex, 'x^3');
});

test('desktop: the bottom pill sits after the canvas, leaves the top clear at rest, and puts a link at a bare caret', async () => {
  const doc = createDocument({ blocks: [paragraph('see here', { id: 'p' })] });
  const source = createJinshuSource({ key: 'w3', defaultDoc: doc });
  const { screen, settle } = await mountLive(source);
  const root = screen.getByTestId('w3');
  const footer = root.children.at(-1);
  assert.equal(footer.props.position, 'sticky', 'the bottom dock sticks to the foot of the scroll');
  assert.equal(footer.props.insetBottom ?? footer.props.bottom, 0);
  assert.notEqual(root.children[0].props.position, 'sticky', 'no top header bar at rest');
  const toolbarLink = () => screen.queryAll(n => labelOf(n) === 'Link' && n.tag === 'button')[0];
  assert.deepEqual([toolbarLink().props.ariaDisabled, toolbarLink().props.onClick], [1, undefined], 'nothing is being edited');
  screen.press(byLabel(screen, 'Edit block p'));
  await settle();
  const field = () => byLabel(screen, 'Edit paragraph');
  screen.selectText(field(), 4);
  await settle();
  screen.press(toolbarLink());
  await settle();
  screen.type(byLabel(screen, 'Link text'), 'docs');
  screen.type(byLabel(screen, 'Link address'), 'https://x.dev');
  await settle();
  const confirmInsert = () =>
    screen.queryAll(n => n.tag === 'button' && labelOf(n) === 'Insert' && n.props.enabled !== 0 && (n.children ?? []).some(c => c.tag === 'text'))[0];
  screen.press(confirmInsert());
  await settle();
  assert.equal(field().props.inputValue, 'see [docs](https://x.dev)here');
});

test('bottom bar: pill and status share one row on a transparent dock; the find bar keeps close on its first row; gutter handles take no height', async () => {
  const doc = createDocument({ blocks: [paragraph('see here', { id: 'p' })] });
  const { screen, settle } = await mountLive(createJinshuSource({ key: 'w3', defaultDoc: doc }));
  const footer = screen.getByTestId('w3').children.at(-1);
  assert.equal(footer.props.backgroundColor, undefined, 'the document scrolls under the dock');
  const row = footer.children[0];
  const holds = (node, label) => (node.props.ariaLabel ?? node.props['aria-label']) === label || (node.children ?? []).some(c => typeof c === 'object' && holds(c, label));
  assert.ok(holds(row.children[0], 'Document toolbar') && holds(row.children[1], 'Find and replace'), 'the pill, then the status, in one row');
  screen.press(byLabel(screen, 'Edit block p'));
  await settle();
  const handles = screen.queryAll(n => labelOf(n) === 'Insert block below')[0];
  assert.ok(handles, 'the open block shows its handles');
  const gutter = screen.queryAll(n => (n.children ?? []).some(c => typeof c === 'object' && holds(c, 'Insert block below') && c.props.position === 'absolute'))[0];
  assert.ok(gutter, 'the handles float, so the row keeps the text line height');
  screen.press(byLabel(screen, 'Find and replace'));
  await settle();
  const firstRow = () => screen.queryAll(n => n.props.flexDirection === 'row' && holds(n, 'Close find') && holds(n, 'Find text') && !holds(n, 'Document toolbar')).at(-1);
  assert.ok(firstRow(), 'find, its steps and close share the first row');
  assert.ok(!hasLabel(screen, 'Replace with') && !hasText(screen, 'Replace all'), 'replace waits behind its toggle');
  screen.press(byLabel(screen, 'Replace row'));
  await settle();
  assert.ok(!holds(firstRow(), 'Replace with'), 'replace opens on a row of its own');
  const replaceRow = screen.queryAll(n => n.props.flexDirection === 'row' && holds(n, 'Replace with') && !holds(n, 'Find text'))[0];
  assert.ok(replaceRow && holds(replaceRow, 'Replace all') && !holds(replaceRow, 'Close find'), 'the replace field with its two actions');
});

test('agent change bar: the count, View and Undo all mean the latest batch; dismissing it shows the one before', async () => {
  const source = createJinshuSource({ key: 'w3', defaultDoc: lessonDoc() });
  const { screen, settle } = await mountLive(source);
  const tools = toolsOver({ w3: source });
  await tools.call('jinshu_edit', { doc: 'w3', base: 1, ops: [{ op: 'edit', id: 'p1', find: 'First', replace: 'One' }] });
  await tools.call('jinshu_edit', { doc: 'w3', base: source.getState().revision, ops: [{ op: 'edit', id: 'p2', find: 'Second', replace: 'Two' }, { op: 'delete', id: 'p3' }] });
  await settle();
  assert.ok(hasText(screen, 'Codex changed 2 blocks'), 'the edited block and the deleted one');
  pressText(screen, 'Undo this change');
  await settle();
  assert.deepEqual(source.getState().doc.blocks.map(b => plainText(b.runs)), ['Week 3', 'One paragraph.', 'Second paragraph.', 'Third.']);
  assert.ok(hasText(screen, 'Codex changed 1 block'));
});

test('caption in place: a change made elsewhere shows in an untouched field, and leaving it does not undo that change', async () => {
  const doc = createDocument({ blocks: [paragraph('Intro', { id: 'p' }), image('https://cdn.example/a.png', { alt: 'A chart', caption: 'Sales', id: 'img' })] });
  const source = createJinshuSource({ key: 'w3', defaultDoc: doc });
  const { screen, settle } = await mountLive(source, { pointer: 'coarse', sizeClass: 'compact' });
  screen.press(byLabel(screen, 'Image: A chart'));
  await settle();
  pressText(screen, 'Sales');
  await settle();
  assert.equal(byLabel(screen, 'Caption').props.inputValue, 'Sales');
  await toolsOver({ w3: source }).call('jinshu_edit', { doc: 'w3', base: source.getState().revision, ops: [{ op: 'update', id: 'img', attributes: { caption: [{ text: 'Sales by month' }] } }] });
  await settle();
  assert.equal(byLabel(screen, 'Caption').props.inputValue, 'Sales by month');
  screen.blur(byLabel(screen, 'Caption'));
  await settle();
  assert.equal(plainText(source.getState().doc.blocks[1].caption), 'Sales by month');
  assert.ok(!hasLabel(screen, 'Caption'), 'leaving the field closes it');
});

test('save state: a manually saved document shows Save while dirty, from the channel alone', async () => {
  let finish;
  const source = createJinshuSource({ key: 'w3', defaultDoc: lessonDoc(), save: () => new Promise(resolve => (finish = resolve)) });
  const { screen, settle } = await mountLive(source);
  assert.ok(hasText(screen, 'Saved'));
  source.apply({ batchId: 'x', origin: { kind: 'agent', id: 'a' }, base: source.getState().revision, ops: [{ op: 'edit', id: 'p3', find: 'Third', replace: 'Last' }] });
  await settle();
  assert.ok(hasLabel(screen, 'Save'), 'dirty without any page flag');
  screen.press(byLabel(screen, 'Save'));
  await settle();
  assert.ok(hasText(screen, 'Saving…'));
  finish({ status: 'saved', version: 'v2' });
  await flush();
  await settle();
  assert.ok(hasText(screen, 'Saved'));
  assert.ok(!hasLabel(screen, 'Save'));
});

test('a page-held doc offers Save only with saveAction, which the Save button calls', async () => {
  const page = withSave => linked => `import { JinshuEditor } from ${JSON.stringify(`${linked}/src/JinshuEditor/JinshuEditor`)};
import { createDocument, paragraph, run } from ${JSON.stringify(`${linked}/src/schema/index`)};
import { useLocal } from '@lingxia/view';
const doc = createDocument({ blocks: [paragraph([run('Draft')], { id: 'p1' })] });
export function render() {
  const saves = useLocal(0);
  return <page><text>{'saves:' + saves.value}</text><JinshuEditor doc={doc} saveStatus="dirty" confirmLeave={false}${withSave ? ' saveAction={() => saves.set(saves.value + 1)}' : ''} /></page>;
}
`;
  const without = await renderPage(page(false), { env: desk });
  assert.ok(!hasLabel(without, 'Save'), 'no Save that could do nothing');
  const screen = await renderPage(page(true), { env: desk });
  screen.press(screen.queryAll(n => labelOf(n) === 'Save')[0]);
  await screen.settle();
  assert.ok(hasText(screen, 'saves:1'));
});

test('in-page link to an inline atom: the editor scrolls to the block that holds it, like the reader', async () => {
  const screen = await renderPage(
    linked => `import { JinshuEditor } from ${JSON.stringify(`${linked}/src/JinshuEditor/JinshuEditor`)};
import { useJinshuNav } from ${JSON.stringify(`${linked}/src/nav`)};
import { createDocument, inlineAtom, paragraph, run } from ${JSON.stringify(`${linked}/src/schema/index`)};
const doc = createDocument({ blocks: [
  paragraph([run('See '), run('the ref', { link: '#a1' })], { id: 'p1' }),
  paragraph([run('Held '), inlineAtom('x-app-ref', { to: 1 }, 'ref', { id: 'a1' })], { id: 'p2' }),
] });
export function render() {
  const nav = useJinshuNav();
  return <page><text>{'target:' + String(nav.state.targetBlockId)}</text><JinshuEditor doc={doc} nav={nav} confirmLeave={false} /></page>;
}
`,
    { env: desk },
  );
  screen.press(screen.queryAll(n => n.tag === 'link')[0]);
  await screen.settle();
  assert.ok(hasText(screen, 'target:p2'), 'the atom resolves to its paragraph');
});

test('a tap on a paragraph opens its field with the caret where it landed, past any marks before it', async () => {
  const source = createJinshuSource({
    key: 'w3',
    defaultDoc: createDocument({ title: 'T', blocks: [paragraph([run('one '), run('bold', { bold: true }), run(' two')], { id: 'p1' })] }),
  });
  const { screen, settle } = await mountLive(source);
  const shown = screen.queryAll(n => n.tag === 'text' && Object.values(n.props).some(v => typeof v === 'string' && v.endsWith('-b-p1')))[0];
  const id = Object.values(shown.props).find(v => typeof v === 'string' && v.endsWith('-b-p1'));
  // After "one bo": inside the bold run, so past its opening marks.
  screen.press(byLabel(screen, 'Edit block p1'), { text: { id, offset: 6 } });
  await settle();
  const field = byLabel(screen, 'Edit paragraph');
  assert.equal(field.props.inputValue, 'one **bold** two');
  assert.deepEqual([...field.props.selectionRequest].slice(1), [8, 8]);
});

test('an open field with several marks keys every run once', async () => {
  const source = createJinshuSource({
    key: 'w3',
    defaultDoc: createDocument({ title: 'T', blocks: [paragraph([run('a '), run('bold', { bold: true }), run(' b '), run('link', { link: '#x' }), run(' c')], { id: 'p1' })] }),
  });
  const { screen, settle } = await mountLive(source, { pointer: 'coarse', sizeClass: 'compact' });
  screen.press(byLabel(screen, 'Edit block p1'));
  await settle();
  const field = byLabel(screen, 'Edit paragraph');
  assert.equal(field.props.inputValue, 'a **bold** b [link](#x) c');
  const keys = field.children.map(child => child.key).filter(Boolean);
  assert.equal(keys.length, 6, 'each mark\'s two shorthand runs and its text');
  assert.equal(new Set(keys).size, keys.length, `sibling keys repeat: ${keys}`);
});

test('a pasted picture or a file dropped on the editor becomes a block after the one in hand', async () => {
  const source = createJinshuSource({ key: 'w3', defaultDoc: lessonDoc(), media: { pick: async () => null, upload: async file => ({ src: `https://cdn.example/${file.name}` }) } });
  const { screen, settle } = await mountLive(source);
  screen.press(byLabel(screen, 'Edit block p2'));
  await settle();
  const res = screen.paste(byLabel(screen, 'Edit paragraph'), { text: '', files: [{ name: 'shot.png', path: 'lx://temp/aa' }] });
  assert.equal(res.prevented, true);
  await settle();
  let types = source.getState().doc.blocks.map(b => b.type);
  assert.deepEqual(types, ['heading', 'paragraph', 'paragraph', 'image', 'paragraph']);
  assert.equal(source.getState().doc.blocks[3].src, 'https://cdn.example/shot.png', 'uploaded: a temp copy lasts one session');
  assert.equal(plainText(source.getState().doc.blocks[2].runs), 'Second paragraph.', 'the paragraph keeps its text');

  const zone = screen.queryAll(n => n.props.onDrop)[0];
  assert.ok(zone, 'the editor is a drop target');
  screen.dragOver(zone);
  await settle();
  screen.drop(screen.queryAll(n => n.props.onDrop)[0], ['notes.pdf']);
  await settle();
  types = source.getState().doc.blocks.map(b => b.type);
  assert.equal(types.filter(t => t === 'file').length, 1);
  assert.equal(source.getState().doc.blocks.find(b => b.type === 'file').name, 'notes.pdf');
});

test('without an upload the editor takes no files, so a document never keeps a session-only path', async () => {
  const source = createJinshuSource({ key: 'w4', defaultDoc: lessonDoc(), media: { pick: async () => null } });
  const { screen } = await mountLive(source);
  assert.equal(screen.queryAll(n => n.props.onDrop).length, 0);
});


// ---------------------------------------------------------------------------------------------
// Keys across blocks, and shortcuts.

const selected = field => Array.from(field.props.selectionRequest ?? []).slice(1);

test('keys: Backspace at the start turns a heading back into text, then joins the paragraph above, one step each, the caret at the join', async () => {
  const doc = createDocument({ blocks: [paragraph('Hello ', { id: 'a' }), heading(2, 'world', { id: 'b' })] });
  const source = createJinshuSource({ key: 'w3', defaultDoc: doc });
  const { screen, settle } = await mountLive(source);
  screen.press(byLabel(screen, 'Edit block b'));
  await settle();
  screen.selectText(byLabel(screen, 'Edit heading'), 0);
  screen.key(byLabel(screen, 'Edit heading'), 'Backspace');
  await settle();
  assert.deepEqual(source.getState().doc.blocks.map(x => x.type), ['paragraph', 'paragraph']);
  assert.equal(source.getState().history.length, 1);
  const field = () => byLabel(screen, 'Edit paragraph');
  assert.equal(field().props.inputValue, 'world', 'the field stays open on the same text');
  screen.key(field(), 'Backspace', { selection: { start: 0, end: 0 } });
  await settle();
  const blocks = source.getState().doc.blocks;
  assert.deepEqual(blocks.map(x => x.id), ['a']);
  assert.equal(plainText(blocks[0].runs), 'Hello world');
  assert.equal(source.getState().history.length, 2, 'the join is one step');
  assert.equal(field().props.inputValue, 'Hello world');
  assert.deepEqual(selected(field()), [6, 6], 'the caret sits at the join');
  assert.deepEqual(screen.key(field(), 'Backspace', { selection: { start: 0, end: 0 } }), { prevented: false }, 'the first block has nothing above to join');
});

test('keys: Mod+Shift+ArrowUp and ArrowDown move the block being edited, the typing and each move one step, the caret kept', async () => {
  const doc = createDocument({ blocks: [paragraph('One', { id: 'p1' }), paragraph('Two', { id: 'p2' }), heading(2, 'Three', { id: 'p3' })] });
  const source = createJinshuSource({ key: 'w3', defaultDoc: doc });
  const { screen, settle } = await mountLive(source);
  const ids = () => source.getState().doc.blocks.map(b => b.id);
  const steps = () => source.getState().history.length;
  screen.press(byLabel(screen, 'Edit block p2'));
  await settle();
  const field = () => byLabel(screen, 'Edit paragraph');
  screen.type(field(), 'Two!');
  screen.selectText(field(), 1, 2);
  await settle();
  assert.ok(screen.command('Mod+Shift+ArrowUp'), 'bound while a block is edited');
  await settle();
  assert.deepEqual(ids(), ['p2', 'p1', 'p3']);
  assert.equal(plainText(source.getState().doc.blocks[0].runs), 'Two!', 'the typing went in first');
  assert.equal(steps(), 2, 'the typing, then the move');
  assert.equal(field().props.inputValue, 'Two!', 'the field stays open in the moved block');
  assert.deepEqual(selected(field()), [1, 2], 'and keeps its selection');
  assert.ok(screen.command('Mod+Shift+ArrowUp'), 'the first block stays put');
  await settle();
  assert.deepEqual(ids(), ['p2', 'p1', 'p3']);
  assert.equal(steps(), 2);
  screen.command('Mod+Shift+ArrowDown');
  await settle();
  screen.command('Mod+Shift+ArrowDown');
  await settle();
  assert.deepEqual(ids(), ['p1', 'p3', 'p2']);
  assert.equal(steps(), 4, 'one step a move');
  source.undo();
  await settle();
  assert.deepEqual(ids(), ['p1', 'p2', 'p3'], 'undo takes back only the last move');
});

test('keys: Mod+Shift+C copies the block being edited as Markdown, with what is typed in it; with nothing current it is unbound', async () => {
  const doc = createDocument({ blocks: [paragraph('Intro', { id: 'p1' }), heading(2, 'Limits', { id: 'h' })] });
  const source = createJinshuSource({ key: 'w3', defaultDoc: doc });
  const { screen, settle } = await mountLive(source);
  assert.equal(screen.command('Mod+Shift+C'), false, 'no block is current');
  assert.equal(screen.command('Mod+Shift+ArrowDown'), false);
  screen.press(byLabel(screen, 'Edit block p1'));
  await settle();
  screen.type(byLabel(screen, 'Edit paragraph'), 'Intro **now**');
  await settle();
  assert.ok(screen.command('Mod+Shift+C'));
  await settle();
  screen.press(byLabel(screen, 'Edit block h'));
  await settle();
  screen.command('Mod+Shift+C');
  await settle();
  assert.deepEqual(screen.clipboard, [{ text: 'Intro **now**' }, { text: '## Limits' }]);
  assert.equal(source.getState().history.length, 1, 'only leaving the paragraph wrote its typing');
});

test('keys: ArrowUp and ArrowDown leave a paragraph only from its first or last line', async () => {
  const doc = createDocument({ blocks: [paragraph('One', { id: 'p1' }), paragraph('A long paragraph that wraps over three lines', { id: 'p2' }), paragraph('Three', { id: 'p3' })] });
  const source = createJinshuSource({ key: 'w3', defaultDoc: doc });
  const { screen, settle } = await mountLive(source);
  screen.press(byLabel(screen, 'Edit block p2'));
  await settle();
  const field = () => byLabel(screen, 'Edit paragraph');
  screen.selectText(field(), 20, 20, { line: 1, lineCount: 3 });
  // Not prevented: the key goes on to the field, which moves the caret a line.
  assert.deepEqual(screen.key(field(), 'ArrowUp'), { prevented: false });
  assert.deepEqual(screen.key(field(), 'ArrowDown'), { prevented: false });
  await settle();
  assert.equal(field().props.inputValue, 'A long paragraph that wraps over three lines', 'a middle line keeps the caret in the block');
  screen.selectText(field(), 40, 40, { line: 2, lineCount: 3 });
  screen.key(field(), 'ArrowDown');
  await settle();
  assert.equal(field().props.inputValue, 'Three', 'the last line goes on to the block below');
  screen.selectText(field(), 0, 0, { line: 0, lineCount: 1 });
  screen.key(field(), 'ArrowUp');
  await settle();
  assert.equal(field().props.inputValue, 'A long paragraph that wraps over three lines');
});

test('keys: in a list Tab nests an item and Shift+Tab brings it back; Backspace leaves an empty item, rejoins the list, merges items, and leaves from the first', async () => {
  const doc = createDocument({ blocks: [paragraph('Intro', { id: 'p' }), list('bullet', [listItem('One', { id: 'a' }), listItem('Two', { id: 'b' }), listItem('', { id: 'c' })], { id: 'l' })] });
  const source = createJinshuSource({ key: 'w3', defaultDoc: doc });
  const { screen, settle } = await mountLive(source);
  const blocks = () => source.getState().doc.blocks;
  const steps = () => source.getState().history.length;
  screen.press(byLabel(screen, 'Edit item 2'));
  await settle();
  screen.key(byLabel(screen, 'Edit item 2'), 'Tab');
  await settle();
  let l = blocks()[1];
  assert.deepEqual(l.items.map(i => i.id), ['a', 'c']);
  assert.equal(l.items[0].blocks[0].type, 'list');
  assert.deepEqual(l.items[0].blocks[0].items.map(i => i.id), ['b'], 'the item went under the one above');
  assert.equal(steps(), 1);
  assert.equal(byLabel(screen, 'Edit item 2').props.inputValue, 'Two', 'the item stays open where it went');
  screen.key(byLabel(screen, 'Edit item 2'), 'Shift+Tab');
  await settle();
  l = blocks()[1];
  assert.deepEqual(l.items.map(i => i.id), ['a', 'b', 'c']);
  assert.equal(l.items[0].blocks, undefined, 'no empty nested list is left behind');
  assert.equal(steps(), 2);

  screen.press(byLabel(screen, 'Edit item 3'));
  await settle();
  screen.key(byLabel(screen, 'Edit item 3'), 'Backspace');
  await settle();
  assert.deepEqual(blocks().map(x => x.type), ['paragraph', 'list', 'paragraph'], 'the empty item left the list');
  assert.equal(steps(), 3);
  screen.key(byLabel(screen, 'Edit paragraph'), 'Backspace');
  await settle();
  assert.deepEqual(blocks().map(x => x.id), ['p', 'l'], 'the empty line went');
  assert.equal(byLabel(screen, 'Edit item 2').props.inputValue, 'Two', 'the caret ends the list again');
  assert.equal(steps(), 4);

  screen.selectText(byLabel(screen, 'Edit item 2'), 0);
  screen.key(byLabel(screen, 'Edit item 2'), 'Backspace');
  await settle();
  assert.deepEqual(blocks()[1].items.map(i => plainText(i.runs)), ['OneTwo']);
  assert.equal(byLabel(screen, 'Edit item 1').props.inputValue, 'OneTwo');
  assert.deepEqual(selected(byLabel(screen, 'Edit item 1')), [3, 3], 'the caret sits at the join');
  assert.equal(steps(), 5);

  screen.selectText(byLabel(screen, 'Edit item 1'), 0);
  screen.key(byLabel(screen, 'Edit item 1'), 'Backspace');
  await settle();
  assert.deepEqual(blocks().map(x => x.type), ['paragraph', 'paragraph'], 'the first item left the list as text');
  screen.key(byLabel(screen, 'Edit paragraph'), 'Backspace', { selection: { start: 0, end: 0 } });
  await settle();
  assert.deepEqual(blocks().map(x => plainText(x.runs)), ['IntroOneTwo']);
  assert.deepEqual(selected(byLabel(screen, 'Edit paragraph')), [5, 5]);
  assert.equal(steps(), 7);
});

test('keys: a quote turns back into text with Backspace at its start', async () => {
  const doc = createDocument({ blocks: [quote([paragraph('Said once', { id: 'qp' })], { id: 'q' })] });
  const source = createJinshuSource({ key: 'w3', defaultDoc: doc });
  const { screen, settle } = await mountLive(source);
  screen.press(byLabel(screen, 'Edit quote q'));
  await settle();
  screen.key(byLabel(screen, 'Quote text'), 'Backspace', { selection: { start: 0, end: 0 } });
  await settle();
  const blocks = source.getState().doc.blocks;
  assert.deepEqual(blocks.map(x => [x.type, plainText(x.runs)]), [['paragraph', 'Said once']]);
  assert.equal(source.getState().history.length, 1);
  assert.equal(byLabel(screen, 'Edit paragraph').props.inputValue, 'Said once');
});

test('keys: Tab and Shift+Tab move between table cells, and Tab past the last cell adds a row', async () => {
  const doc = createDocument({ blocks: [table(['A', 'B'], [['1', '2']], { id: 't' })] });
  const source = createJinshuSource({ key: 'w3', defaultDoc: doc });
  const { screen, settle } = await mountLive(source);
  screen.press(byLabel(screen, 'Edit cell 1-1'));
  await settle();
  screen.type(byLabel(screen, 'Cell 1-1'), 'x');
  screen.key(byLabel(screen, 'Cell 1-1'), 'Tab');
  await settle();
  assert.ok(hasLabel(screen, 'Cell 1-2'), 'Tab went to the next cell');
  assert.equal(plainText(source.getState().doc.blocks[0].rows[1].cells[0].runs), 'x', 'the cell left saved what it held');
  screen.key(byLabel(screen, 'Cell 1-2'), 'Shift+Tab');
  await settle();
  screen.key(byLabel(screen, 'Cell 1-1'), 'Shift+Tab');
  await settle();
  assert.ok(hasLabel(screen, 'Header, column 2'), 'Shift+Tab goes back across the row break');
  screen.key(byLabel(screen, 'Header, column 2'), 'Tab');
  await settle();
  screen.key(byLabel(screen, 'Cell 1-1'), 'Tab');
  await settle();
  screen.key(byLabel(screen, 'Cell 1-2'), 'Tab');
  await settle();
  assert.equal(source.getState().doc.blocks[0].rows.length, 3, 'a row was added');
  assert.ok(hasLabel(screen, 'Cell 2-1'));
});

test('shortcuts: Mod+2 and Mod+0 turn the line, Mod+B marks the selection as the format bar does, Mod+K opens the link panel with the selection', async () => {
  const doc = createDocument({ blocks: [paragraph('Jinshu stores documents', { id: 'p' })] });
  const source = createJinshuSource({ key: 'w3', defaultDoc: doc });
  const { screen, settle } = await mountLive(source);
  screen.press(byLabel(screen, 'Edit block p'));
  await settle();
  screen.selectText(byLabel(screen, 'Edit paragraph'), 14, 23);
  screen.key(byLabel(screen, 'Edit paragraph'), 'Mod+2');
  await settle();
  const block = source.getState().doc.blocks[0];
  assert.deepEqual([block.type, block.level], ['heading', 2]);
  assert.deepEqual(selected(byLabel(screen, 'Edit heading')), [14, 23], 'the selection stays on the words');
  screen.key(byLabel(screen, 'Edit heading'), 'Mod+0');
  await settle();
  assert.equal(source.getState().doc.blocks[0].type, 'paragraph');
  assert.equal(source.getState().history.length, 2, 'one step each');
  screen.key(byLabel(screen, 'Edit paragraph'), 'Mod+B');
  await settle();
  assert.equal(byLabel(screen, 'Edit paragraph').props.inputValue, 'Jinshu stores **documents**');
  assert.deepEqual(source.getState().doc.blocks[0].runs.map(r => [r.text, r.bold === true]), [['Jinshu stores ', false], ['documents', true]]);
  screen.selectText(byLabel(screen, 'Edit paragraph'), 16, 25);
  screen.key(byLabel(screen, 'Edit paragraph'), 'Mod+K');
  await settle();
  assert.equal(byLabel(screen, 'Link text').props.inputValue, 'documents', 'the panel opens holding the selection');
});

test('shortcuts: Mod+/ opens the slash menu; on a line with text it inserts below and the line keeps its text', async () => {
  const doc = createDocument({ blocks: [paragraph('', { id: 'e' }), paragraph('Keep this', { id: 'k' })] });
  const source = createJinshuSource({ key: 'w3', defaultDoc: doc });
  const { screen, settle } = await mountLive(source);
  const menuOpen = () => hasText(screen, 'Choose a block to insert (↑↓ to choose · Enter to insert)');
  screen.press(byLabel(screen, 'Edit block e'));
  await settle();
  screen.key(byLabel(screen, 'Edit paragraph'), 'Mod+/');
  await settle();
  assert.equal(byLabel(screen, 'Edit paragraph').props.inputValue, '/', 'as if `/` were typed');
  assert.ok(menuOpen());
  screen.key(byLabel(screen, 'Edit paragraph'), 'Mod+/');
  await settle();
  assert.ok(!menuOpen(), 'the same keys close it');
  assert.equal(byLabel(screen, 'Edit paragraph').props.inputValue, '');

  screen.press(byLabel(screen, 'Edit block k'));
  await settle();
  screen.key(byLabel(screen, 'Edit paragraph'), 'Mod+/');
  await settle();
  assert.ok(menuOpen());
  screen.key(byLabel(screen, 'Edit paragraph'), 'Enter');
  await settle();
  const blocks = source.getState().doc.blocks;
  assert.deepEqual(blocks.map(x => plainText(x.runs)), ['', 'Keep this', '']);
  assert.equal(blocks[1].id, 'k');
});

// ---------------------------------------------------------------------------------------------
// Line-start rules from a Chinese keyboard, their undo, and links typed in text.

/** The editor on a document of empty paragraphs `ids`; `typeInto` opens one and types `text` in it. */
async function mountBlank(ids, options = {}) {
  const source = createJinshuSource({ key: 'w3', defaultDoc: createDocument({ blocks: ids.map(id => paragraph('', { id })) }), ...options });
  const { screen, settle } = await mountLive(source);
  const field = () => byLabel(screen, 'Edit paragraph');
  const typeInto = async (id, text) => {
    screen.press(byLabel(screen, `Edit block ${id}`));
    await settle();
    screen.type(field(), text);
    await settle();
  };
  const block = id => source.getState().doc.blocks.find(b => b.id === id);
  return { source, screen, settle, field, typeInto, block };
}

test('line-start rules from a Chinese keyboard: full-width marks and the shapes it types work as the half-width ones', async () => {
  const { screen, settle, field, typeInto, block } = await mountBlank(['h', 'q1', 'q2', 'b1', 'b2', 't', 'o', 'c', 'g', 'm']);
  await typeInto('h', '＃＃　标题！');
  assert.deepEqual([block('h').type, block('h').level, plainText(block('h').runs)], ['heading', 2, '标题！'], 'the words keep their own punctuation');
  await typeInto('q1', '＞ 引用');
  assert.equal(block('q1').type, 'quote');
  await typeInto('q2', '》 引用');
  assert.equal(block('q2').type, 'quote');
  assert.equal(byLabel(screen, 'Quote text').props.inputValue, '引用');
  await typeInto('b1', '－ 一项');
  assert.deepEqual([block('b1').type, block('b1').style], ['list', 'bullet']);
  await typeInto('b2', '—— 一项');
  assert.deepEqual([block('b2').type, block('b2').style], ['list', 'bullet']);
  await typeInto('t', '【】 任务');
  assert.deepEqual([block('t').style, block('t').items[0].checked === true], ['task', false]);
  await typeInto('o', '３．　第三');
  assert.deepEqual([block('o').style, block('o').start], ['ordered', 3]);
  await typeInto('c', '···py');
  screen.key(field(), 'Enter');
  await settle();
  assert.deepEqual([block('c').type, block('c').language], ['code', 'py']);
  await typeInto('g', '｜ 周 ｜ 主题 ｜');
  screen.key(field(), 'Enter');
  await settle();
  assert.equal(block('g').type, 'table');
  assert.equal(plainText(block('g').rows[0].cells[1].runs), '主题');
  // Chinese punctuation bounds inline shorthand.
  await typeInto('m', '好，**粗**。');
  screen.blur(field());
  await settle();
  assert.deepEqual(block('m').runs.map(r => [r.text, r.bold === true]), [['好，', false], ['粗', true], ['。', false]]);
});

test('undo a line-start rule: the first undo gives back the paragraph with the marker typed, the second the typing', async () => {
  const { source, screen, settle, field, typeInto, block } = await mountBlank(['h', 'l', 'c']);
  await typeInto('h', '# Title');
  assert.equal(block('h').type, 'heading');
  assert.equal(source.getState().history.length, 2, 'the typing and the change, one step each');
  assert.equal(source.getState().history[1].noteWord.key, '@jinshu.note.turnInto');
  source.undo();
  assert.deepEqual([block('h').type, plainText(block('h').runs)], ['paragraph', '# Title']);
  source.undo();
  assert.equal(plainText(block('h').runs), '');

  await typeInto('l', '－ item');
  assert.equal(block('l').type, 'list');
  source.undo();
  assert.deepEqual([block('l').type, plainText(block('l').runs)], ['paragraph', '－ item'], 'as typed, full-width');

  await typeInto('c', '```js');
  screen.key(field(), 'Enter');
  await settle();
  assert.equal(block('c').type, 'code');
  source.undo();
  assert.deepEqual([block('c').type, plainText(block('c').runs)], ['paragraph', '```js']);
});

test('link on space: a URL followed by a space or Enter becomes a link, punctuation after it stays out, and one undo takes only the link', async () => {
  const { source, screen, settle, field, typeInto, block } = await mountBlank(['a', 'b', 'c', 'd']);
  const linked = id => block(id).runs.filter(r => r.link).map(r => [r.text, r.link]);
  await typeInto('a', 'see https://x.com/a_(b).');
  assert.deepEqual(linked('a'), [], 'no link while the address is typed');
  screen.type(field(), 'see https://x.com/a_(b). ');
  await settle();
  assert.deepEqual(linked('a'), [['https://x.com/a_(b)', 'https://x.com/a_(b)']]);
  assert.equal(plainText(block('a').runs), 'see https://x.com/a_(b). ');
  const text = field().props.inputValue;
  assert.ok(text.includes('](https://x.com/a_(b))'), text);
  assert.deepEqual(selected(field()), [text.length, text.length], 'the caret stays after the space');
  assert.equal(source.getState().history.at(-1).noteWord.key, '@jinshu.note.link');
  source.undo();
  assert.deepEqual(linked('a'), []);
  assert.equal(plainText(block('a').runs), 'see https://x.com/a_(b). ', 'the text stays');

  await typeInto('b', '访问www.example.com。');
  screen.type(field(), '访问www.example.com。 ');
  await settle();
  assert.deepEqual(linked('b'), [['www.example.com', 'https://www.example.com']]);

  await typeInto('c', 'go to https://a.io');
  screen.key(field(), 'Enter');
  await settle();
  assert.deepEqual(linked('c'), [['https://a.io', 'https://a.io']]);
  assert.equal(source.getState().doc.blocks.length, 5, 'Enter still breaks the line');

  await typeInto('d', '`https://x.com`');
  screen.type(field(), '`https://x.com` ');
  await settle();
  assert.deepEqual(linked('d'), [], 'code stays code');
});

const within = (node, ancestor) => {
  for (let p = node; ancestor && p; p = p.parent) if (p === ancestor) return true;
  return false;
};

test('on a fine pointer the marks float beside the selected words and act on them; a collapsed selection hides them', async () => {
  const doc = createDocument({ blocks: [paragraph('Jinshu stores documents as JSON', { id: 'p' })] });
  const source = createJinshuSource({ key: 'w3', defaultDoc: doc });
  const { screen, settle } = await mountLive(source);
  const bubble = () => screen.queryAll(n => n.testId === 'w3-format-bubble')[0];
  const inBubble = label => screen.queryAll(n => labelOf(n) === label && within(n, bubble()))[0];
  screen.press(byLabel(screen, 'Edit block p'));
  await settle();
  const field = () => byLabel(screen, 'Edit paragraph');
  assert.equal(bubble(), undefined, 'a caret alone shows no bar');
  screen.selectText(field(), 14, 23);
  await settle();
  assert.ok(bubble());
  const panel = bubble().parent;
  assert.ok(field().props.anchorName);
  assert.equal(panel.props.anchorTo, `${field().props.anchorName}:selection`, 'placed against the selection, so it follows the field as it scrolls');
  assert.equal(panel.props.anchorArea, 'top', 'above the words, flipping below where there is no room');
  assert.equal(panel.props.noAutoFocus, 1, 'focus stays in the text');
  for (const label of ['Bold', 'Italic', 'Inline code', 'Strikethrough', 'Underline', 'Highlight', 'Link', 'Superscript', 'Subscript']) assert.ok(inBubble(label), label);
  screen.press(inBubble('Bold'));
  await settle();
  assert.equal(field().props.inputValue, 'Jinshu stores **documents** as JSON');
  assert.deepEqual(Array.from(field().props.selectionRequest).slice(1), [16, 25, 1], 'the same words stay selected, in the field\'s one undo step');
  assert.equal(inBubble('Bold').props.ariaPressed, 1, 'it shows which marks are on');
  screen.selectText(field(), 5);
  await settle();
  assert.equal(bubble(), undefined, 'it hides as the selection collapses');
});

test('the bar beside the selection opens the link panel there, offers only what the document holds, and stays off a coarse pointer', async () => {
  const doc = createDocument({ blocks: [paragraph('see the docs here', { id: 'p' })] });
  const { screen, settle } = await mountLive(createJinshuSource({ key: 'w3', defaultDoc: doc, format: 'markdown' }));
  const bubble = () => screen.queryAll(n => n.testId === 'w3-format-bubble')[0];
  const inBubble = label => screen.queryAll(n => labelOf(n) === label && within(n, bubble()))[0];
  screen.press(byLabel(screen, 'Edit block p'));
  await settle();
  const field = () => byLabel(screen, 'Edit paragraph');
  screen.selectText(field(), 8, 12);
  await settle();
  assert.ok(inBubble('Bold'));
  assert.equal(inBubble('Underline'), undefined, 'Markdown holds no underline');
  assert.equal(inBubble('Highlight'), undefined);
  screen.press(inBubble('Link'));
  await settle();
  assert.equal(byLabel(screen, 'Link text').props.inputValue, 'docs');
  assert.equal(screen.queryAll(n => labelOf(n) === 'Link text').length, 1, 'one panel opens, beside the selection');
  assert.ok(bubble(), 'the bar stays while its link panel is open');

  const phone = await mountLive(createJinshuSource({ key: 'w3', defaultDoc: doc }), { pointer: 'coarse', sizeClass: 'compact' });
  phone.screen.press(byLabel(phone.screen, 'Edit block p'));
  await phone.settle();
  phone.screen.selectText(byLabel(phone.screen, 'Edit paragraph'), 8, 12);
  await phone.settle();
  assert.equal(phone.screen.queryAll(n => n.testId === 'w3-format-bubble').length, 0);
  assert.ok(hasLabel(phone.screen, 'Bold'), 'the bottom bar keeps its marks');
});

test('an open list item saves itself alone: a change to another item made meanwhile stays', async () => {
  const doc = createDocument({ blocks: [list('bullet', [listItem('Buy milk', { id: 'i1' }), listItem('Eggs', { id: 'i2' })], { id: 'l' }), paragraph('End', { id: 'z' })] });
  const source = createJinshuSource({ key: 'w3', defaultDoc: doc });
  const { screen, settle } = await mountLive(source);
  screen.press(byLabel(screen, 'Edit item 1'));
  await settle();
  screen.type(byLabel(screen, 'Edit item 1'), 'Buy oat milk');
  // The other change lands before the page has heard of it, so the page saves from the list it last saw.
  const other = { kind: 'external', id: 'sync' };
  assert.deepEqual(source.apply({ batchId: 'x', origin: other, base: source.getState().revision, ops: [{ op: 'edit', id: 'i2', find: 'Eggs', replace: 'Bread' }] }).problems, []);
  screen.key(byLabel(screen, 'Edit item 1'), 'Escape');
  await settle();
  assert.deepEqual(source.getState().doc.blocks[0].items.map(item => plainText(item.runs)), ['Buy oat milk', 'Bread']);
});

test('Enter in an open list item after the page has shown a change to another item keeps the typed line', async () => {
  const doc = createDocument({ blocks: [list('bullet', [listItem('Buy milk', { id: 'i1' }), listItem('Eggs', { id: 'i2' })], { id: 'l' }), paragraph('End', { id: 'z' })] });
  const source = createJinshuSource({ key: 'w3', defaultDoc: doc });
  const { screen, settle } = await mountLive(source);
  screen.press(byLabel(screen, 'Edit item 1'));
  await settle();
  source.apply({ batchId: 'x', origin: { kind: 'external', id: 'sync' }, base: source.getState().revision, ops: [{ op: 'edit', id: 'i2', find: 'Eggs', replace: 'Bread' }] });
  await settle();
  screen.type(byLabel(screen, 'Edit item 1'), 'Buy oat milk');
  screen.key(byLabel(screen, 'Edit item 1'), 'Enter');
  await settle();
  assert.deepEqual(source.getState().doc.blocks[0].items.map(item => plainText(item.runs)), ['Buy oat milk', '', 'Bread']);
  assert.ok(!hasText(screen, 'Someone changed this while you were editing, so your last change was not applied.'));
});

test("the person's own undo does not make their next list edit stale", async () => {
  const doc = createDocument({ blocks: [list('bullet', [listItem('Buy milk', { id: 'i1' }), listItem('Eggs', { id: 'i2' })], { id: 'l' }), paragraph('End', { id: 'z' })] });
  const source = createJinshuSource({ key: 'w3', defaultDoc: doc });
  const { screen, settle } = await mountLive(source);
  screen.press(byLabel(screen, 'Edit item 1'));
  await settle();
  screen.type(byLabel(screen, 'Edit item 1'), 'Buy oat milk');
  screen.key(byLabel(screen, 'Edit item 1'), 'Escape');
  await settle();
  screen.press(byLabel(screen, 'Edit item 2'));
  await settle();
  screen.press(byLabel(screen, 'Undo'));
  await settle();
  assert.deepEqual(source.getState().doc.blocks[0].items.map(item => plainText(item.runs)), ['Buy milk', 'Eggs']);
  screen.type(byLabel(screen, 'Edit item 2'), 'Typed after undo');
  screen.key(byLabel(screen, 'Edit item 2'), 'Enter');
  await settle();
  assert.deepEqual(source.getState().doc.blocks[0].items.map(item => plainText(item.runs)), ['Buy milk', 'Typed after undo', '']);
});

test('a quote saved over a change made after it opened is refused, and the editor says so instead of reverting silently', async () => {
  const doc = createDocument({ blocks: [quote([paragraph('Said', { id: 'q1' })], { id: 'q' }), paragraph('End', { id: 'z' })] });
  const source = createJinshuSource({ key: 'w3', defaultDoc: doc });
  const { screen, settle } = await mountLive(source);
  screen.press(byLabel(screen, 'Edit quote q'));
  await settle();
  screen.type(byLabel(screen, 'Quote text'), 'Said by me');
  const other = { kind: 'external', id: 'sync' };
  source.apply({ batchId: 'x', origin: other, base: source.getState().revision, ops: [{ op: 'edit', id: 'q1', find: 'Said', replace: 'Said elsewhere' }] });
  await settle();
  assert.ok(!hasText(screen, 'Someone changed this while you were editing, so your last change was not applied.'));
  screen.key(byLabel(screen, 'Quote text'), 'Escape');
  await settle();
  assert.equal(plainText(source.getState().doc.blocks[0].blocks[0].runs), 'Said elsewhere', 'the other change is not written over');
  assert.ok(hasText(screen, 'Someone changed this while you were editing, so your last change was not applied.'));
  // An edit elsewhere landing does not take the notice away.
  screen.press(byLabel(screen, 'Edit block z'));
  await settle();
  screen.type(byLabel(screen, 'Edit paragraph'), 'The end');
  screen.key(byLabel(screen, 'Edit paragraph'), 'Escape');
  await settle();
  assert.equal(plainText(source.getState().doc.blocks[1].runs), 'The end');
  assert.ok(hasText(screen, 'Someone changed this while you were editing, so your last change was not applied.'));
  pressText(screen, 'Dismiss');
  await settle();
  assert.ok(!hasText(screen, 'Someone changed this while you were editing, so your last change was not applied.'));
});

test('mobile dock, pointerAxis, dynamic readOnly, and formula minus', async () => {
  const draftPhone = await renderExample('JinshuEditor/JinshuEditor', 'Draft');
  const draftRoot = draftPhone.getByTestId('draft');
  assert.equal(draftRoot.props.pointerAxis, 'none', 'root pointer listener yields both scroll axes on touch');
  assert.ok(draftPhone.queryAll(n => n.tag === 'text' && n.text === 'lim').length > 0, 'Draft showcase includes the display formula');
  const minuses = draftPhone.queryAll(n => n.tag === 'text' && n.text === '+').map(n => n.parent);
  assert.ok(minuses.length >= 2 && minuses.every(n => n.props.position === 'relative'), 'minus box anchors its absolute glyph');

  const idleFooter = draftRoot.children.at(-1);
  assert.equal(idleFooter.props.position, 'fixed', 'compact phone pins the active dock to the page bottom');
  assert.equal(idleFooter.props.insetBottom ?? idleFooter.props.bottom, 0);

  // Toggling readOnly true -> false registers the dock dynamically so the desktop toolbar appears.
  let ro = true;
  const lockedSource = createJinshuSource({
    key: 'w3',
    defaultDoc: createDocument({ blocks: [paragraph('Hello', { id: 'p' })] }),
    getVersion: async () => ({ version: 'v1', readOnly: ro }),
  });
  await lockedSource.refresh();
  const mounted = await mountLive(lockedSource);
  assert.equal(labeled(mounted.screen, 'Document toolbar').length, 0, 'locked at mount');
  ro = false;
  await lockedSource.refresh();
  await mounted.settle();
  assert.equal(labeled(mounted.screen, 'Document toolbar').length, 1, 'unlocking registers and floats the dock');
});

test('draft lifecycle: kept container children, atomic Enter split with atoms, Undo sync, channel Save flush, and Markdown table cells', async () => {
  // J-01: opening and closing a quote/callout that holds only a list must NOT delete the block or inject a ghost paragraph.
  const containerDoc = createDocument({
    blocks: [
      quote([list('bullet', [listItem('Kept item', { id: 'li1' })], { id: 'ql' })], { id: 'q' }),
      callout('info', [list('bullet', [listItem('Callout item', { id: 'cli1' })], { id: 'cl' })], { id: 'c' }),
      codeBlock('', { language: 'ts', filename: 'empty.ts', id: 'k' }),
    ],
  });
  const containerSource = createJinshuSource({ key: 'w3', defaultDoc: containerDoc, format: 'markdown' });
  const cMount = await mountLive(containerSource);
  cMount.screen.press(byLabel(cMount.screen, 'Edit quote q'));
  await cMount.settle();
  cMount.screen.blur(byLabel(cMount.screen, 'Quote text'));
  await cMount.settle();
  cMount.screen.press(byLabel(cMount.screen, 'Edit callout c'));
  await cMount.settle();
  pressText(cMount.screen, 'Done');
  await cMount.settle();
  assert.deepEqual(containerSource.getState().doc.blocks.map(b => b.id), ['q', 'c', 'k'], 'non-paragraph containers survive open+close');
  assert.equal(containerSource.getState().doc.blocks[0].blocks.length, 1, 'no ghost empty paragraph injected');
  assert.equal(containerSource.getState().doc.blocks[0].blocks[0].type, 'list');

  // J-02: Enter split preserves InlineAtom after caret and records one atomic undo batch.
  const atomDoc = createDocument({
    blocks: [paragraph([{ text: 'Hello ' }, { inline: 'x-app-mention', version: 1, id: 'at1', fallback: '@Ada', attributes: { userId: 'u1' } }], { id: 'p1' })],
  });
  const atomSource = createJinshuSource({ key: 'w3', defaultDoc: atomDoc });
  const aMount = await mountLive(atomSource);
  aMount.screen.press(byLabel(aMount.screen, 'Edit block p1'));
  await aMount.settle();
  const pField = () => byLabel(aMount.screen, 'Edit paragraph');
  aMount.screen.selectText(pField(), 5);
  await aMount.settle();
  aMount.screen.key(pField(), 'Enter');
  await aMount.settle();
  const splitBlocks = atomSource.getState().doc.blocks;
  assert.equal(splitBlocks.length, 2);
  assert.equal(splitBlocks[1].runs.find(r => r.inline === 'x-app-mention')?.attributes?.userId, 'u1', 'atom preserved across Enter split');
  atomSource.undo();
  await aMount.settle();
  assert.equal(atomSource.getState().doc.blocks.length, 1, 'one Undo restores the unsplit paragraph');
  assert.equal(plainText(atomSource.getState().doc.blocks[0].runs), 'Hello @Ada');

  // J-03: Undo while a field is open refreshes draftText and blurring does not overwrite the undo.
  const undoSource = createJinshuSource({ key: 'w3', defaultDoc: createDocument({ blocks: [paragraph('alpha', { id: 'p1' })] }) });
  const uMount = await mountLive(undoSource);
  uMount.screen.press(byLabel(uMount.screen, 'Edit block p1'));
  await uMount.settle();
  uMount.screen.selectText(byLabel(uMount.screen, 'Edit paragraph'), 0, 5);
  await uMount.settle();
  uMount.screen.press(byLabel(uMount.screen, 'Bold'));
  await uMount.settle();
  assert.equal(byLabel(uMount.screen, 'Edit paragraph').props.inputValue, '**alpha**');
  uMount.screen.press(byLabel(uMount.screen, 'Undo'));
  await uMount.settle();
  assert.equal(byLabel(uMount.screen, 'Edit paragraph').props.inputValue, 'alpha', 'open field syncs with Undo');
  uMount.screen.blur(byLabel(uMount.screen, 'Edit paragraph'));
  await uMount.settle();
  assert.equal(undoSource.getState().doc.blocks[0].runs[0].bold, undefined, 'blurring after Undo does not re-apply stale draft');

  // J-04 & J-13 & J-16: Channel Save flushes open code block draft; Markdown table cell normalizes newlines; Chinese em-dash + full-width space starts a bullet list.
  const savedTexts = [];
  const saveSource = createJinshuSource({
    key: 'w3',
    defaultDoc: createDocument({
      blocks: [
        codeBlock('const a = 1;', { language: 'ts', id: 'k1' }),
        table(['Col'], [['old']], { id: 't1' }),
        paragraph('', { id: 'p2' }),
      ],
    }),
    format: 'markdown',
    save: async ({ text }) => {
      savedTexts.push(text);
      return { status: 'saved', version: 'v2' };
    },
  });
  const sMount = await mountLive(saveSource);
  pressText(sMount.screen, 'Edit');
  await sMount.settle();
  const codeInput = sMount.screen.queryAll(n => n.tag === 'textarea' && n.props.inputValue === 'const a = 1;')[0];
  sMount.screen.type(codeInput, 'const a = 2;');
  await sMount.settle();
  pressText(sMount.screen, 'Save');
  await sMount.settle();
  assert.ok(savedTexts.at(-1)?.includes('const a = 2;'), 'channel Save flushes unblurred CodeBlockEditor draft');

  const cellBtn = byLabel(sMount.screen, 'Edit cell 1-1');
  sMount.screen.press(cellBtn);
  await sMount.settle();
  const cellField = () => sMount.screen.queryAll(n => n.tag === 'textarea' && (n.props.inputValue === 'old' || n.props.inputValue === 'line1\nline2'))[0];
  sMount.screen.type(cellField(), 'line1\nline2');
  await sMount.settle();
  sMount.screen.blur(cellField());
  await sMount.settle();
  assert.equal(plainText(saveSource.getState().doc.blocks[1].rows[1].cells[0].runs), 'line1 line2', 'Markdown table cell normalizes multiline text');

  sMount.screen.press(byLabel(sMount.screen, 'Edit block p2'));
  await sMount.settle();
  sMount.screen.type(byLabel(sMount.screen, 'Edit paragraph'), '——\u3000项目');
  await sMount.settle();
  assert.equal(saveSource.getState().doc.blocks[2].type, 'list', 'em-dash + full-width space triggers bullet list');
});

test('inline markdown, regex atom preservation, URL auto-linking, duplicate atom IDs, and CJK spacing', async () => {
  const { toggleMarkAt, splitAt, linkAt, urlEndingAt, SHORTHAND_MARKS } = await import('./inlineMarkdown.ts');
  const { applyOps } = await import('../schema/ops.ts');

  // J-06 & J-07: toggleMarkAt ignores operators & code spans, trims whitespace before checking, handles surrogate pairs, and wraps multiline cleanly.
  assert.equal(toggleMarkAt('a * b * c', { start: 4, end: 4 }, '*', 'PH').text, 'a * *b* * c');
  assert.equal(toggleMarkAt('x == y && z == w', { start: 7, end: 7 }, '==', 'PH').text, 'x == y ==PH==&& z == w');
  assert.equal(toggleMarkAt('`*` *italic*', { start: 6, end: 6 }, '*', 'PH').text, '`*` italic');
  assert.equal(toggleMarkAt(' **foo** ', { start: 0, end: 9 }, '**', 'PH').text, ' foo ');
  assert.equal(toggleMarkAt('𝟙𝟚𝟛', { start: 2, end: 2 }, '**', 'PH').text, '**𝟙𝟚𝟛**');
  const multi = toggleMarkAt('hello\nworld', { start: 0, end: 11 }, '**', 'PH');
  assert.equal(multi.text, '**hello**\n**world**');
  assert.equal(toggleMarkAt(multi.text, { start: 3, end: 3 }, '**', 'PH').text, 'hello\n**world**');

  // J-06: splitAt produces no ghost '****' on nested mark edges and preserves marks across non-collapsed selections.
  assert.deepEqual(splitAt('*italic **and bold***', { start: 18, end: 18 }, SHORTHAND_MARKS), ['*italic **and bold***', '']);
  assert.deepEqual(splitAt('***abc***', { start: 3, end: 3 }, SHORTHAND_MARKS), ['', '***abc***']);
  assert.deepEqual(splitAt('**a *b***', { start: 6, end: 6 }, SHORTHAND_MARKS), ['**a *b***', '']);
  assert.deepEqual(splitAt('**ab** **cd**', { start: 3, end: 10 }, SHORTHAND_MARKS), ['**a**', '**d**']);

  // J-07 & J-08: linkAt preserves outer whitespace and escapes unbalanced parens; urlEndingAt strips paired closing marks and urlLinkOp links the right bare URL.
  const site = ['ht', 'tps://x.dev'].join('');
  assert.equal(linkAt('see word here', { start: 4, end: 9 }, `${site}/a b)`, '').text, `see [word](${site}/a%20b%29) here`);
  assert.deepEqual(urlEndingAt(`~~${site}~~`, site.length + 4), { start: 2, end: 2 + site.length, href: site });
  assert.deepEqual(urlEndingAt(`==${site}==`, site.length + 4), { start: 2, end: 2 + site.length, href: site });
  const linkSource = createJinshuSource({
    key: 'w3',
    defaultDoc: createDocument({ blocks: [paragraph([{ text: '官网', link: site }, { text: ` ${site}, and ${site}` }], { id: 'p1' })] }),
  });
  const lMount = await mountLive(linkSource);
  lMount.screen.press(byLabel(lMount.screen, 'Edit block p1'));
  await lMount.settle();
  const lf = () => byLabel(lMount.screen, 'Edit paragraph');
  const initVal = lf().props.inputValue;
  const firstBareEnd = initVal.indexOf(`, and ${site}`);
  lMount.screen.type(lf(), initVal.slice(0, firstBareEnd) + ' ' + initVal.slice(firstBareEnd));
  await lMount.settle();
  const runsAfterLink = linkSource.getState().doc.blocks[0].runs;
  assert.equal(runsAfterLink.filter(r => r.link === site).length, 2, 'first bare URL linked despite earlier markdown link to same href');
  assert.ok(!runsAfterLink.at(-1).link, 'trailing second bare URL left untouched');

  // J-05: Regex Find & Replace preserves InlineMath and InlineAtom inside $1 / $&.
  const regexSource = createJinshuSource({
    key: 'w3',
    defaultDoc: createDocument({
      blocks: [
        paragraph(
          [
            { text: '定理：设 ' },
            { math: 'x > 0' },
            { text: ' 且见 ' },
            { inline: 'x-app-mention', version: 1, id: 'at9', fallback: '@Ada', attributes: { uid: '9' } },
          ],
          { id: 'pr' },
        ),
      ],
    }),
  });
  const rMount = await mountLive(regexSource);
  rMount.screen.press(byLabel(rMount.screen, 'Find and replace'));
  await rMount.settle();
  rMount.screen.press(byLabel(rMount.screen, 'Replace row'));
  await rMount.settle();
  rMount.screen.press(byLabel(rMount.screen, 'Regular expression'));
  await rMount.settle();
  rMount.screen.type(byLabel(rMount.screen, 'Find text'), '定理：(.*)');
  rMount.screen.type(byLabel(rMount.screen, 'Replace with'), '【定理】$1');
  await rMount.settle();
  rMount.screen.press(byLabel(rMount.screen, 'Replace all'));
  await rMount.settle();
  const replacedRuns = regexSource.getState().doc.blocks[0].runs;
  assert.ok(replacedRuns.some(r => 'math' in r && r.math === 'x > 0'), 'InlineMath preserved in regex $1');
  assert.ok(replacedRuns.some(r => 'inline' in r && r.attributes?.uid === '9'), 'InlineAtom preserved in regex $1');

  // J-14: applyOps insert mints deterministic unique atom IDs in resolved ops without mutating existing block's atom ID.
  const origDoc = createDocument({
    blocks: [paragraph([{ text: 'Hi ' }, { inline: 'x-app-mention', version: 1, id: 'at-keep', fallback: '@Ada', attributes: {} }], { id: 'p0' })],
  });
  const dupRes = applyOps(origDoc, [
    { op: 'insert', at: { before: 'p0' }, blocks: [paragraph([{ text: 'Copy ' }, { inline: 'x-app-mention', version: 1, id: 'at-keep', fallback: '@Ada', attributes: {} }])] },
  ]);
  const copyAtomId = dupRes.doc.blocks[0].runs.find(r => 'inline' in r).id;
  const origAtomId = dupRes.doc.blocks[1].runs.find(r => 'inline' in r).id;
  assert.equal(origAtomId, 'at-keep', 'original block keeps its atom ID even when duplicate inserts before it');
  assert.notEqual(copyAtomId, 'at-keep', 'inserted copy gets a fresh atom ID');
  assert.equal(dupRes.ops[0].blocks[0].runs.find(r => 'inline' in r).id, copyAtomId, 'resolvedOps carries the exact minted atom ID for replay');

});

test('navigation anchors, outline active heading, focusMode blur & columns formatting, and nested list blocks', async () => {
  // J-09 & J-11: BlockEditors carry scoped blockElementIds, ListBlockEditor renders non-list child blocks, and Enter splits at caret.
  const richDoc = createDocument({
    blocks: [
      heading(2, 'Section One', { id: 'h1' }),
      list(
        'bullet',
        [
          listItem('HelloWorld', {
            id: 'li1',
            blocks: [codeBlock('const nested = 42;', { language: 'ts', id: 'li-code' })],
          }),
        ],
        { id: 'l1' },
      ),
      columns(
        [
          { id: 'c1', blocks: [heading(2, 'Col Heading', { id: 'ch2' }), paragraph('col text', { id: 'cp1' })] },
          { id: 'c2', blocks: [paragraph('right', { id: 'cp2' })] },
        ],
        { id: 'cols1' },
      ),
    ],
  });
  const source = createJinshuSource({ key: 'w3', defaultDoc: richDoc });
  const { screen, settle } = await mountLive(source);
  assert.ok(hasText(screen, 'const nested = 42;'), 'ListBlockEditor renders non-list child blocks inside list items');
  assert.ok(screen.queryAll(n => String(n.props.elementId ?? n.props.id ?? '').endsWith('-b-l1')).length > 0, 'list editor carries -b- anchor ID');
  assert.ok(screen.queryAll(n => String(n.props.elementId ?? n.props.id ?? '').endsWith('-b-li1')).length > 0, 'list item carries -b- anchor ID');
  assert.ok(screen.queryAll(n => String(n.props.elementId ?? n.props.id ?? '').endsWith('-b-cols1')).length > 0, 'columns editor carries -b- anchor ID');

  // J-11: Enter splits a list item at the caret position rather than appending an empty item.
  screen.press(byLabel(screen, 'Edit item 1'));
  await settle();
  const itemField = () => byLabel(screen, 'Edit item 1');
  screen.selectText(itemField(), 5, 5);
  await settle();
  screen.key(itemField(), 'Enter');
  await settle();
  const listItems = source.getState().doc.blocks[1].items;
  assert.deepEqual(listItems.map(it => plainText(it.runs)), ['Hello', 'World'], 'list item split cleanly at caret');

  // J-09 & J-10: Scroll visibility updates nav.activeHeadingId; focusMode keeps Columns undimmed, enables inline Bold, and un-dims on blur.
  const focusScreen = await renderPage(
    linked => `import { useView } from '@lingxia/view';
import { JinshuEditor, useJinshuNav } from ${JSON.stringify(`${linked}/src/index`)};
export function render() {
  const { actions } = useView();
  const nav = useJinshuNav();
  return (
    <page>
      <text>{'active:' + String(nav.state.activeHeadingId)}</text>
      <scroll data-testid="scroll" onVisibleChange={nav.onVisibleChange}>
        {actions?.syncDoc ? <JinshuEditor channel={actions.syncDoc} docKey="w3" nav={nav} focusMode confirmLeave={false} data-testid="fm" /> : <view />}
      </scroll>
    </page>
  );
}
`,
    { env: desk, channels: { syncDoc: (params, channel) => source.serve(params, channel) } },
  );
  await focusScreen.settle();

  const [firstRow] = focusScreen.queryAll(n => /^jinshu-.+-r-h1$/.test(String(n.props.elementId ?? n.props.id ?? '')));
  const rowPrefix = String(firstRow.props.elementId ?? firstRow.props.id).replace(/h1$/, '');
  focusScreen.visible(focusScreen.getByTestId('scroll'), [{ id: `${rowPrefix}h1`, ratio: 1, top: 0 }]);
  await focusScreen.settle();
  assert.ok(hasText(focusScreen, 'active:h1'), 'visible heading updates nav.state.activeHeadingId in editor');

  const dimmedIds = () =>
    focusScreen
      .queryAll(n => /^jinshu-.*-r-/.test(String(n.props.elementId ?? '')) && n.props.opacity !== undefined && n.props.opacity < 1)
      .map(n => String(n.props.elementId).replace(/^.*-r-/, ''));
  assert.deepEqual(dimmedIds(), [], 'nothing dimmed at rest');

  focusScreen.press(byLabel(focusScreen, 'Edit column block cp1'));
  await focusScreen.settle();
  assert.deepEqual(dimmedIds(), ['h1', 'l1'], 'focusMode dims only non-active top-level blocks, keeping Columns undimmed');
  const colField = () => byLabel(focusScreen, 'Edit paragraph in column');
  focusScreen.selectText(colField(), 0, 3);
  await focusScreen.settle();
  const boldBtn = byLabel(focusScreen, 'Bold');
  assert.notEqual(boldBtn.props.ariaDisabled, 1, 'bottom format bar Bold is enabled for open column paragraph');
  focusScreen.press(boldBtn);
  await focusScreen.settle();
  assert.equal(colField().props.inputValue, '**col** text', 'format bar Bold formats text inside ColumnsBlockEditor');

  focusScreen.blur(colField());
  await focusScreen.settle();
  assert.deepEqual(dimmedIds(), [], 'blurring column editor clears activeId and un-dims all blocks');
});

test('open block editors sync untouched drafts on undo/external edits without clobbering, and refuse stale base on concurrent dirty edits', async () => {
  const doc = createDocument({
    blocks: [
      codeBlock('const x = 1;', { id: 'c1', language: 'ts' }),
      table(['Name'], [['Alice']], { id: 't1' }),
      columns(
        [
          [paragraph('column draft', { id: 'cp1' })],
          [mathBlock('a + b', { id: 'cm1' })],
        ],
        { id: 'cols1' },
      ),
    ],
  });
  const source = createJinshuSource({ key: 'w3', defaultDoc: doc });
  const { screen, settle } = await mountLive(source);
  const directApply = (id, ops) =>
    source.apply({
      batchId: id,
      origin: { kind: 'human', id: 'peer' },
      base: source.getState().revision,
      mode: 'direct',
      ops,
    });

  // 1. Open CodeBlockEditor untouched -> direct external edit & undo -> open textarea reflects both and Done does not clobber.
  screen.press(byLabel(screen, 'Edit'));
  await settle();
  const codeField = () => byLabel(screen, 'Code');
  assert.equal(codeField().props.inputValue, 'const x = 1;');
  directApply('ext-c1', [{ op: 'update', id: 'c1', attributes: { code: 'const x = 2;' } }]);
  await settle();
  assert.equal(codeField().props.inputValue, 'const x = 2;', 'open untouched CodeBlockEditor reflects external update');
  source.undo();
  await settle();
  assert.equal(codeField().props.inputValue, 'const x = 1;', 'open untouched CodeBlockEditor reflects undo');
  directApply('ext-c2', [{ op: 'update', id: 'c1', attributes: { code: 'const x = 3;' } }]);
  await settle();
  screen.press(byLabel(screen, 'Done'));
  await settle();
  assert.equal(source.getState().doc.blocks[0].code, 'const x = 3;', 'closing untouched CodeBlockEditor preserves external update');

  // 2. Open TableBlockEditor cell untouched -> direct update & blur -> keeps external update without clobbering.
  screen.press(byLabel(screen, 'Edit cell 1-1'));
  await settle();
  const cellField = () => byLabel(screen, 'Cell 1-1');
  assert.equal(cellField().props.inputValue, 'Alice');
  directApply('ext-t1', [{ op: 'replace', id: 't1', blocks: [table(['Name'], [['Bob']], { id: 't1' })] }]);
  await settle();
  assert.equal(cellField().props.inputValue, 'Bob', 'open untouched table cell reflects external update');
  screen.blur(cellField());
  await settle();
  assert.equal(plainText(source.getState().doc.blocks[1].rows[1].cells[0].runs), 'Bob', 'blurring untouched table cell keeps external update');

  // 3. Open ColumnsBlockEditor paragraph (after bold edit + Undo while still open) & MathBlockEditor untouched -> sync cleanly.
  screen.press(byLabel(screen, 'Edit column block cp1'));
  await settle();
  const colField = () => byLabel(screen, 'Edit paragraph in column');
  assert.equal(colField().props.inputValue, 'column draft');
  screen.selectText(colField(), 0, 6);
  await settle();
  screen.press(byLabel(screen, 'Bold'));
  await settle();
  assert.equal(colField().props.inputValue, '**column** draft');
  screen.press(byLabel(screen, 'Undo'));
  await settle();
  assert.equal(colField().props.inputValue, 'column draft', 'open column paragraph reflects toolbar Undo immediately');
  screen.blur(colField());
  await settle();
  assert.equal(plainText(source.getState().doc.blocks[2].columns[0].blocks[0].runs), 'column draft', 'blurring after Undo does not re-apply undone text');

  screen.press(byLabel(screen, 'Edit column block cm1'));
  await settle();
  const mathField = () => byLabel(screen, 'Edit math');
  assert.equal(mathField().props.inputValue, 'a + b');
  directApply('ext-m1', [{ op: 'update', id: 'cm1', attributes: { latex: 'x^2 + y^2' } }]);
  await settle();
  assert.equal(mathField().props.inputValue, 'x^2 + y^2', 'open untouched MathBlockEditor reflects external update');
  screen.blur(mathField());
  await settle();
  assert.equal(source.getState().doc.blocks[2].columns[1].blocks[0].latex, 'x^2 + y^2');

  // 4. Dirty edit in open CodeBlockEditor concurrent with external edit carries stale base so source refuses silent overwrite.
  screen.press(byLabel(screen, 'Edit'));
  await settle();
  screen.type(codeField(), 'const x = 99;');
  await settle();
  directApply('ext-c3', [{ op: 'update', id: 'c1', attributes: { code: 'const x = 42;' } }]);
  await settle();
  screen.press(byLabel(screen, 'Done'));
  await settle();
  assert.equal(source.getState().doc.blocks[0].code, 'const x = 42;', 'concurrent direct edit is not silently clobbered by stale open code draft');
});

test('ColumnsBlockEditor supports Mod+K link insertion with selected text prefill and HTML/Markdown paste', async () => {
  const testHref = ['ht', 'tps://x.dev'].join('');
  const doc = createDocument({
    blocks: [
      columns([[paragraph('read the guide now', { id: 'cp1' })], [paragraph('right side', { id: 'cp2' })]], { id: 'cols1' }),
    ],
  });
  const source = createJinshuSource({ key: 'w3', defaultDoc: doc });
  const { screen, settle } = await mountLive(source);

  screen.press(byLabel(screen, 'Edit column block cp1'));
  await settle();
  const colField = () => byLabel(screen, 'Edit paragraph in column');
  screen.selectText(colField(), 9, 14);
  await settle();
  screen.key(colField(), 'Mod+K');
  await settle();
  assert.equal(byLabel(screen, 'Link text').props.inputValue, 'guide', 'Mod+K inside column prefills selected text');
  screen.type(byLabel(screen, 'Link address'), testHref);
  await settle();
  const confirmInsert = () =>
    screen.queryAll(n => n.tag === 'button' && labelOf(n) === 'Insert' && n.props.enabled !== 0 && (n.children ?? []).some(c => c.tag === 'text'))[0];
  screen.press(confirmInsert());
  await settle();
  assert.equal(colField().props.inputValue, `read the [guide](${testHref}) now`);

  // Rich single-paragraph HTML paste inside column preserves marks in place.
  screen.press(byLabel(screen, 'Edit column block cp2'));
  await settle();
  const rightField = () => byLabel(screen, 'Edit paragraph in column');
  const inlineHtml = '<meta charset="utf-8"><b>very</b> <em>clear</em> ';
  const resInline = screen.paste(rightField(), { text: 'very clear ', html: inlineHtml, selection: { start: 0, end: 0 } });
  assert.equal(resInline.prevented, true);
  await settle();
  assert.equal(rightField().props.inputValue, '**very** *clear*right side');

  // Multi-block Markdown paste inside column splits into column child blocks in one undo step.
  const resBlocks = screen.paste(rightField(), {
    text: 'First col line\n\n- bullet a\n- bullet b',
    selection: { start: 0, end: rightField().props.inputValue.length },
  });
  assert.equal(resBlocks.prevented, true);
  await settle();
  const col2Blocks = source.getState().doc.blocks[0].columns[1].blocks;
  assert.deepEqual(
    col2Blocks.map(b => b.type),
    ['paragraph', 'list'],
    'multi-block paste inside column populates column child blocks',
  );
  assert.equal(plainText(col2Blocks[0].runs), 'First col line');
});

test('a scrollable editor reveals a toolbar insert without issuing a list command during render', async () => {
  const source = createJinshuSource({ key: 'w3', defaultDoc: lessonDoc() });
  const { screen, settle } = await mountLive(source, desk, 'scrollable');
  screen.press(byLabel(screen, 'Insert Table'));
  await settle();
  screen.press(byLabel(screen, 'Insert a table, 3 by 3'));
  // The reveal is a move the handle asks for once, on the render the insert causes.
  const { listScroll, listCount } = screen.getByTestId('w3-blocks').props;
  await settle();
  assert.equal(source.getState().doc.blocks.at(-1).type, 'table');
  const request = typeof listScroll === 'string' ? JSON.parse(listScroll) : listScroll;
  assert.equal(request?.index, listCount - 2, 'the inserted table precedes the trailing space');
});

test('touch: both table entry points wait for confirmation and count the header in the selected rows', async () => {
  const source = createJinshuSource({ key: 'w3', defaultDoc: lessonDoc() });
  const { screen, settle } = await mountLive(source, { sizeClass: 'compact', pointer: 'coarse', viewport: { width: 346, height: 800 } });
  screen.press(screen.getByTestId('w3-toolbar-add'));
  await settle();
  pressText(screen, 'Table');
  await settle();
  screen.press(byLabel(screen, 'Cancel'));
  await settle();
  assert.equal(source.getState().doc.blocks.length, 4);
  screen.press(byLabel(screen, 'Edit block p1'));
  await settle();
  screen.press(screen.getByTestId('w3-quick-table'));
  await settle();
  assert.equal(source.getState().doc.blocks.length, 4);
  screen.press(byLabel(screen, 'Select 5 rows and 4 columns'));
  await settle();
  assert.equal(source.getState().doc.blocks.length, 4);
  screen.press(byLabel(screen, 'Select 4 rows and 2 columns'));
  await settle();
  screen.press(labeled(screen, 'Insert').at(-1));
  await settle();
  const inserted = source.getState().doc.blocks[2];
  assert.equal(inserted.type, 'table');
  assert.equal(inserted.rows.length, 4);
  assert.ok(inserted.rows.every(row => row.cells.length === 2));
  pressText(screen, 'Add row');
  await settle();
  assert.equal(source.getState().doc.blocks[2].rows.length, 5);
});

test('desktop: mouse and keyboard preview table dimensions, Escape cancels, and + inserts the chosen grid', async () => {
  const source = createJinshuSource({ key: 'w3', defaultDoc: lessonDoc() });
  const { screen, settle } = await mountLive(source);
  screen.press(byLabel(screen, 'Insert Table'));
  await settle();
  screen.fire(byLabel(screen, 'Insert a table, 4 by 2'), 'onPointerEnter');
  await settle();
  assert.ok(hasText(screen, '4 rows × 2 columns'));
  screen.focus(byLabel(screen, 'Insert a table, 5 by 3'), { visible: true });
  await settle();
  assert.ok(hasText(screen, '5 rows × 3 columns'));
  assert.equal(screen.escape(), true);
  await settle();
  assert.equal(source.getState().doc.blocks.length, 4);
  screen.press(screen.getByTestId('w3-toolbar-add'));
  await settle();
  screen.press(byLabel(screen, 'Insert a table, 4 by 2'));
  await settle();
  const inserted = source.getState().doc.blocks.at(-1);
  assert.equal(inserted.rows.length, 4);
  assert.ok(inserted.rows.every(row => row.cells.length === 2));
});


// ---------------------------------------------------------------------------------------------
// Selecting and editing media.

const phone = { pointer: 'coarse', sizeClass: 'compact' };
const findIn = (node, test) => {
  const out = [];
  const walk = n => {
    if (test(n)) out.push(n);
    n.children.forEach(walk);
  };
  walk(node);
  return out;
};
const selectionBar = screen => screen.queryAll(n => n.testId === 'w3-selection-bar')[0] ?? null;
/** The bar's controls in order, by name: what an icon-only one is labeled, else the words it shows. */
const barWords = screen =>
  findIn(selectionBar(screen), n => Boolean(n.props.onClick)).map(n => labelOf(n) ?? findIn(n, t => t.tag === 'text' && Boolean(t.text)).map(t => t.text).join(''));
/** The words the bar shows: an icon-only control shows none. */
const barText = screen => findIn(selectionBar(screen), n => n.tag === 'text' && Boolean(n.text)).map(n => n.text);
const insideRow = (node, id) => {
  for (let at = node; at; at = at.parent) if (String(at.props.elementId ?? '').endsWith(`-r-${id}`)) return true;
  return false;
};
const mediaDoc = () =>
  createDocument({
    blocks: [
      paragraph('Intro', { id: 'p' }),
      image('https://cdn.example/a.png', { id: 'img', alt: 'A chart', width: 4, height: 3 }),
      video('https://cdn.example/v.mp4', { id: 'v', caption: 'Lecture' }),
      audio('https://cdn.example/a.mp3', { id: 'a', title: 'Recap' }),
      fileBlock('https://cdn.example/notes.pdf', 'notes.pdf', { id: 'f' }),
      columns([{ id: 'c1', blocks: [image('https://cdn.example/b.png', { id: 'ci', alt: 'Inset' })] }, { id: 'c2', blocks: [paragraph('Right', { id: 'r' })] }], { id: 'cols' }),
      paragraph('End', { id: 'e' }),
    ],
  });
const withMedia = (options = {}) => createJinshuSource({ key: 'w3', defaultDoc: mediaDoc(), media: { pick: async () => null, upload: async file => ({ src: `https://cdn.example/${file.name}` }) }, ...options });

test('phone: the first tap anywhere on media selects it, a columns child too, and its labeled bar takes the dock', async () => {
  const { screen, settle } = await mountLive(withMedia(), phone);
  const expected = {
    'Image: A chart': ['Replace', 'Small', 'Medium', 'Full width', 'Delete', 'More'],
    'Video: Lecture': ['Replace', 'Delete', 'More'],
    'Audio: Recap': ['Replace', 'Delete', 'More'],
    'File: notes.pdf': ['Replace', 'Attachment', 'Inline', 'Delete', 'More'],
    'Image: Inset': ['Select the Columns', 'Replace', 'Small', 'Medium', 'Full width', 'Delete', 'More'],
  };
  assert.equal(selectionBar(screen), null);
  for (const [name, words] of Object.entries(expected)) {
    // One target over the whole block: a video's play badge, an audio's toggle and a file's Open are under it.
    screen.press(byLabel(screen, name));
    await settle();
    assert.deepEqual(barWords(screen), words, name);
    assert.ok(!hasLabel(screen, name), `${name}: once selected, the cover is gone and its own controls take taps`);
  }
  assert.ok(!insideRow(selectionBar(screen), 'cols'), 'docked at the bottom, not under the block');
  // With choices in the dock, Replace keeps only its word and Delete only its icon; More is pinned outside the part that scrolls.
  assert.deepEqual(barText(screen), ['Columns', 'Image', 'Replace', 'Small', 'Medium', 'Full width', 'More']);
  const replace = findIn(selectionBar(screen), n => labelOf(n) === 'Replace' && Boolean(n.props.onClick))[0];
  assert.equal(findIn(replace, n => n.tag === 'vector' || n.tag === 'image').length, 0, 'no icon beside the word');
  const scrolled = findIn(selectionBar(screen), n => n.tag === 'scroll');
  assert.equal(scrolled.length, 1);
  const more = findIn(selectionBar(screen), n => n.props.onClick && findIn(n, t => t.text === 'More').length > 0)[0];
  assert.ok(more && findIn(scrolled[0], n => n === more).length === 0, 'More stays outside the scroll');
  assert.ok(findIn(scrolled[0], n => labelOf(n) === 'Replace').length === 1 && findIn(scrolled[0], n => labelOf(n) === 'Delete').length === 1);
  const [path] = findIn(selectionBar(screen), n => n.props.role === 'list');
  assert.ok(findIn(scrolled[0], n => n === path).length === 0, 'the path never scrolls away with the actions');
  assert.ok(!pathSharesRow(path, scrolled[0]), 'and sits on its own line above them');
  assert.ok(!hasLabel(screen, 'Edit paragraph'), 'no text field opened');
  assert.ok(!hasLabel(screen, 'Deselect'));
  assert.ok(!hasText(screen, 'Type here'));
});

/** Whether the path and a control sit side by side: their nearest common container lays out a row. */
const pathSharesRow = (path, control) => {
  let at = path.parent;
  while (at && findIn(at, n => n === control).length === 0) at = at.parent;
  return at?.props.flexDirection === 'row';
};
const current = screen => findIn(selectionBar(screen), n => n.props['aria-current'] === 'location' || n.props.ariaCurrent === 'location').map(n => n.text);
const pathOf = screen => {
  const [path] = findIn(selectionBar(screen), n => n.props.role === 'list');
  return path ? findIn(path, n => n.tag === 'text' && Boolean(n.text)).map(n => n.text) : null;
};

test('phone: an open column paragraph carries its bar in the keyboard bar, never over the block above', async () => {
  const source = withMedia();
  const { screen, settle } = await mountLive(source, phone);
  const columnsBars = () => screen.queryAll(n => n.props.role === 'toolbar' && labelOf(n) === 'Columns');
  screen.press(byLabel(screen, 'Edit column block r'));
  await settle();
  // The caret lands, as the opened field reports it on a phone.
  screen.selectText(byLabel(screen, 'Edit paragraph in column'), 5, 5);
  await settle();
  const [bar] = columnsBars();
  assert.ok(bar, 'the open child has its bar');
  assert.ok(!insideRow(bar, 'cols'), 'not drawn over the columns block, where it covers the caption above');
  let dock = bar.parent;
  while (dock && findIn(dock, n => labelOf(n) === 'Done').length === 0) dock = dock.parent;
  assert.ok(dock && !insideRow(dock, 'cols'), 'it shares the keyboard bar with Done');
  pressText(screen, 'Insert below');
  await settle();
  assert.equal(findBlockById(source.getState().doc, 'cols').columns[1].blocks.length, 2, 'its actions still act on the open child');
  assert.ok(hasLabel(screen, 'Edit paragraph in column'), 'and the new paragraph opens');
  screen.selectText(byLabel(screen, 'Edit paragraph in column'), 0, 0);
  await settle();
  assert.equal(columnsBars().length, 1, 'with the bar still in the keyboard bar');
  screen.press(byLabel(screen, 'Done'));
  await settle();
  assert.equal(columnsBars().length, 0, 'closed, it shows no bar at all');
});

test('deleting the last block of a column leaves an empty paragraph there, so the column stays editable', async () => {
  const source = withMedia();
  const { screen, settle } = await mountLive(source, phone);
  screen.press(byLabel(screen, 'Image: Inset'));
  await settle();
  const [remove] = findIn(selectionBar(screen), n => labelOf(n) === 'Delete');
  screen.press(remove);
  await settle();
  const cols = findBlockById(source.getState().doc, 'cols');
  assert.deepEqual(cols.columns.map(c => c.blocks.map(b => [b.type, plainText(b.runs ?? [])])), [[['paragraph', '']], [['paragraph', 'Right']]]);
  assert.ok(!hasText(screen, 'Your last change could not be applied.'), 'no refusal');
});

test('phone: the path switches between the image and the columns around it, whose bar holds the layout; Back climbs, then deselects', async () => {
  const source = withMedia();
  const { screen, settle } = await mountLive(source, phone);
  screen.press(byLabel(screen, 'Image: Inset'));
  await settle();
  assert.deepEqual([pathOf(screen), current(screen)], [['Columns', 'Image'], ['Image']]);
  JSON.parse(screen.host.__lingxiaTakeReveals());
  screen.press(byLabel(screen, 'Select the Columns'));
  await settle();
  const [shown] = JSON.parse(screen.host.__lingxiaTakeReveals());
  assert.deepEqual([shown.id.endsWith('-r-cols'), shown.block], [true, 'start'], 'scrolled to its top, outline in view above the dock');
  assert.deepEqual([pathOf(screen), current(screen)], [['Columns', 'Image'], ['Columns']], 'the way back down stays');
  // The bar stays one line: the layout is one menu button naming the current choice, not a row of options.
  assert.deepEqual(barWords(screen), ['Select the Image', '2 columns', '3 columns', 'Equal widths', 'Delete', 'More']);
  const groups = findIn(selectionBar(screen), n => n.props.role === 'radiogroup');
  assert.deepEqual(groups.map(labelOf), ['Columns']);
  assert.ok(!hasText(screen, 'Widen column 2'), 'the other layouts wait in the menu');
  pressText(screen, 'Equal widths');
  await settle();
  pressText(screen, 'Widen column 2');
  await settle();
  assert.deepEqual(findBlockById(source.getState().doc, 'cols').widths, [1, 2]);
  assert.deepEqual(barWords(screen).slice(1, 4), ['2 columns', '3 columns', 'Widen column 2'], 'the button shows the new choice');
  screen.press(byLabel(screen, 'Select the Image'));
  await settle();
  assert.ok(barWords(screen).includes('Small'), 'back on the image, its own bar');
  assert.ok(JSON.parse(screen.host.__lingxiaTakeReveals()).length > 0, 'revealed');
  screen.requestLeave('back');
  await settle();
  assert.ok(barWords(screen).includes('2 columns'), 'Back from a child selects the columns around it');
  assert.deepEqual(pathOf(screen), ['Columns', 'Image'], 'and still names the image');
  screen.requestLeave('back');
  await settle();
  assert.equal(selectionBar(screen), null);
});

test('desktop: a nested image floats the path; Escape climbs keeping it, Enter goes back down, Escape twice deselects', async () => {
  const { screen, settle } = await mountLive(withMedia());
  const keysOf = name => screen.queryAll(n => n.tag === 'input' && labelOf(n) === name)[0];
  screen.press(byLabel(screen, 'Inset'));
  await settle();
  assert.ok(insideRow(selectionBar(screen), 'cols'), 'floating over the block');
  assert.deepEqual(pathOf(screen), ['Columns', 'Image']);
  const [path] = findIn(selectionBar(screen), n => n.props.role === 'list');
  assert.equal(labelOf(path), 'Selection level');
  assert.ok(!pathSharesRow(path, findIn(selectionBar(screen), n => labelOf(n) === 'Replace')[0]), 'on its own line above the actions');
  assert.equal(barWords(screen)[0], 'Select the Columns', 'reached first');
  for (const way of findIn(path, n => Boolean(n.props.onClick))) {
    const shown = findIn(way, t => t.tag === 'text' && Boolean(t.text)).map(t => t.text).join('');
    assert.ok(labelOf(way).includes(shown), 'its name holds the words it shows');
  }
  screen.key(keysOf('Image: Inset'), 'Escape');
  await settle();
  assert.deepEqual([pathOf(screen), current(screen)], [['Columns', 'Image'], ['Columns']]);
  screen.key(keysOf('Columns'), 'Enter');
  await settle();
  assert.ok(keysOf('Image: Inset'), 'Enter returns to the image');
  screen.key(keysOf('Image: Inset'), 'Escape');
  await settle();
  screen.key(keysOf('Columns'), 'Escape');
  await settle();
  assert.equal(selectionBar(screen), null);
});

test('desktop: the columns block selected from its menu has no path, and Enter goes into its first block', async () => {
  const { screen, settle } = await mountLive(withMedia());
  screen.fire(screen.queryAll(n => String(n.props.elementId ?? '').endsWith('-r-cols'))[0], 'onPointerEnter');
  await settle();
  screen.press(byLabel(screen, 'Block actions'));
  await settle();
  pressText(screen, 'Select');
  await settle();
  assert.ok(barWords(screen).includes('2 columns'));
  assert.equal(pathOf(screen), null, 'reached from no child: nothing to switch to');
  screen.key(screen.queryAll(n => n.tag === 'input' && labelOf(n) === 'Columns')[0], 'Enter');
  await settle();
  assert.ok(screen.queryAll(n => n.tag === 'input' && labelOf(n) === 'Image: Inset')[0], 'the first block of the first column');
  assert.deepEqual(pathOf(screen), ['Columns', 'Image']);
});

test('desktop: Enter on a columns block whose first block is text opens it for typing', async () => {
  const source = createJinshuSource({
    key: 'w3',
    defaultDoc: createDocument({ blocks: [columns([{ id: 'c1', blocks: [paragraph('Left', { id: 'l' })] }, { id: 'c2', blocks: [paragraph('Right', { id: 'r' })] }], { id: 'cols' })] }),
  });
  const { screen, settle } = await mountLive(source);
  screen.fire(screen.queryAll(n => String(n.props.elementId ?? '').endsWith('-r-cols'))[0], 'onPointerEnter');
  await settle();
  screen.press(byLabel(screen, 'Block actions'));
  await settle();
  pressText(screen, 'Select');
  await settle();
  screen.key(screen.queryAll(n => n.tag === 'input' && labelOf(n) === 'Columns')[0], 'Enter');
  await settle();
  assert.equal(byLabel(screen, 'Edit paragraph in column').props.inputValue, 'Left');
  assert.equal(selectionBar(screen), null);
  // The column's own bar names the path as the selection bar does: first, on a line of its own above the actions.
  const [bar] = screen.queryAll(n => n.props.role === 'toolbar' && labelOf(n) === 'Columns');
  const [path] = findIn(bar, n => n.props.role === 'list');
  assert.deepEqual(findIn(path, n => n.tag === 'text' && Boolean(n.text)).map(n => n.text), ['Columns', 'Text']);
  const insert = findIn(bar, n => labelOf(n) === 'Insert below' && Boolean(n.props.onClick))[0];
  assert.ok(insert && !pathSharesRow(path, insert));
  assert.equal(findIn(bar, n => Boolean(n.props.onClick))[0], findIn(path, n => Boolean(n.props.onClick))[0], 'reached first');
});

test('the remembered child: gone from the columns, its segment goes; another child names itself; two columns from three keep it', async () => {
  const doc = () =>
    createDocument({
      blocks: [
        paragraph('Intro', { id: 'p' }),
        columns(
          [
            { id: 'c1', blocks: [paragraph('Left', { id: 'l' })] },
            { id: 'c2', blocks: [paragraph('Mid', { id: 'm' })] },
            { id: 'c3', blocks: [image('https://cdn.example/b.png', { id: 'ci', alt: 'Inset' }), fileBlock('https://cdn.example/n.pdf', 'n.pdf', { id: 'cf' })] },
          ],
          { id: 'cols' },
        ),
      ],
    });
  const source = createJinshuSource({ key: 'w3', defaultDoc: doc() });
  const { screen, settle } = await mountLive(source, phone);
  const up = async name => {
    screen.press(byLabel(screen, name));
    await settle();
    screen.press(byLabel(screen, 'Select the Columns'));
    await settle();
  };
  await up('Image: Inset');
  assert.deepEqual(pathOf(screen), ['Columns', 'Image']);
  pressText(screen, '3 columns');
  await settle();
  pressText(screen, '2 columns');
  await settle();
  assert.equal(findBlockById(source.getState().doc, 'cols').columns.length, 2);
  assert.deepEqual(pathOf(screen), ['Columns', 'Image'], 'moved to column 2, still inside');

  await up('File: n.pdf');
  assert.deepEqual(pathOf(screen), ['Columns', 'File']);
  await source.apply({ batchId: 'x', origin: { kind: 'human', id: 'me' }, base: source.getState().revision, ops: [{ op: 'delete', id: 'cf' }] });
  await settle();
  assert.equal(pathOf(screen), null, 'its child left: nothing to go back to');
});

test('desktop: a press on media only selects it, except the play control, which plays too; the bar floats over the block', async () => {
  const { screen, settle } = await mountLive(withMedia());
  const ops = [];
  screen.host.__lingxiaVideoCommand = (_, op) => (ops.push(op), '');
  const covers = name => screen.queryAll(n => n.tag === 'button' && labelOf(n) === name).length;
  assert.equal(selectionBar(screen), null);
  screen.press(byLabel(screen, 'Video: Lecture'));
  await settle();
  assert.deepEqual(barWords(screen), ['Replace', 'Delete', 'More']);
  assert.ok(insideRow(selectionBar(screen), 'v'), 'over the video, not in the dock');
  assert.deepEqual(ops, [], 'the press did not play');
  assert.equal(covers('Video: Lecture'), 0, 'selected, its own controls take presses');

  // Unselected again, its play control plays on the first click and selects it.
  screen.press(byLabel(screen, 'Edit block p'));
  await settle();
  screen.press(byLabel(screen, 'Play Lecture'));
  await settle();
  assert.deepEqual(ops, ['play']);
  assert.ok(insideRow(selectionBar(screen), 'v'));

  // The file's Open is under the cover until it is selected.
  screen.press(byLabel(screen, 'File: notes.pdf'));
  await settle();
  assert.ok(insideRow(selectionBar(screen), 'f'));
  // An audio's play button selects it as well.
  screen.press(byLabel(screen, 'Play Recap'));
  await settle();
  assert.ok(insideRow(selectionBar(screen), 'a'));
  // A press on text ends the selection.
  screen.press(byLabel(screen, 'Edit block p'));
  await settle();
  assert.equal(selectionBar(screen), null);
});

test('the bar sets an image\'s width and a file\'s display; More holds the rest, Preview and Open among them', async () => {
  const source = withMedia();
  const { screen, settle, asked } = await mountLive(source, desk, 'onFileClick={src => void actions.ask({ ids: [src] })}');
  screen.press(byLabel(screen, 'A chart'));
  await settle();
  pressText(screen, 'Small');
  await settle();
  assert.equal(findBlockById(source.getState().doc, 'img').size, 'sm');
  pressText(screen, 'More');
  await settle();
  for (const item of ['Move up', 'Move down', 'Duplicate block', 'Alt text', 'Preview', 'Ask agent']) assert.ok(hasText(screen, item), item);
  pressText(screen, 'Preview');
  await settle();
  assert.ok(hasLabel(screen, 'Preview'), 'the image opens large');
  assert.ok(screen.escape());
  await settle();

  screen.press(byLabel(screen, 'File: notes.pdf'));
  await settle();
  pressText(screen, 'Inline');
  await settle();
  assert.equal(findBlockById(source.getState().doc, 'f').display, 'inline');
  pressText(screen, 'More');
  await settle();
  // The card's own Open is live too; this is the menu's.
  let open = screen.queryAll(n => n.text === 'Open').at(-1);
  while (!open.props.onClick) open = open.parent;
  screen.press(open);
  await settle();
  assert.deepEqual(asked, [{ ids: ['https://cdn.example/notes.pdf'] }]);
});

test('caption in place: a faint prompt under selected media edits its caption; Markdown, which holds none, puts the alt text there', async () => {
  const doc = createDocument({ blocks: [paragraph('Intro', { id: 'p' }), image('https://cdn.example/a.png', { id: 'img', alt: 'A chart' })] });
  const source = createJinshuSource({ key: 'w3', defaultDoc: doc });
  const { screen, settle } = await mountLive(source);
  assert.ok(!hasText(screen, 'Add a caption'), 'only once selected');
  screen.press(byLabel(screen, 'A chart'));
  await settle();
  pressText(screen, 'Add a caption');
  await settle();
  screen.type(byLabel(screen, 'Caption'), 'Sales **by month**');
  screen.key(byLabel(screen, 'Caption'), 'Enter');
  await settle();
  const img = source.getState().doc.blocks[1];
  assert.deepEqual(img.caption, [{ text: 'Sales ' }, { text: 'by month', bold: true }]);
  assert.equal(img.alt, 'A chart', 'the caption and the alt text stay apart');
  assert.ok(!hasLabel(screen, 'Caption'), 'Enter hands back to the image');
  assert.ok(hasText(screen, 'by month'));

  const md = createJinshuSource({ key: 'w3', format: 'markdown', defaultText: 'Intro\n\n![](https://cdn.example/a.png)\n' });
  const mdView = await mountLive(md);
  mdView.screen.press(byLabel(mdView.screen, 'View image'));
  await mdView.settle();
  assert.ok(!hasText(mdView.screen, 'Add a caption'));
  pressText(mdView.screen, 'Add alt text');
  await mdView.settle();
  mdView.screen.type(byLabel(mdView.screen, 'Alt text'), 'A chart');
  mdView.screen.key(byLabel(mdView.screen, 'Alt text'), 'Enter');
  await mdView.settle();
  assert.equal(md.getState().doc.blocks[1].alt, 'A chart');
  assert.match(md.file().text, /!\[A chart\]/);
  pressText(mdView.screen, 'More');
  await mdView.settle();
  assert.ok(!hasText(mdView.screen, 'Alt text'), 'not twice: it is edited in place');

  const locked = await mountLive(createJinshuSource({ key: 'w3', defaultDoc: doc }), desk, 'readOnly');
  locked.screen.press(byLabel(locked.screen, 'A chart'));
  await locked.settle();
  assert.ok(!hasText(locked.screen, 'Add a caption'));
});

test('alt text: More opens a labeled field that says what it is for', async () => {
  const source = withMedia();
  const { screen, settle } = await mountLive(source, phone);
  screen.press(byLabel(screen, 'Image: A chart'));
  await settle();
  pressText(screen, 'More');
  await settle();
  pressText(screen, 'Alt text');
  await settle();
  assert.ok(hasText(screen, 'Read by screen readers, and shown when the image cannot load'));
  const field = screen.queryAll(n => (n.tag === 'input' || n.tag === 'textarea') && labelOf(n) === 'Alt text')[0];
  assert.equal(field.props.inputValue, 'A chart');
  screen.type(field, 'Sales chart');
  pressText(screen, 'Done');
  await settle();
  assert.equal(findBlockById(source.getState().doc, 'img').alt, 'Sales chart');
});

test('replace keeps the block, what was written about it and its place, in one undo step; a canceled pick does nothing', async () => {
  const picks = [];
  let next = null;
  const source = withMedia({ media: { pick: async request => (picks.push(request), next), upload: async file => ({ src: `https://cdn.example/${file.name}` }) } });
  const { screen, settle } = await mountLive(source);
  screen.press(byLabel(screen, 'Video: Lecture'));
  await settle();
  const before = source.getState().doc;
  pressText(screen, 'Replace');
  await settle();
  assert.equal(picks[0].kind, 'video');
  assert.equal(picks[0].replacing.id, 'v');
  assert.equal(source.getState().doc, before, 'canceled: nothing changed');
  assert.ok(!hasText(screen, "Couldn't replace the file"));

  next = { src: 'https://cdn.example/w.mp4', durationMs: 5000 };
  pressText(screen, 'Replace');
  await settle();
  const v = findBlockById(source.getState().doc, 'v');
  assert.deepEqual([v.src, plainText(v.caption), source.getState().doc.blocks.indexOf(v)], ['https://cdn.example/w.mp4', 'Lecture', 2]);
  assert.ok(hasText(screen, 'File replaced'), 'announced');
  assert.ok(selectionBar(screen), 'still selected');
  source.undo();
  assert.equal(findBlockById(source.getState().doc, 'v').src, 'https://cdn.example/v.mp4');
});

test('replace with a local file: the new file shows over the old one while it uploads; a failure keeps the old with Retry and Discard', async () => {
  let attempts = 0;
  let finish;
  const source = withMedia({
    media: {
      pick: async () => ({ file: { path: 'lx://temp/new.png', name: 'new.png', size: 4, type: 'image/png' } }),
      upload: (file, onProgress) => {
        attempts += 1;
        onProgress(0.4);
        return attempts === 1 ? Promise.reject(new Error('offline')) : new Promise(resolve => (finish = resolve));
      },
    },
  });
  const { screen, settle } = await mountLive(source);
  screen.press(byLabel(screen, 'A chart'));
  await settle();
  pressText(screen, 'Replace');
  await settle();
  await flush();
  await settle();
  assert.equal(findBlockById(source.getState().doc, 'img').src, 'https://cdn.example/a.png');
  assert.ok(hasText(screen, "Couldn't replace the file"));
  pressText(screen, 'Retry');
  await settle();
  assert.ok(hasLabel(screen, 'Replacing'), 'progress over the block');
  assert.ok(screen.queryAll(n => n.tag === 'image' && n.props.imageSrc === 'lx://temp/new.png').length > 0, 'the new file shows meanwhile');
  assert.equal(findBlockById(source.getState().doc, 'img').src, 'https://cdn.example/a.png', 'not in the document yet');
  finish({ src: 'https://cdn.example/new.png' });
  await flush();
  await settle();
  const img = findBlockById(source.getState().doc, 'img');
  assert.deepEqual([img.src, img.alt], ['https://cdn.example/new.png', 'A chart']);
  assert.ok(!hasLabel(screen, 'Replacing'));
});

test('a new block whose upload failed says so, and Discard removes it', async () => {
  const source = createJinshuSource({ key: 'w3', defaultDoc: lessonDoc(), media: { pick: async () => null, upload: async () => { throw new Error('offline'); } } });
  const { screen, settle } = await mountLive(source);
  screen.drop(screen.queryAll(n => n.props.onDrop)[0], ['shot.png']);
  await settle();
  await flush();
  await settle();
  assert.ok(hasText(screen, "Couldn't upload the file"));
  pressText(screen, 'Discard');
  await settle();
  assert.deepEqual(source.getState().doc.blocks.map(b => b.type), ['heading', 'paragraph', 'paragraph', 'paragraph']);
});

test('desktop: one file of its kind dropped or pasted on selected media replaces it; another kind goes in after it', async () => {
  const source = withMedia();
  const { screen, settle } = await mountLive(source);
  screen.press(byLabel(screen, 'A chart'));
  await settle();
  screen.drop(screen.queryAll(n => n.props.onDrop)[0], ['shot.png']);
  await settle();
  const img = findBlockById(source.getState().doc, 'img');
  assert.deepEqual([img.src, img.alt], ['https://cdn.example/shot.png', 'A chart']);
  const count = source.getState().doc.blocks.length;
  screen.paste(byLabel(screen, 'Image: A chart'), { text: '', files: ['notes.pdf'] });
  await settle();
  const blocks = source.getState().doc.blocks;
  assert.equal(blocks.length, count + 1);
  assert.equal(blocks[blocks.findIndex(b => b.id === 'img') + 1].name, 'notes.pdf');
});

test('desktop keys on selected media: Enter edits its caption, Escape steps out one level at a time, arrows move on, Backspace deletes', async () => {
  const source = withMedia();
  const { screen, settle } = await mountLive(source);
  const ops = [];
  screen.host.__lingxiaVideoCommand = (_, op) => (ops.push(op), '');
  // The key target is named by the block, and takes focus as it comes.
  screen.press(byLabel(screen, 'Inset'));
  await settle();
  const keys = () => screen.queryAll(n => n.tag === 'input' && labelOf(n) === 'Image: Inset')[0];
  assert.ok(keys().props.autoFocus);
  screen.key(keys(), 'Enter');
  await settle();
  assert.ok(hasLabel(screen, 'Caption'));
  screen.key(byLabel(screen, 'Caption'), 'Escape');
  await settle();
  assert.ok(keys(), 'back on the image');
  screen.key(keys(), 'Escape');
  await settle();
  assert.ok(barWords(screen).includes('2 columns'), 'then the columns around it');
  screen.key(screen.queryAll(n => n.tag === 'input' && labelOf(n) === 'Columns')[0], 'Enter');
  await settle();
  assert.ok(keys(), 'Enter goes back down to the image');
  screen.key(keys(), 'Escape');
  await settle();
  screen.key(screen.queryAll(n => n.tag === 'input' && labelOf(n) === 'Columns')[0], 'Escape');
  await settle();
  assert.equal(selectionBar(screen), null);

  screen.press(byLabel(screen, 'A chart'));
  await settle();
  screen.key(screen.queryAll(n => n.tag === 'input' && labelOf(n) === 'Image: A chart')[0], 'ArrowDown');
  await settle();
  const onVideo = screen.queryAll(n => n.tag === 'input' && labelOf(n) === 'Video: Lecture')[0];
  assert.ok(onVideo, 'Down selects the video');
  screen.type(onVideo, ' ');
  await settle();
  assert.deepEqual(ops, ['play'], 'Space plays');
  screen.key(onVideo, 'Backspace');
  await settle();
  assert.equal(findBlockById(source.getState().doc, 'v'), undefined);
  assert.ok(screen.queryAll(n => n.tag === 'input' && labelOf(n) === 'Image: A chart')[0], 'the block before is selected');
  screen.key(screen.queryAll(n => n.tag === 'input' && labelOf(n) === 'Image: A chart')[0], 'ArrowUp');
  await settle();
  assert.equal(byLabel(screen, 'Edit paragraph').props.inputValue, 'Intro', 'Up into text opens it');
});

test('desktop: Space shows the selected image large, and a second click on it does too', async () => {
  const { screen, settle } = await mountLive(withMedia());
  screen.press(byLabel(screen, 'A chart'));
  await settle();
  screen.type(screen.queryAll(n => n.tag === 'input' && labelOf(n) === 'Image: A chart')[0], ' ');
  await settle();
  assert.ok(hasLabel(screen, 'Preview'));
  assert.ok(screen.escape());
  await settle();
  screen.press(byLabel(screen, 'A chart'), { source: 'mouse', detail: 2 });
  await settle();
  assert.ok(hasLabel(screen, 'Preview'));
});

test('phone, scrollable: selecting the columns from its child leaves the list at rest, with no anchor left on the wire', async () => {
  const { screen, settle } = await mountLive(withMedia(), phone, 'scrollable');
  // Native's part: every row in the window, as a tall phone shows them.
  const list = () => screen.getByTestId('w3-blocks');
  screen.host.__lingxiaPrepareWindows({ [list().props.listId]: { start: 0, end: list().props.listCount, leading: 0, trailing: 0 } });
  screen.host.__lingxiaCommit();
  screen.rerender({});
  await settle();
  screen.press(byLabel(screen, 'Image: Inset'));
  await settle();
  JSON.parse(screen.host.__lingxiaTakeReveals());
  screen.press(byLabel(screen, 'Select the Columns'));
  await settle();
  assert.equal(JSON.parse(screen.host.__lingxiaTakeReveals()).length, 1, 'shown once');
  // A list anchor would ride every later frame and pull the list back each time native moved it.
  assert.equal(list().props.listAnchor, undefined);
  const shown = screen.nodes.length;
  screen.rerender({});
  await settle();
  assert.deepEqual([screen.nodes.length, list().props.listAnchor], [shown, undefined], 'a second pass changes nothing');
  assert.deepEqual(JSON.parse(screen.host.__lingxiaTakeReveals()), [], 'and asks for no scroll');
});

// ---------------------------------------------------------------------------------------------
// A stored file that is gone or unreachable: one notice, with the app's actions.

function fileSource(reason) {
  let gone = false;
  const source = createJinshuSource({
    key: 'w3',
    defaultDoc: lessonDoc(),
    saveMode: 'auto',
    getVersion: async () => (gone ? { missing: true, reason } : { version: 'v1' }),
    save: async () => ({ status: 'saved', version: 'v2' }),
    saveAs: async () => ({ saved: true }),
  });
  return { source, lose: () => void (gone = true) };
}
const FILE_ACTIONS = 'fileActions={<view data-testid="app-reopen" />}';

for (const [reason, title, detail] of [
  ['not-found', 'File not found', 'It was moved or deleted.'],
  ['access-revoked', "Can't access this file", 'The app no longer has access to it.'],
]) {
  test(`file ${reason}: one notice with the app's actions; nothing to retry, nothing unsaved after a save`, async () => {
    const { source, lose } = fileSource(reason);
    const { screen, settle } = await mountLive(source, desk, FILE_ACTIONS);
    lose();
    await source.refresh();
    await settle();
    assert.ok(hasText(screen, title));
    assert.ok(hasText(screen, detail));
    assert.ok(screen.getByTestId('app-reopen'), "the app's action sits in the notice");
    assert.ok(!hasText(screen, 'Save as…'), 'everything was saved');
    assert.ok(!hasText(screen, 'Retry save'));
    assert.ok(!hasText(screen, 'Unsaved'));
  });

  test(`file ${reason} with unsaved changes: Save as joins the app's actions in the notice`, async () => {
    const { source, lose } = fileSource(reason);
    const { screen, settle } = await mountLive(source, desk, FILE_ACTIONS);
    lose();
    await source.refresh();
    source.apply({ batchId: 'u1', origin: { kind: 'human', id: 'me' }, base: source.getState().revision, ops: [{ op: 'edit', id: 'p1', find: 'First', replace: 'Kept' }] });
    await settle();
    assert.equal(source.getState().saveStatus, 'dirty');
    assert.ok(hasText(screen, title));
    assert.ok(hasText(screen, 'Save as…'));
    assert.ok(screen.getByTestId('app-reopen'));
    assert.ok(!hasText(screen, 'Retry save'));
    assert.ok(!hasText(screen, 'Saving…'), 'auto-save cannot reach a missing file');
  });
}

// A document whose file is gone before it ever loaded: the editor and the reader show what happened
// in its place, with the app's actions, and nothing that needs a document.

import { createJinshuSources } from '../source/sources.ts';

const lostSources = error => createJinshuSources(() => ({ format: 'markdown', load: async () => { throw error; } }));
async function mountLost(component, error) {
  const sources = lostSources(error);
  const screen = await renderPage(
    linked => `import { useView } from '@lingxia/view';
import { ${component} } from ${JSON.stringify(`${linked}/src/index`)};
function Doc() {
  const { actions } = useView();
  if (!actions?.syncDoc) return <view />;
  return <${component} channel={actions.syncDoc} docKey="lost" ${component === 'JinshuEditor' ? 'confirmLeave={false} ' : ''}fileActions={<view data-testid="app-reopen" />} />;
}
export function render() {
  return <page><Doc /></page>;
}
`,
    { env: desk, channels: { syncDoc: (params, channel) => sources.serve(params, channel) } },
  );
  await screen.settle();
  await flush();
  await screen.settle();
  return screen;
}

for (const component of ['JinshuEditor', 'JinshuView']) {
  for (const [error, title, detail] of [
    [Object.assign(new Error('gone'), { code: 'E_NOT_FOUND' }), 'File not found', 'It was moved or deleted.'],
    [Object.assign(new Error('revoked'), { code: 'E_PERMISSION_DENIED', reason: 'accessRevoked' }), "Can't access this file", 'The app no longer has access to it.'],
  ]) {
    test(`${component}, no document and ${title}: only what happened and the app's actions`, async () => {
      const screen = await mountLost(component, error);
      assert.ok(hasText(screen, title));
      assert.ok(hasText(screen, detail));
      assert.ok(screen.getByTestId('app-reopen'));
      assert.ok(!hasText(screen, "This document isn't available"));
      assert.ok(!hasLabel(screen, 'Document toolbar'), 'no editing dock over nothing');
      assert.ok(!hasText(screen, 'Save as…'));
    });
  }
}

test('JinshuEditor, no document for another reason: one line, no editing dock', async () => {
  const screen = await mountLost('JinshuEditor', new Error('disk on fire'));
  assert.ok(hasText(screen, "This document isn't available"));
  assert.ok(!hasLabel(screen, 'Document toolbar'));
});

test('block types are marked by icons in the insert panel and the slash menu; text marks only where the text is the point', async () => {
  const textMarks = new Set(['T', 'H1', 'H2', 'H3', '1.', '“', '—']);
  // A menu row is a button of its mark and its label.
  const marks = screen => {
    const hidden = screen.queryAll(n => n.tag === 'text' && (n.props['aria-hidden'] ?? n.props.ariaHidden) && n.parent?.tag === 'button' && n.parent.children?.length === 2 && n.parent.children[0] === n);
    return hidden.map(n => n.props.text ?? n.text ?? (n.children ?? []).filter(c => typeof c === 'string').join(''));
  };
  const icons = screen => screen.queryAll(n => n.tag === 'vector' || n.tag === 'path').length;
  const { screen, settle } = await mountLive(withMedia());
  screen.press(byLabel(screen, 'Insert'));
  await settle();
  assert.ok(hasText(screen, 'Media'));
  const inPanel = marks(screen);
  assert.ok(inPanel.length > 0);
  for (const mark of inPanel) assert.ok(textMarks.has(mark), `insert panel draws "${mark}" as text`);
  assert.ok(icons(screen) >= 14, 'image, video, audio, file, task, table, columns and the rest draw icons');
  screen.press(byLabel(screen, 'Edit block p'));
  await settle();
  screen.type(byLabel(screen, 'Edit paragraph'), '/');
  await settle();
  assert.ok(hasText(screen, 'Table'));
  for (const mark of marks(screen)) assert.ok(textMarks.has(mark), `slash menu draws "${mark}" as text`);
});

test('the slash menu floats at the caret, scrolls inside, and arrows keep the chosen row named and in view', async () => {
  const doc = createDocument({ blocks: [paragraph('', { id: 'e' })] });
  const { screen, settle } = await mountLive(createJinshuSource({ key: 'w3', defaultDoc: doc }));
  screen.press(byLabel(screen, 'Edit block e'));
  await settle();
  const field = () => byLabel(screen, 'Edit paragraph');
  screen.type(field(), '/');
  await settle();
  const menu = screen.queryAll(n => String(n.props.elementId ?? '').endsWith('-slash'))[0];
  assert.ok(menu, 'a popover, not a row in the document');
  assert.match(menu.props.anchorTo, /:caret$/, "it follows the caret");
  assert.ok(menu.props.noAutoFocus, 'the text keeps the keys');
  assert.ok(screen.queryAll(n => n.tag === 'scroll' && n.parent === menu).length === 1, 'its rows scroll when capped');
  const chosen = () => field().props.ariaActiveDescendant;
  const first = chosen();
  assert.ok(first?.endsWith('-slash-paragraph'));
  screen.key(field(), 'ArrowDown');
  await settle();
  assert.ok(chosen().endsWith('-slash-h1'));
  screen.key(field(), 'ArrowUp');
  screen.key(field(), 'ArrowUp');
  await settle();
  assert.ok(chosen().endsWith('-slash-divider'), 'up from the first wraps to the last');
});
