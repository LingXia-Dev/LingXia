import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readdirSync, readFileSync } from 'node:fs';
import { runInContext } from 'node:vm';
import { renderExample, zh } from '../testing/harness.mjs';
import { agentAs, applyBatch, asideOf, conflictOf, createJinshuSource, fakeChannel, loadFirst, saveRequestOf, serveOn, suggestionsOf } from '../testing/source.mjs';

const desk = { sizeClass: 'regular', pointer: 'fine', viewport: { width: 1280, height: 900 } };
const labeled = (screen, label) => screen.queryAll(node => node.props.ariaLabel === label || node.props.ariaLabel?.startsWith(`${label}: `));

test('Draft: the toolbar and its controls are named in the page language', async () => {
  const en = await renderExample('JinshuEditor/JinshuEditor', 'Draft', { env: desk });
  assert.equal(labeled(en, 'Document toolbar').length, 1);
  assert.equal(labeled(en, 'Find and replace').length, 1);
  const cn = await renderExample('JinshuEditor/JinshuEditor', 'Draft', { env: { ...desk, ...zh.env } });
  assert.equal(labeled(cn, '文档编辑工具栏').length, 1);
  assert.equal(labeled(cn, '查找与替换').length, 1);
});


// ---------------------------------------------------------------------------------------------
// The editor on a live source, through the same channel messages Logic sends.

import { openerOf, renderPage } from '../testing/harness.mjs';
import { audio, callout, codeBlock, columns, createDocument, details, documentToMarkdown, fileBlock, findBlockById, heading, image, inlineLength, list, listItem, mathBlock, paragraph, plainText, quote, run, table, video } from '../schema/internal.ts';
import { textFields } from '../schema/textFields.ts';
import { agentCall, toolsOver } from '../testing/agent.mjs';

const flush = () => new Promise(resolve => setTimeout(resolve, 0));
const labelOf = n => n.props.ariaLabel ?? n.props['aria-label'];
const hasLabel = (screen, label) => screen.queryAll(n => labelOf(n) === label).length > 0;
/** The element of that name; a closed field's name goes on with what it holds. */
const byLabel = (screen, label) => {
  const hit = screen.queryAll(n => labelOf(n) === label)[0] ?? screen.queryAll(n => labelOf(n)?.match(/^(.*?)(: |：)/)?.[1] === label)[0];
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

/** Saves, with the page there to send what its open field has. */
async function saved(source, settle) {
  const saving = source.save();
  await settle();
  return saving;
}

const lessonDoc = () =>
  createDocument({
    title: 'Week 3',
    blocks: [heading(1, 'Week 3', { id: 'h' }), paragraph('First paragraph.', { id: 'p1' }), paragraph('Second paragraph.', { id: 'p2' }), paragraph('Third.', { id: 'p3' })],
  });

/** The editor on `source`, which answers its `syncDoc` channel as Logic does; `ask` records its argument. */
const SOURCE_TOOL = "tools={['find', 'history', 'markdown']}";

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
      channels: { syncDoc: (params, channel) => serveOn(source, params, channel) },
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
  await tools.edit({ key: 'w3', ops: [{ op: 'edit', id: 'p2', find: 'Second', replace: 'Agent' }], mode: 'direct' });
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
    { env: desk, channels: { syncDoc: (params, channel) => serveOn(source, params, channel) } },
  );
  await screen.settle();
  // The nav's scope is the page's own `useId()`.
  const [row] = screen.queryAll(n => /^jinshu-.+-r-h$/.test(String(n.props.elementId ?? n.props.id ?? '')));
  const prefix = String(row.props.elementId ?? row.props.id).replace(/h$/, '');
  const at = (id, ratio, top) => ({ id: prefix + id, ratio, top });
  screen.visible(screen.getByTestId('scroll'), [at('h', 1, 0), at('p1', 1, 60)]);
  await toolsOver({ w3: source }).edit({ key: 'w3', ops: [{ op: 'edit', id: 'p2', find: 'Second', replace: 'Agent' }], mode: 'direct' });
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
  await toolsOver({ w3: source }).edit({ key: 'w3', ops: [{ op: 'edit', id: 'p1', find: 'First', replace: 'Away' }], mode: 'direct' });
  const { screen } = await mountLive(source, { ...desk, ...zh.env });
  assert.ok(screen.getByText('你不在时，Codex 修改了 1 处'));
});

test('an agent at work on the paragraph being typed in leaves its field standing, on a phone too', async () => {
  for (const env of [desk, { pointer: 'coarse', sizeClass: 'compact' }]) {
    const source = createJinshuSource({ key: 'w3', defaultDoc: lessonDoc() });
    const { screen, settle } = await mountLive(source, env);
    screen.press(openerOf(screen, 'p1'));
    await settle();
    const field = () => byLabel(screen, 'Edit paragraph');
    screen.type(field(), 'First paragraph, mine');
    await settle();
    // What it stands in, outwards: another chain is another field to the device.
    const place = () => { const chain = []; for (let node = field(); node; node = node.parent) chain.push(node.key ?? node.tag); return chain; };
    const was = place();
    const agent = agentAs(source, { kind: 'agent', id: 'writer' });
    agent.activity('writing', ['p1']);
    await settle();
    assert.deepEqual(place(), was, 'its activity is shown over the paragraph');
    agent.apply([{ op: 'edit', id: 'p1', find: 'First', replace: 'Opening' }], { base: source.getState().revision, mode: 'suggest' });
    await settle();
    assert.ok(hasLabel(screen, /^Accept/) || hasText(screen, 'Accept'), 'the suggestion is there');
    assert.deepEqual(place(), was, 'a field built anew would lose the keyboard and what is being composed');
    assert.equal(field().props.inputValue, 'First paragraph, mine');
  }
});

test('phone held sideways: the keyboard bar goes where it would leave no line of text, and the field stays', async () => {
  const barOver = async height => {
    const { screen, settle } = await mountLive(createJinshuSource({ key: 'w3', defaultDoc: lessonDoc() }), { pointer: 'coarse', sizeClass: 'compact', viewport: { width: 760, height }, keyboard: { height: 215 } });
    screen.press(openerOf(screen, 'p1'));
    await settle();
    assert.ok(byLabel(screen, 'Edit paragraph'), 'the field is open');
    for (let node = byLabel(screen, 'Done'); node; node = node.parent) if (node.props.display === 'none') return 'gone';
    return 'shown';
  };
  assert.equal(await barOver(290), 'gone');
  assert.equal(await barOver(800), 'shown');
});

test('approval queue: a suggestion and a save request wait in one bar, no dialog', async () => {
  const source = createJinshuSource({ key: 'w3', defaultDoc: lessonDoc(), agentSave: 'confirm', save: async () => ({ status: 'saved', version: 'v2' }) });
  const { screen, settle } = await mountLive(source);
  const tools = toolsOver({ w3: source });
  await tools.call('jinshu_save', { key: 'w3', summary: 'Tidy the intro' });
  await tools.edit({ key: 'w3', mode: 'suggest', note: 'Stronger start', ops: [{ op: 'edit', id: 'p1', find: 'First', replace: 'Opening' }] });
  await settle();
  assert.ok(screen.getByText('1 of 2'));
  assert.equal(screen.queryAll(n => n.tag === 'dialog' || n.props.role === 'dialog').length, 0);
  assert.ok(screen.getByText('Codex asks to save'));
  assert.ok(screen.getByText('Tidy the intro'));
  pressText(screen, 'Decline');
  await settle();
  assert.equal(saveRequestOf(source), undefined);
  assert.ok(screen.getByText('Codex suggests: Stronger start'));
  const before = source.getState().revision;
  source.answerAllSuggestions('accept');
  await settle();
  assert.ok(source.getState().revision > before);
  assert.equal(plainText(source.getState().doc.blocks[1].runs), 'Opening paragraph.');
  assert.ok(!hasText(screen, 'Codex suggests: Stronger start'));
  // Without a note it is told by what it changes.
  for (const [op, says] of [
    [{ op: 'edit', id: 'p2', find: 'Second', replace: 'Next' }, 'Codex suggests: Write “Next”'],
    [{ op: 'delete', id: 'p2' }, 'Codex suggests: Delete “Second paragraph.”'],
  ]) {
    source.answerAllSuggestions('reject');
    await tools.edit({ key: 'w3', mode: 'suggest', ops: [op] });
    await settle();
    assert.ok(hasText(screen, says), says);
  }
});

test('agent activity: a writing mark names the agent and Stop refuses its next edit', async () => {
  const source = createJinshuSource({ key: 'w3', defaultDoc: lessonDoc() });
  const { screen, settle } = await mountLive(source);
  const tools = toolsOver({ w3: source });
  await tools.edit({ key: 'w3', ops: [{ op: 'edit', id: 'p3', find: 'Third', replace: 'More' }], mode: 'direct' });
  await settle();
  assert.ok(screen.getByText('Codex is writing…'));
  pressText(screen, 'Stop');
  await settle();
  const refused = await tools.call('jinshu_edit', { key: 'w3', ops: [{ op: 'delete', id: 'p3' }], mode: 'direct' }, agentCall());
  assert.equal(refused.code, 'STOPPED');
  assert.ok(!hasText(screen, 'Codex is writing…'));
});

test('agent activity: a range read marks its first block without Stop; a stream shows its blocks with a Stop that aborts it', async () => {
  const source = createJinshuSource({ key: 'w3', defaultDoc: lessonDoc() });
  const { screen, settle } = await mountLive(source);
  await toolsOver({ w3: source }).call('jinshu_read', { key: 'w3', range: { from: 'p2', to: 'p3' } });
  await settle();
  assert.ok(screen.getByText('Codex is reading…'));
  assert.ok(!hasText(screen, 'Stop'), 'a read has nothing to stop');
  const writer = agentAs(source, { kind: 'agent', id: 'helper/conv-2', label: 'Kimi' });
  writer.read();
  const stream = writer.stream({ at: { after: 'p3' }, mode: 'direct' });
  stream.push('<p>Streamed line.</p>');
  await settle();
  assert.ok(screen.getByText('Kimi is writing…'));
  assert.ok(screen.getByText('Streamed line.'));
  pressText(screen, 'Stop');
  await settle();
  assert.ok(!hasText(screen, 'Kimi is writing…'));
  assert.equal(suggestionsOf(source).length, 1, 'what the stream wrote waits as a suggestion');
});

test('a stream that gives two blocks or columns one id, or one that is no id, draws them all as it is written', async () => {
  const source = createJinshuSource({ key: 'w3', defaultDoc: lessonDoc() });
  const { screen, settle } = await mountLive(source);
  const writer = agentAs(source, { kind: 'agent', id: 'helper', label: 'Kimi' });
  writer.read();
  const stream = writer.stream({ at: { end: 'doc' }, mode: 'direct' });
  for (const piece of ['<p id="n">One.</p><p id="n">Tw', 'o.</p><p id="My part">Three.</p>', '<columns><col id="c"><p>Four.</p></col><col id="c"><p>Five.</p></col></columns><p id="p1">Six']) {
    stream.push(piece);
    await new Promise(resolve => setTimeout(resolve, 60));
    await settle();
  }
  await settle();
  for (const word of ['One.', 'Two.', 'Three.', 'Four.', 'Five.', 'Six']) assert.ok(hasText(screen, word), word);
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
  await tools.edit({ key: 'w3', ops: [{ op: 'delete', id: 'p1' }, { op: 'delete', id: 'p2' }, { op: 'delete', id: 'p3' }], mode: 'direct' });
  await settle();
  assert.ok(screen.getByText('Held as a suggestion: a large change'));
  source.answerAllSuggestions('reject');
  await settle();
  applyBatch(source, { batchId: 'b1', origin: { kind: 'person', id: 'editor' }, base: source.getState().revision, ops: [{ op: 'edit', id: 'p1', find: 'First', replace: 'Mine' }] });
  await saved(source, settle);
  await settle();
  assert.ok(screen.getByText('A newer version is saved'));
  assert.equal(screen.queryAll(n => n.props.role === 'dialog').length, 0);
  const since = source.getState().revision;
  pressText(screen, 'Overwrite with mine');
  await settle();
  await flush();
  assert.equal(conflictOf(source), undefined);
  assert.ok(!hasText(screen, 'A newer version is saved'));
  const read = await tools.call('jinshu_read', { key: 'w3', since });
  assert.deepEqual(read.data.reviews.map(r => [r.kind, r.answer]), [['conflict', 'mine']]);
});

test('drag reorder: a block dropped by its grip lands there, as one undo step noted like the menu\'s move', async () => {
  const source = createJinshuSource({ key: 'w3', defaultDoc: lessonDoc() });
  const { screen, settle } = await mountLive(source);
  screen.press(openerOf(screen, 'p1'));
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
  assert.ok(screen.getByText('Moved a block down: “First paragraph.”'));
  assert.ok(screen.getByText('Moved a block up: “Third.”'));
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
  applyBatch(source, { batchId: 'b1', origin: { kind: 'person', id: 'editor' }, base: source.getState().revision, ops: [{ op: 'delete', id: 'p3', noteWord: { key: '@jinshu.note.delete' } }] });
  const { screen, settle } = await mountLive(source, { ...desk, ...zh.env });
  screen.press(byLabel(screen, '修改记录'));
  await settle();
  assert.ok(screen.getByText('删除块：“Third.”'));
  assert.ok(screen.getByText('你'));
});

test('table: the grid scrolls inside its frame, in the reader and in the editor', async () => {
  const doc = createDocument({ blocks: [table(['Package', 'Path', 'Role'], [['jinshu', '@liulidesign/jinshu/schema', 'types']], { id: 't' })] });
  const phone = await mountLive(createJinshuSource({ key: 'w3', defaultDoc: doc }), { pointer: 'coarse', sizeClass: 'compact' });
  assert.equal(phone.screen.getByTestId('w3-block-t-scroll').tag, 'scroll');
  const desktop = await mountLive(createJinshuSource({ key: 'w3', defaultDoc: doc }));
  assert.equal(desktop.screen.getByTestId('w3-table-editor-t-scroll').tag, 'scroll');
  assert.ok(hasLabel(desktop.screen, 'Edit row 1, column 2: @liulidesign/jinshu/schema'), 'a closed field is named by what it holds too');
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
  screen.press(byLabel(screen, 'Edit code'));
  await settle();
  assert.ok(hasLabel(screen, 'Code'), 'the code field is open');
  assert.equal(numbers().text ?? numbers().props.text, '1\n2\n3');
});

test('table: an active cell offers Add row and Add column above the table', async () => {
  const doc = createDocument({ blocks: [table(['A'], [['1']], { id: 't' })] });
  const source = createJinshuSource({ key: 'w3', defaultDoc: doc });
  const { screen, settle } = await mountLive(source);
  assert.ok(!hasText(screen, 'Add row'), 'no toolbar on an idle table');
  screen.press(byLabel(screen, 'Edit row 1, column 1'));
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
  await tools.edit({ key: 'w3', mode: 'suggest', note: 'Bold', ops: [{ op: 'edit', id: 'p1', find: 'First', replace: '<b>First</b>' }] });
  await settle();
  const sug = suggestionsOf(source)[0];
  if (sug.kind === 'range') {
    assert.ok(hasText(screen, 'Formatting only'));
  } else {
    // A block suggestion keeps its op diff; the case this guards is the range form.
    assert.ok(hasText(screen, 'First'));
  }
  assert.ok(!hasText(screen, 'First paragraph.First paragraph.'));
});

test('suggestion card: new words for a list item, or a paragraph in a quote, stand beside the words they replace', async () => {
  const doc = createDocument({ title: 'W', blocks: [list('bullet', [listItem('New menu is out', { id: 'i1' }), listItem('Printer swapped', { id: 'i2' })], { id: 'l' }), quote([paragraph('Quoted words', { id: 'q1' })], { id: 'q' })] });
  const source = createJinshuSource({ key: 'w3', defaultDoc: doc });
  const { screen, settle } = await mountLive(source);
  const tools = toolsOver({ w3: source });
  await tools.edit({ key: 'w3', mode: 'suggest', ops: [{ op: 'edit', id: 'i2', find: 'Printer swapped', replace: 'Till printer replaced on Wednesday' }] });
  await tools.edit({ key: 'w3', mode: 'suggest', ops: [{ op: 'edit', id: 'q1', find: 'Quoted', replace: 'Cited' }] });
  await settle();
  const spans = screen.queryAll(n => n.tag === 'span').map(n => n.text);
  assert.deepEqual(spans, ['Printer swapped', 'Till printer replaced on Wednesday', 'Quo', 'Ci', 'ted words']);
});

test('paste: paragraphs or Markdown become blocks in one undo step; a soft line break stays text', async () => {
  const source = createJinshuSource({ key: 'w3', defaultDoc: lessonDoc() });
  const { screen, settle } = await mountLive(source);
  screen.press(openerOf(screen, 'p1'));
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

  screen.press(openerOf(screen, 'p2'));
  await settle();
  assert.equal(screen.paste(byLabel(screen, 'Edit paragraph'), { text: 'line one\nline two' }).prevented, false, 'the field takes it as text');
  await settle();
  assert.equal(source.getState().doc.blocks.length, 4);
});

test('paste: a letter keeps its lines, and "Paste as plain text" reads no Markdown', async () => {
  const paste = async event => {
    const { source, screen, settle } = await liveDoc([paragraph('', { id: 'p' })]);
    screen.press(openerOf(screen, 'p'));
    await settle();
    screen.paste(only(screen), event);
    await settle();
    screen.key(only(screen), 'Escape');
    await settle();
    return source.getState().doc;
  };
  const lines = doc => doc.blocks.map(b => [b.type, b.runs.map(run => ('break' in run ? '\n' : run.text)).join('')]);
  assert.deepEqual(lines(await paste({ text: 'Dear Ann,\nthanks.\n\nBest,\nBob' })), [['paragraph', 'Dear Ann,\nthanks.'], ['paragraph', 'Best,\nBob']]);
  const plain = '# not a heading\n- **a**\n\nEnd';
  assert.deepEqual(lines(await paste({ text: plain, plain: true })), [['paragraph', '# not a heading\n- **a**'], ['paragraph', 'End']]);
  assert.deepEqual(lines(await paste({ text: '**a** $x$', plain: true })), [['paragraph', '**a** $x$']]);
});

const pastedPage = `<html><head><meta charset="utf-8"><style>h2 { color: red }</style></head><body><!--StartFragment-->
<h2 style="margin:0">Limits</h2><p>A <b>limit</b> <a href="https://example.com/l">explained</a><script>alert(1)</script></p>
<ul><li>one</li><li>two</li></ul><!--EndFragment--></body></html>`;

test('paste HTML: blocks split the paragraph at the caret and go in between, in one undo step', async () => {
  const source = createJinshuSource({ key: 'w3', defaultDoc: lessonDoc() });
  const { screen, settle } = await mountLive(source);
  screen.press(openerOf(screen, 'p1'));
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

test('paste: blocks whose random ids came out the same, or are used in the document, all go in', async () => {
  for (const isUsed of [false, true]) {
    const source = createJinshuSource({ key: 'w3', defaultDoc: createDocument({ blocks: [paragraph('First paragraph.', { id: 'a' }), paragraph('Last.', { id: 'b_00000000' })] }) });
    const { screen, settle } = await mountLive(source);
    screen.press(openerOf(screen, 'a'));
    await settle();
    const math = runInContext('Math', screen.host);
    const { random } = math;
    let drawn = 0;
    math.random = () => (drawn++ < (isUsed ? 8 : 24) ? (isUsed ? 0 : 0.5) : random());
    try {
      screen.paste(byLabel(screen, 'Edit paragraph'), { text: 'one\ntwo\nthree', html: '<p>one</p><p>two</p><p>three</p>', selection: { start: 16, end: 16 } });
      await settle();
    } finally { math.random = random; }
    const { blocks } = source.getState().doc;
    assert.deepEqual(blocks.map(b => plainText(b.runs)), ['First paragraph.one', 'two', 'three', 'Last.']);
    assert.equal(new Set(blocks.map(b => b.id)).size, 4);
  }
});

test('paste: every word goes in wherever it is pasted, one line after the other where a place holds no blocks', async () => {
  const words = 'Groceries Bakery bread rye milk Price Plan 299 Family Install npm ci Restart now end'.split(' ');
  const copies = {
    html: { html: '<h2>Groceries</h2><ul><li>Bakery<ul><li>bread<ul><li>rye</li></ul></li></ul></li><li>milk</li></ul><table><tr><th>Price</th><th>Plan</th></tr><tr><td><pre>299</pre></td><td><pre>Family</pre></td></tr></table><pre>Install\n<code>npm ci</code>\nRestart now</pre><p>end</p>', text: words.join('\n') },
    markdown: { text: '## Groceries\n\n- Bakery\n  - bread\n    - rye\n- milk\n\n| Price | Plan |\n| --- | --- |\n| 299 | Family |\n\n```\nInstall\nnpm ci\nRestart now\n```\n\nend' },
  };
  const places = {
    paragraph: [() => paragraph('', { id: 'x' })],
    heading: [() => heading(2, '', { id: 'x' })],
    'list item': [() => list('bullet', [listItem('', { id: 'x' })], { id: 'l' })],
    cell: [() => table(['a', 'b'], [['', 'd']], { id: 'x' }), 'Edit row 1, column 1'],
    title: [() => callout('info', [paragraph('Body')], { id: 'x', title: [run('')] }), 'Callout title'],
    summary: [() => details([run('')], [paragraph('Body')], { id: 'x' }), 'Summary'],
  };
  for (const [place, [block, label]] of Object.entries(places)) {
    for (const [kind, copy] of Object.entries(copies)) {
      const { source, screen, settle } = await liveDoc([block()]);
      screen.press(label ? screen.queryAll(n => labelOf(n)?.startsWith(label))[0] : openerOf(screen, 'x'));
      await settle();
      const { prevented } = screen.paste(only(screen), copy);
      await settle();
      const said = prevented ? source.getState().doc.blocks.flatMap(textFields).map(field => field.text).join('\n') : copy.text;
      assert.deepEqual(said.split(/[^\w]+/).filter(word => words.includes(word)), words, `${kind} into a ${place}: ${said}`);
    }
  }
});

test('paste HTML: one paragraph goes in at the caret with its marks; an unsafe link keeps only its words', async () => {
  const source = createJinshuSource({ key: 'w3', defaultDoc: lessonDoc() });
  const { screen, settle } = await mountLive(source);
  screen.press(openerOf(screen, 'p2'));
  await settle();
  const at = 'Second '.length;
  const html = '<meta charset="utf-8"><b style="font-weight:normal" id="docs-internal-guid-1"><span style="font-weight:700">bold</span> <a href="javascript:alert(1)">and</a> <em>new</em> </b>';
  assert.equal(screen.paste(byLabel(screen, 'Edit paragraph'), { text: 'bold and new ', html, selection: { start: at, end: at } }).prevented, true);
  await settle();
  const blocks = source.getState().doc.blocks;
  assert.equal(blocks.length, 4, 'no new block');
  assert.deepEqual(blocks[2].runs, [{ text: 'Second ' }, { text: 'bold', bold: true }, { text: ' and ' }, { text: 'new', italic: true }, { text: ' paragraph.' }]);
  assert.equal(byLabel(screen, 'Edit paragraph').props.inputValue, 'Second **bold** and *new* paragraph.');
});

test('a paste right against a word or a number is read as it is anywhere else', async () => {
  for (const [what, copy, expected, before = ''] of [
    ['paragraphs', { text: 'Room 1\n\nRoom 2' }, [[{ text: 'Go to Room 1' }], [{ text: 'Room 2nd floor' }]], 'Go to '],
    ['marks in HTML', { text: 'Room 1 to 2', html: '<p><b>Room</b> 1 to 2</p>' }, [[{ text: 'Room', bold: true }, { text: ' 1 to 2nd floor' }]]],
  ]) {
    const { source, screen, settle } = await liveDoc([paragraph(`${before}nd floor`, { id: 'x' })]);
    screen.press(openerOf(screen, 'x'));
    await settle();
    assert.equal(screen.paste(only(screen), { ...copy, selection: { start: before.length, end: before.length } }).prevented, true, what);
    await settle();
    assert.deepEqual(source.getState().doc.blocks.map(block => block.runs), expected, what);
  }
});

test('paste HTML: its words are letters; one line or Markdown copied from a code editor is read as it is typed', async () => {
  const editor = inner => `<meta charset="utf-8"><div style="color: #ccc;font-family: Menlo, monospace;white-space: pre;">${inner}</div>`;
  const bold = [{ text: 'so ' }, { text: 'more', bold: true }];
  for (const [text, html, runs] of [
    ['so **more**', '<span>so **more**</span>', [{ text: 'so **more**' }]],
    ['C:\\_notes and $x$', '<p>C:\\_notes and $x$</p>', [{ text: 'C:\\_notes and $x$' }]],
    ['one ~~two~~', '<span style="color: rgb(0, 0, 0); font-family: Arial;">one ~~two~~</span>', [{ text: 'one ~~two~~' }]],
    ['so **more**', editor('<div>so <span style="color: #d19a66;">**more**</span></div>'), bold],
    ['so **more**', '<span style="color: #abb2bf;">so </span><span style="color: #d19a66;font-weight: bold;">**more**</span>', bold],
    ['so **more**', undefined, bold],
  ]) {
    const { source, screen, settle } = await liveDoc([paragraph('Third', { id: 'x' })]);
    screen.press(openerOf(screen, 'x'));
    await settle();
    screen.paste(only(screen), { text, ...(html ? { html } : {}), selection: { start: 0, end: 5 } });
    screen.blur(only(screen));
    await settle();
    assert.deepEqual(source.getState().doc.blocks[0].runs, runs, html ?? 'text alone');
  }
  const { source, screen, settle } = await liveDoc([paragraph('', { id: 'x' })]);
  screen.press(openerOf(screen, 'x'));
  await settle();
  screen.paste(only(screen), { text: '## Plan\n\n- **one**', html: editor('<div>## Plan</div><br><div>- **one**</div>') });
  await settle();
  assert.deepEqual(source.getState().doc.blocks.map(block => block.type), ['heading', 'list']);
});

const pastedBeside = {
  paragraph: { block: text => paragraph(text, { id: 'x' }), of: doc => doc.blocks, rest: 'paragraph' },
  heading: { block: text => heading(2, text, { id: 'x' }), of: doc => doc.blocks, rest: 'heading' },
  'paragraph in a quote': { block: text => quote([paragraph(text, { id: 'x' })], { id: 'q' }), of: doc => doc.blocks.flatMap(block => block.blocks ?? [block]), rest: 'paragraph' },
  'list item': { open: 'Edit item 1', block: text => list('bullet', [listItem(text, { id: 'x' })], { id: 'l' }), of: doc => doc.blocks[0].items },
  'done task': { open: 'Edit to-do 1, done', block: text => list('task', [listItem(text, { id: 'x', checked: true })], { id: 'l' }), of: doc => doc.blocks[0].items },
};
const pastedKinds = {
  'a heading': { html: '<h3>Pasta</h3>', text: 'Pasta' },
  'a heading and a line': { text: '### Pasta\n\nBoil it' },
  'two lines': { html: '<p>Pasta</p><p>Boil it</p>', text: 'Pasta\nBoil it' },
  'a list': { text: '- Pasta\n- Boil it' },
};
for (const [place, { block, of, rest, open }] of Object.entries(pastedBeside)) {
  test(`blocks pasted into a ${place} leave it what it is, wherever the caret is; only an empty one is replaced`, async () => {
    for (const [what, copy] of Object.entries(pastedKinds)) {
      for (const [at, text, end] of [[0, 'Cook'], [2, 'Cook'], [4, 'Cook'], [0, 'Cook', 2], [0, 'Cook', 4], [0, '']]) {
        const { source, screen, settle } = await liveDoc([block(text)]);
        const said = `${what} at ${at}${end ? ` to ${end}` : ''} of "${text}"`;
        screen.press(open ? byLabel(screen, open) : openerOf(screen, 'x'));
        await settle();
        const was = source.getState().doc;
        assert.equal(screen.paste(only(screen), { ...copy, selection: { start: at, end: end ?? at } }).prevented, true, said);
        await settle();
        const { doc } = source.getState();
        const [before, after] = [text.slice(0, at), text.slice(end ?? at)];
        const letters = blocks => blocks.flatMap(textFields).map(field => field.text).join('').replace(/\s/g, '');
        assert.equal(letters(doc.blocks), `${before}Pasta${what === 'a heading' ? '' : 'Boilit'}${after}`, said);
        const own = of(doc).find(({ id }) => id === 'x');
        const [old] = of(was);
        if (before || after) {
          assert.deepEqual([own.type, own.level, own.checked], [old.type, old.level, old.checked], said);
          assert.ok(before ? plainText(own.runs).startsWith(before) : plainText(own.runs) === after, `${said}: "${plainText(own.runs)}"`);
          if (before && after && rest) assert.deepEqual([of(doc).at(-1).type, of(doc).at(-1).level], [old.type, old.level], `${said}: its end`);
        } else assert.equal(plainText(of(doc)[0].runs ?? of(doc)[0].items[0].runs), 'Pasta', `${said}: nothing empty is left`);
        source.undo();
        await settle();
        assert.deepEqual(source.getState().doc.blocks, was.blocks, `${said}, undone in one step`);
      }
    }
  });
}

const wordFields = {
  'a paragraph': { blocks: [paragraph('Some words', { id: 'x' })], open: 'x' },
  'a heading': { blocks: [heading(2, 'Some words', { id: 'x' })], open: 'x' },
  'a list item': { blocks: [list('bullet', [listItem('Some words', { id: 'x' })])], open: 'Edit item 1' },
  'a cell': { blocks: [table(['Head', 'b'], [['Some words', 'd']], { id: 't' })], open: 'Edit row 1, column 1' },
  'a callout’s title': { blocks: [callout('info', [paragraph('Body')], { title: [run('Some words')] })], open: 'Callout title' },
  'a formula': { blocks: [mathBlock('Some words', { id: 'x' })], open: 'x' },
  code: { blocks: [codeBlock('Some words', { id: 'c' })], open: 'Edit code', field: 'Code' },
  'the name of code': { blocks: [codeBlock('let a', { id: 'c', filename: 'Some words' })], open: 'Edit code', field: 'File name' },
  'the title': { blocks: [paragraph('Body')], open: 'Edit document title', field: 'Document title' },
  'a caption': { blocks: [image('https://cdn.example/a.png', { id: 'img', alt: 'A chart' })], open: 'A chart', steps: ['Add a caption'], field: 'Caption', typed: 'Some words' },
  'the Markdown': { blocks: [paragraph('Some words')], open: 'Edit as Markdown', field: 'Markdown text' },
  'the words to find': { blocks: [paragraph('Body')], open: 'Find and replace', field: 'Find text', typed: 'Some words' },
};
for (const [place, { blocks, open, steps = [], field, typed }] of Object.entries(wordFields)) {
  test(`a paste with no text into ${place} puts in the words of its HTML, or changes nothing`, async () => {
    for (const [what, copy] of Object.entries({ HTML: { html: '<p>Fresh <b>news</b></p>' }, files: { files: [{ path: 'lx://temp/a.png', type: 'image/png', name: 'a.png', size: 5 }] }, nothing: {} })) {
      for (const [start, end] of [[5, 5], [5, 10]]) {
        const source = createJinshuSource({ key: 'w3', defaultDoc: createDocument({ title: 'Some words', blocks }) });
        const { screen, settle } = await mountLive(source, desk, SOURCE_TOOL);
        screen.press(open === 'x' ? openerOf(screen, 'x') : screen.queryAll(n => labelOf(n)?.startsWith(open))[0]);
        await settle();
        for (const step of steps) {
          pressText(screen, step);
          await settle();
        }
        const place_ = () => (field ? screen.queryAll(n => (n.tag === 'input' || n.tag === 'textarea') && labelOf(n) === field)[0] : only(screen));
        if (typed) screen.type(place_(), typed);
        await settle();
        const was = place_().props.inputValue;
        assert.ok(was.includes('Some words'), was);
        const [from, to] = [was.indexOf('Some words') + start, was.indexOf('Some words') + end];
        assert.equal(screen.paste(place_(), { text: '', ...copy, selection: { start: from, end: to } }).prevented, true, `${what}, ${start} to ${end}`);
        await settle();
        const now = place_().props.inputValue.replace(/\*\*/g, '');
        assert.equal(now, what === 'HTML' ? `${was.slice(0, from)}Fresh news${was.slice(to)}` : was, `${what}, ${start} to ${end}`);
      }
    }
  });
}

test('markdown document: the menus and property editors offer only what Markdown holds', async () => {
  const doc = createDocument({ blocks: [paragraph('Intro', { id: 'p' }), callout('info', [paragraph('Note', { id: 'cp' })], { id: 'c' })] });
  const source = createJinshuSource({ key: 'w3', defaultDoc: doc, format: 'markdown', media: { pick: async () => null } });
  const { screen, settle } = await mountLive(source);
  screen.press(openerOf(screen, 'p'));
  await settle();
  screen.selectText(byLabel(screen, 'Edit paragraph'), 0, 5);
  await settle();
  assert.ok(hasLabel(screen, 'Bold'));
  for (const label of ['Underline', 'Highlight', 'Superscript', 'Subscript']) assert.ok(!hasLabel(screen, label), label);
  screen.type(byLabel(screen, 'Edit paragraph'), '/');
  await settle();
  for (const text of ['Image', 'Table', 'Callout']) assert.ok(hasText(screen, text), text);
  for (const text of ['Video', 'Audio', 'File', 'Toggle', 'Columns']) assert.ok(!hasText(screen, text), text);
  screen.press(openerOf(screen, 'cp'));
  await settle();
  assert.ok(hasLabel(screen, 'Edit paragraph'), 'its text opens in place');
  assert.ok(!hasLabel(screen, 'Callout title'));
});

test('source mode: the document as Markdown, applied back as one batch of only the changed blocks', async () => {
  const source = createJinshuSource({ key: 'w3', defaultDoc: lessonDoc() });
  const { screen, settle } = await mountLive(source, desk, SOURCE_TOOL);
  screen.press(byLabel(screen, 'Edit as Markdown'));
  await settle();
  const field = () => byLabel(screen, 'Markdown text');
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
  assert.ok(!hasLabel(screen, 'Markdown text'), 'back to blocks');
  source.undo();
  assert.equal(source.getState().doc.title, 'Week 3');
});

test('source mode: an agent change meanwhile refuses the text and keeps it', async () => {
  const source = createJinshuSource({ key: 'w3', defaultDoc: lessonDoc() });
  const { screen, settle } = await mountLive(source, desk, SOURCE_TOOL);
  screen.press(byLabel(screen, 'Edit as Markdown'));
  await settle();
  await toolsOver({ w3: source }).edit({ key: 'w3', ops: [{ op: 'edit', id: 'p2', find: 'Second', replace: 'Agent' }], mode: 'direct' });
  await settle();
  const field = byLabel(screen, 'Markdown text');
  const mine = field.props.inputValue.replace('Second paragraph.', 'Mine.');
  screen.type(field, mine);
  await settle();
  screen.press(byLabel(screen, 'Back to blocks'));
  await settle();
  assert.equal(plainText(source.getState().doc.blocks[2].runs), 'Agent paragraph.');
  assert.ok(hasText(screen, 'These blocks changed while you were editing. Your Markdown is still here; applying it may replace the newer edits.'));
  const kept = byLabel(screen, 'Markdown text');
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
    screen.press(openerOf(screen, id));
    await settle();
    screen.type(only(screen), '');
    await keyIn({ screen, settle }, text);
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
  assert.equal(source.getState().doc.blocks[3].type, 'quote');
  await keyIn({ screen, settle }, '[!WARNING]');
  assert.equal(source.getState().doc.blocks[3].type, 'quote');
  await keyIn({ screen, settle }, ' Careful');
  b = source.getState().doc.blocks[3];
  assert.equal(b.type, 'callout');
  assert.equal(b.tone, 'warning');
  assert.equal(byLabel(screen, 'Edit paragraph').props.inputValue, 'Careful', 'the caret is in its text');
  screen.press(openerOf(screen, 'h'));
  await settle();
  // A new empty paragraph for the last two rules.
  applyBatch(source, { batchId: 'n', origin: { kind: 'person', id: 'editor' }, base: source.getState().revision, ops: [{ op: 'insert', at: { end: 'doc' }, blocks: [paragraph('', { id: 'm' }), paragraph('', { id: 't' })] }] });
  await settle();
  await typeInto('m', '$$');
  assert.equal(source.getState().doc.blocks[4].type, 'math');
  assert.equal(screen.key(byLabel(screen, 'Edit equation'), 'Enter').prevented, true, 'the formula has no empty first line');
  screen.press(openerOf(screen, 't'));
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

  screen.press(openerOf(screen, 'a'));
  await settle();
  await typeKeys('Edit paragraph', '- [x] ');
  let list = source.getState().doc.blocks[0];
  assert.equal(list.type, 'list');
  assert.equal(list.style, 'task', 'the box after "- " makes it a task list');
  assert.equal(list.items[0].checked, true);
  assert.deepEqual(list.items[0].runs, [], 'no starter text in the item');
  await typeKeys('Edit to-do 1, done', 'Tripod');
  screen.key(byLabel(screen, 'Edit to-do 1, done'), 'Enter');
  await settle();
  list = source.getState().doc.blocks[0];
  assert.equal(plainText(list.items[0].runs), 'Tripod');
  assert.ok(hasLabel(screen, 'Edit to-do 2, not done'), 'Enter opened the next item');
  screen.key(byLabel(screen, 'Edit to-do 2, not done'), 'Enter');
  await settle();
  assert.ok(hasLabel(screen, 'Edit paragraph'), 'Enter on the empty item leaves the list into a paragraph');

  screen.press(openerOf(screen, 'b'));
  await settle();
  await typeKeys('Edit paragraph', '> x');
  const quote = source.getState().doc.blocks.find(blk => blk.id === 'b');
  assert.equal(quote.type, 'quote');
  assert.equal(byLabel(screen, 'Edit paragraph').props.inputValue, 'x', 'the quote opens holding what was typed');
  screen.key(byLabel(screen, 'Edit paragraph'), 'Escape');
  await settle();

  screen.press(openerOf(screen, 'c'));
  await settle();
  await typeKeys('Edit paragraph', '```py');
  assert.equal(source.getState().doc.blocks.find(blk => blk.id === 'c').type, 'paragraph', 'a fence waits for Enter');
  screen.key(byLabel(screen, 'Edit paragraph'), 'Enter');
  await settle();
  const code = source.getState().doc.blocks.find(blk => blk.id === 'c');
  assert.equal(code.type, 'code');
  assert.equal(code.language, 'py');
});

test('a very long document opens from a source served directly', async () => {
  const blocks = Array.from({ length: 2_200 }, (_, n) => paragraph(`Line ${n} ${'word '.repeat(50)}`, { id: `p${n}` }));
  const source = createJinshuSource({ key: 'w3', defaultDoc: createDocument({ blocks }) });
  const { screen } = await mountLive(source);
  assert.ok(openerOf(screen, 'p0'));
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
  screen.press(openerOf(screen, 'p'));
  await settle();
  screen.type(byLabel(screen, 'Edit paragraph'), 'Intro, longer');
  await settle();
  assert.ok(hasText(screen, 'Saving…'), 'typed text counts as a change at once');
  assert.ok(!hasLabel(screen, 'Save'));
  screen.type(byLabel(screen, 'Edit paragraph'), 'Intro, longer pinyin', { composing: true });
  await new Promise(resolve => setTimeout(resolve, 1700));
  await settle();
  assert.deepEqual(saves, ['Intro, longer pinyin\n']);
  assert.equal(byLabel(screen, 'Edit paragraph').props.inputValue, 'Intro, longer pinyin');
  assert.ok(hasLabel(screen, 'Edit paragraph'), 'still typing in the same field');
  assert.ok(hasText(screen, 'Saved'));
});

test('auto-save: a draft of an earlier run is unsaved, with Save beside it, until the person keeps it; then it saves', async () => {
  const device = new Map();
  const storage = { get: async key => structuredClone(device.get(key)), set: async (key, value) => void device.set(key, structuredClone(value)), delete: async key => void device.delete(key) };
  const saves = [];
  const open = save => createJinshuSources(() => ({ storage, saveMode: 'auto', load: async () => ({ doc: lessonDoc(), version: 'v1' }), save })).open('w3');
  const first = await open(() => new Promise(() => {}));
  applyBatch(first, { batchId: 'x', origin: { kind: 'person', id: 'local' }, base: first.getState().revision, ops: [{ op: 'edit', id: 'p3', find: 'Third', replace: 'Last' }] });
  await flush();
  const { screen, settle } = await mountLive(await open(async ({ doc }) => (saves.push(plainText(findBlockById(doc, 'p3').runs)), { status: 'saved', version: 'v2' })));
  assert.deepEqual([hasText(screen, 'Saving…'), hasLabel(screen, 'Save')], [false, true]);
  pressText(screen, 'Keep my changes');
  await settle();
  assert.ok(hasText(screen, 'Saving…'));
  await new Promise(resolve => setTimeout(resolve, 1_700));
  await settle();
  assert.ok(hasText(screen, 'Saved'));
  assert.equal(saves.length, 1);
  assert.match(saves[0], /^Last/);
});

/** The editor on a page whose "Close editor" takes it away. */
async function mountClosing(source) {
  const screen = await renderPage(
    linked => `import { useLocal, useView } from '@lingxia/view';
import { JinshuEditor } from ${JSON.stringify(`${linked}/src/JinshuEditor/JinshuEditor`)};
export function render() {
  const { actions } = useView();
  const open = useLocal(true);
  return (
    <page>
      <button aria-label="Close editor" onClick={() => open.set(false)}><text>Close</text></button>
      {open.value && actions?.syncDoc ? <JinshuEditor channel={actions.syncDoc} docKey="w3" ${SOURCE_TOOL} confirmLeave={false} /> : <view />}
    </page>
  );
}
`,
    { env: desk, channels: { syncDoc: (params, channel) => serveOn(source, params, channel) } },
  );
  await screen.settle();
  return screen;
}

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
  const screen = await mountClosing(source);
  screen.press(openerOf(screen, 'p'));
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
  screen.press(openerOf(screen, 'p'));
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
  plain.screen.press(openerOf(plain.screen, 'p'));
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
  screen.press(openerOf(screen, 'q'));
  await settle();
  assert.deepEqual(dimmed(screen), ['p', 'l']);
  const plain = await mountLive(createJinshuSource({ key: 'w3', defaultDoc: doc }));
  plain.screen.press(openerOf(plain.screen, 'q'));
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

test('a page button opens the editor\'s find through `nav`, unless `tools` leaves find out', async () => {
  for (const [tools, isOpen] of [["['find']", true], ["['history']", false]]) {
    const screen = await renderPage(linked => `import { JinshuEditor, useJinshuNav } from ${JSON.stringify(`${linked}/src/index`)};
import { createDocument, paragraph } from ${JSON.stringify(`${linked}/src/schema/index`)};
const doc = createDocument({ blocks: [paragraph('One.', { id: 'p1' })] });
export function render() {
  const nav = useJinshuNav();
  return <page><button data-testid="find" onClick={() => nav.openFind()}><text>Find it</text></button><JinshuEditor doc={doc} onChange={() => {}} nav={nav} tools={${tools}} /></page>;
}
`, { env: desk });
    screen.press(screen.getByTestId('find'));
    await screen.settle();
    assert.equal(screen.queryAll(n => n.tag === 'input' && labelOf(n) === 'Find text').length > 0, isOpen, tools);
  }
});

test('source mode: a Markdown document shows its file as written, and an edit keeps the untouched bytes', async () => {
  const md = '---\ntags: [a]\n---\n\n# Notes\n\nA soft\nwrapped line.\n\n| A | B |\n|:--|--:|\n| 1 | 2 |\n\nLast.\n';
  const files = [];
  const source = createJinshuSource({ key: 'w3', format: 'markdown', defaultText: md, save: async ({ text }) => (files.push(text), { status: 'saved', version: 'v2' }) });
  const { screen, settle } = await mountLive(source);
  screen.press(byLabel(screen, 'Edit as Markdown'));
  await settle();
  const field = byLabel(screen, 'Markdown text');
  assert.equal(field.props.inputValue, md);
  screen.type(field, md.replace('Last.', 'End.'));
  await settle();
  screen.press(byLabel(screen, 'Back to blocks'));
  await settle();
  await saved(source, settle);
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
    assert.ok(!hasText(waiting, "This document doesn't exist"), `${name}: loading is not "not there"`);
    assert.equal(waiting.queryAll(n => n.props.ariaLabel === 'Loading document…').length, 1, `${name}: the skeleton says it is loading`);
    const failed = await mount(channel => void setTimeout(() => channel.close({ code: 'E_NOT_FOUND', message: 'no such document' }), 0));
    await flush();
    await failed.settle();
    assert.ok(hasText(failed, "This document doesn't exist"), `${name}: a failed channel says so`);
    assert.ok(!hasText(failed, 'Retry'), `${name}: trying again would not find it`);
  }
});

test('toolbar inserts: the wide bottom pill offers quick inserts and `+`; an empty line becomes the block, an open block saves and closes first', async () => {
  const doc = createDocument({ blocks: [heading(2, 'Notes', { id: 'h' }), paragraph('Intro', { id: 'p' }), paragraph('', { id: 'e' })] });
  const source = createJinshuSource({ key: 'w3', defaultDoc: doc });
  const { screen, settle } = await mountLive(source);
  screen.press(openerOf(screen, 'e'));
  await settle();
  screen.press(screen.getByTestId('w3-toolbar-add'));
  await settle();
  pressText(screen, 'Quote');
  await settle();
  assert.equal(source.getState().doc.blocks[2].type, 'quote', 'the empty line became the quote');
  screen.type(byLabel(screen, 'Edit paragraph'), 'Said');
  await settle();
  screen.press(byLabel(screen, 'Insert Table'));
  await settle();
  screen.press(byLabel(screen, 'Insert a table, 3 by 3'));
  await settle();
  const blocks = source.getState().doc.blocks;
  assert.deepEqual(blocks.map(b => b.type), ['heading', 'paragraph', 'quote', 'table']);
  assert.equal(plainText(blocks[2].blocks[0].runs), 'Said', 'the open quote saved, with no starter text');
  assert.ok(!hasLabel(screen, 'Edit paragraph'), 'and closed');
  assert.ok(hasLabel(screen, 'Header, column 1'), 'the caret is in the table');

  const phone = await mountLive(createJinshuSource({ key: 'w3', defaultDoc: doc }), { sizeClass: 'compact', pointer: 'coarse', viewport: { width: 390, height: 844 } });
  assert.ok(!hasLabel(phone.screen, 'Insert Table'), 'a phone keeps the idle bottom bar short');
  assert.ok(hasLabel(phone.screen, 'Insert'));
});

test('auto-save: text typed in an open quote saves after a pause, and the quote stays open', async () => {
  const saves = [];
  const doc = createDocument({ blocks: [quote([paragraph('Said', { id: 'qp' })], { id: 'q' })] });
  const source = createJinshuSource({
    key: 'w3',
    defaultDoc: doc,
    format: 'markdown',
    saveMode: 'auto',
    save: async ({ text }) => (saves.push(text), { status: 'saved', version: `v${saves.length + 1}` }),
  });
  const { screen, settle } = await mountLive(source);
  screen.press(openerOf(screen, 'qp'));
  await settle();
  screen.type(byLabel(screen, 'Edit paragraph'), 'Said twice');
  await settle();
  await new Promise(resolve => setTimeout(resolve, 1700));
  await settle();
  assert.deepEqual(saves, ['> Said twice\n']);
  assert.ok(hasLabel(screen, 'Edit paragraph'), 'still typing in the quote');
});

test('toolbars: every button that shows only an icon names itself in a hint', async () => {
  const doc = createDocument({ blocks: [paragraph('Intro', { id: 'p' }), table(['A', 'B'], [['1', '2']], { id: 't' })] });
  const { screen, settle } = await mountLive(createJinshuSource({ key: 'w3', defaultDoc: doc }));
  screen.press(openerOf(screen, 'p'));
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
  screen.press(openerOf(screen, 'h'));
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
  for (const [kind, field] of [['Quote', 'Edit paragraph'], ['Callout', 'Edit paragraph'], ['Toggle', 'Summary'], ['Bulleted list', 'Edit item 1']]) {
    screen.press(openerOf(screen, 'p'));
    await settle();
    screen.press(screen.getByTestId('w3-toolbar-add'));
    await settle();
    pressText(screen, kind);
    await settle();
    assert.equal(source.getState().doc.blocks.length, 2, `${kind} made a block`);
    screen.key(byLabel(screen, field), 'Escape');
    await settle();
    assert.deepEqual(source.getState().doc.blocks.map(b => b.id), ['p'], `${kind}: left empty, it went`);
    assert.ok(gapField(screen), `${kind}: the keys stay where it was`);
  }
  screen.press(openerOf(screen, 'p'));
  await settle();
  screen.press(screen.getByTestId('w3-toolbar-add'));
  await settle();
  pressText(screen, 'Quote');
  await settle();
  screen.type(byLabel(screen, 'Edit paragraph'), 'Kept');
  screen.key(byLabel(screen, 'Edit paragraph'), 'Escape');
  await settle();
  assert.deepEqual(source.getState().doc.blocks.map(b => b.type), ['paragraph', 'quote']);
});

test('format buttons in the bottom pill act on the selected words, keep them selected, show which marks are on, and come off again', async () => {
  const doc = createDocument({ blocks: [paragraph('Jinshu stores documents as JSON', { id: 'p' })] });
  const source = createJinshuSource({ key: 'w3', defaultDoc: doc });
  const { screen, settle } = await mountLive(source);
  assert.equal(byLabel(screen, 'Bold').props.enabled, 0, 'marks stay disabled until a text block is edited');
  screen.press(openerOf(screen, 'p'));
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

test('on a phone nothing in the toolbar or a block\'s menu ends the writing: a press leaves the keyboard, and a menu that closes gives it back', async () => {
  const source = createJinshuSource({ key: 'w3', defaultDoc: createDocument({ blocks: [paragraph('One', { id: 'a' }), paragraph('Two', { id: 'b' })] }) });
  const { screen, settle } = await mountLive(source, { pointer: 'coarse', sizeClass: 'compact' });
  screen.press(openerOf(screen, 'b'));
  await settle();
  const field = () => findIn(screen.root, n => typeof n.props.inputValue === 'string')[0];
  screen.type(field(), 'Twos');
  await settle();
  const opened = name => (name === 'Change block type' ? screen.getByTestId('w3-turn-into') : findIn(screen.root, n => n.props.ariaLabel === name)[0]);
  for (const name of ['Undo', 'Redo', 'Change block type', 'Block actions']) assert.equal(opened(name)?.props.keepFocus, 1, `${name} leaves the keyboard`);
  const asks = () => field().props.focusRequest ?? 0;
  for (const [menu, choice, want] of [['Change block type', 'Heading 2', ['paragraph', 'heading']], ['Block actions', 'Move up', ['heading', 'paragraph']]]) {
    const before = asks();
    screen.press(opened(menu));
    await settle();
    pressText(screen, choice);
    await settle();
    assert.deepEqual(source.getState().doc.blocks.map(b => b.type), want);
    assert.notEqual(asks(), before, `${choice}: the keys are back in the field`);
  }
  const items = await mountLive(createJinshuSource({ key: 'w4', defaultDoc: createDocument({ blocks: [list('bullet', [listItem('Item one'), listItem('Item two')], { id: 'l' })] }) }), { pointer: 'coarse', sizeClass: 'compact' });
  items.screen.press(findIn(items.screen.root, n => /Item two/.test(n.props.ariaLabel ?? '') && n.tag === 'button')[0]);
  await items.settle();
  for (const name of ['Outdent', 'Indent']) assert.equal(byLabel(items.screen, name).props.keepFocus, 1, `${name} leaves the keyboard`);
});

test('a menu that closes gives the keys back to what is written in, a list or code too, never to a block it does not belong to', async () => {
  const doc = createDocument({ blocks: [paragraph('One', { id: 'a' }), list('bullet', [listItem('Item one'), listItem('Item two')], { id: 'l' }), codeBlock('let a', { id: 'c' }), paragraph('Two', { id: 'b' })] });
  const { screen, asked, settle } = await mountLive(createJinshuSource({ key: 'w3', defaultDoc: doc }));
  const row = id => screen.queryAll(n => String(n.props.elementId ?? '').endsWith(`-r-${id}`))[0];
  const field = () => findIn(screen.root, n => typeof n.props.inputValue === 'string').at(-1);
  const asks = () => field().props.focusRequest ?? 0;
  const menuOf = id => findIn(row(id), n => n.props.ariaLabel === 'Block actions')[0];
  const through = async (id, choice) => {
    const before = asks();
    screen.press(menuOf(id));
    await settle();
    if (choice) pressText(screen, choice); else screen.press(menuOf(id));
    await settle();
    return asks() - before;
  };
  screen.press(openerOf(screen, 'a'));
  await settle();
  assert.equal(await through('a'), 1, 'its own menu');
  screen.fire(row('b'), 'onPointerEnter');
  await settle();
  assert.equal(await through('b'), 0, 'the page stays where the other block is');
  screen.fire(row('b'), 'onPointerLeave');
  await settle();
  assert.equal(await through('a', 'Ask agent'), 0, 'the app has the focus now');
  assert.deepEqual(asked, [{ ids: ['a'] }]);
  assert.equal(await through('a'), 1, 'and after that as before');
  screen.press(byLabel(screen, 'Edit code'));
  await settle();
  assert.equal(await through('c'), 1, 'code');
});

test('letters typed behind a marker before the page is drawn again are all kept, and those behind them', async () => {
  for (const [marker, type] of [['# ', 'heading'], ['- ', 'list'], ['1. ', 'list'], ['[] ', 'list'], ['> ', 'quote']]) {
    const source = createJinshuSource({ key: 'w3', defaultDoc: createDocument({ blocks: [paragraph('', { id: 'a' })] }) });
    const { screen, settle } = await mountLive(source);
    screen.press(openerOf(screen, 'a'));
    await settle();
    const field = () => findIn(screen.root, n => typeof n.props.inputValue === 'string').at(-1);
    // The field as it was drawn before the marker hears what a quick hand types.
    const { onInput } = field().props;
    for (const text of [...[...marker].map((_, i) => marker.slice(0, i + 1)), 'a', 'ab']) screen.host.__lingxiaDispatch(onInput, text, screen.now);
    await settle();
    assert.equal(field().props.inputValue, 'ab', marker);
    screen.type(field(), 'abc');
    screen.key(field(), 'Escape');
    await settle();
    const [block] = source.getState().doc.blocks;
    assert.deepEqual([block.type, documentToMarkdown(source.getState().doc).text.trim()], [type, `${marker === '[] ' ? '- [ ] ' : marker}abc`]);
  }
});

test('Enter divides a text where the caret is as it is pressed, however late the caret was last told', async () => {
  const source = createJinshuSource({ key: 'w3', defaultDoc: createDocument({ blocks: [paragraph('', { id: 'a' })] }) });
  const { screen, settle } = await mountLive(source);
  screen.press(openerOf(screen, 'a'));
  await settle();
  const field = () => findIn(screen.root, n => typeof n.props.inputValue === 'string').at(-1);
  screen.type(field(), 'hello');
  screen.type(field(), 'hello ');
  // Told once a frame: this one is from before the space.
  screen.selectText(field(), 5, 5);
  screen.key(field(), 'Enter', { selection: { start: 6, end: 6 } });
  await settle();
  assert.deepEqual(source.getState().doc.blocks.map(b => plainText(b.runs)), ['hello ', '']);
});

test('letters behind a marker are kept, too, where the field still has the marker before them', async () => {
  for (const [typed, type] of [[['-', '- ', '- a', '- ab'], 'list'], [['$', '$$', '$$a', '$$ab'], 'math']]) {
    const source = createJinshuSource({ key: 'w3', defaultDoc: createDocument({ blocks: [paragraph('', { id: 'a' })] }) });
    const { screen, settle } = await mountLive(source);
    screen.press(openerOf(screen, 'a'));
    await settle();
    const field = () => findIn(screen.root, n => typeof n.props.inputValue === 'string').at(-1);
    const { onInput } = field().props;
    for (const text of typed) screen.host.__lingxiaDispatch(onInput, text, screen.now);
    await settle();
    screen.key(field(), 'Escape');
    await settle();
    const [block] = source.getState().doc.blocks;
    assert.deepEqual([block.type, block.latex ?? plainText(block.items[0].runs)], [type, 'ab']);
  }
});

test('a key acts at its own caret also after an undo and beside what another wrote, before the field shows it or after', async () => {
  const cases = {
    'after an undo': [async ({ screen, field, settle }) => { screen.type(field(), 'one two!'); await settle(); screen.undo(field()); await settle(); }, 'one two'],
    'another wrote': [async ({ other, settle }) => { other('Z'); await settle(); }, 'Zone two'],
    'another wrote while a word composed': [async ({ screen, field, other, settle }) => {
      screen.type(field(), 'one two ha', { composing: true });
      other('Z');
      await settle();
      screen.type(field(), 'one two 哈', { composing: false });
      await settle();
    }, 'Zone two 哈'],
  };
  const open = async (text = 'one two') => {
    const source = createJinshuSource({ key: 'w3', defaultDoc: createDocument({ blocks: [paragraph(text, { id: 'a' })] }) });
    const page = await mountLive(source);
    page.screen.press(openerOf(page.screen, 'a'));
    await page.settle();
    return {
      ...page,
      field: () => findIn(page.screen.root, n => typeof n.props.inputValue === 'string').at(-1),
      words: () => source.getState().doc.blocks.map(b => plainText(b.runs)),
      other: words => applyBatch(source, { batchId: 'other', origin: { kind: 'person', id: 'other' }, base: source.getState().revision, ops: [{ op: 'text', target: { blockId: 'a' }, from: 0, to: 0, insert: [run(words)] }] }),
    };
  };
  for (const [name, [before, value]] of Object.entries(cases)) {
    const page = await open();
    await before(page);
    assert.equal(page.field().props.inputValue, value, name);
    const end = value.indexOf('two') + 3;
    page.screen.selectText(page.field(), end - 3, end);
    page.screen.key(page.field(), 'Enter', { selection: { start: end, end } });
    await page.settle();
    assert.deepEqual(page.words(), [value.slice(0, end), value.slice(end)], name);
  }
  const { screen, field, other, words, settle } = await open('base');
  screen.type(field(), 'base wor', { composing: true });
  other('new ');
  await settle();
  const { onInput, onSelectionChange, onKeyDown } = field().props, at = 'base word '.length;
  screen.host.__lingxiaDispatch(onInput, 'base word ', screen.now);
  screen.host.__lingxiaDispatch(onSelectionChange, JSON.stringify({ start: at, end: at, caret: null, rects: [] }), screen.now);
  screen.host.__lingxiaDispatch(onKeyDown, JSON.stringify({ key: 'Enter', selection: [at, at] }), screen.now);
  await settle();
  assert.deepEqual(words(), ['new base word ', '']);
});

test('words typed, pasted or divided right after they are formatted go where the field still shows the caret', async () => {
  // The field shows `text`; the keys format `at`; what it then hears comes before its next drawing.
  const after = async (text, keys, at, act) => {
    const source = createJinshuSource({ key: 'w3', defaultDoc: createDocument({ blocks: [paragraph(Array.isArray(text) ? text : [run(text)], { id: 'a' })] }) });
    const { screen, settle } = await mountLive(source);
    screen.press(openerOf(screen, 'a'));
    await settle();
    const field = () => findIn(screen.root, n => typeof n.props.inputValue === 'string').at(-1);
    const { onInput, onPaste, onKeyDown, onSelectionChange } = field().props;
    const tell = (handler, data) => screen.host.__lingxiaDispatch(handler, typeof data === 'string' ? data : JSON.stringify(data), screen.now);
    const key = (name, [start, end = start]) => tell(onKeyDown, { key: name, selection: [start, end] });
    for (const name of keys) key(name, at);
    const button = name => screen.host.__lingxiaDispatch(byLabel(screen, name).props.onClick, undefined, screen.now);
    act({ key, button, input: words => tell(onInput, words), paste: event => tell(onPaste, event), select: (start, end = start) => tell(onSelectionChange, { start, end, caret: null, rects: [] }) });
    await settle();
    const draft = field().props.inputValue;
    screen.blur(field());
    await settle();
    return { draft, words: source.getState().doc.blocks.map(b => plainText(b.runs)) };
  };
  const typed = async (text, keys, at, ...inputs) => (await after(text, keys, at, ({ input }) => inputs.forEach(words => input(words)))).draft;

  assert.equal(await typed('red cat', ['Mod+B'], [7], 'red cats', 'red catsup'), 'red **catsup**');
  assert.equal(await typed('red ', ['Mod+B'], [4], 'red c', 'red ca'), 'red **ca**', 'between new marks');
  assert.equal(await typed('red cat dog', ['Mod+B'], [4, 7], 'red X dog'), 'red **X** dog', 'over the words picked');
  assert.equal(await typed('red cat dog', ['Mod+B', 'Mod+I'], [4, 7], 'red cats dog'), 'red ***cats*** dog');
  assert.equal(await typed('red cat dog', ['Mod+U'], [4, 7], 'red cut dog'), 'red ++cut++ dog');
  assert.equal(await typed([run('red '), run('cat', { bold: true }), run(' dog')], ['Mod+B'], [6, 9], 'red **cats** dog'), 'red cats dog', 'marks taken off');
  assert.equal(await typed('red cat dog', ['Mod+B'], [4, 7], 'red ca dog', 'red c dog'), 'red **c** dog', 'taken back');

  assert.equal(await typed('notebook', ['Mod+B'], [4, 8], 'noteb'), 'note{**b**}', 'part of a word');
  assert.equal(await typed('red cat dog', ['Mod+B'], [4, 7], 'fox dog'), 'fox dog', 'through a mark: the words are the ones on the screen');

  const words = async (...given) => (await after(...given)).words;
  const twoFormats = ({ key, input, select }) => { select(8, 11); key('Mod+I', [8, 11]); select(4, 7); input('red fox dog'); };
  assert.equal((await after('red cat dog', ['Mod+B'], [4, 7], twoFormats)).draft, 'red **fox** *dog*', 'the words picked last');
  const fox = { text: 'fox', html: '<i>fox</i>' };
  assert.deepEqual(await words('red ', ['Mod+B'], [4], ({ paste }) => paste({ ...fox, selection: [4, 4] })), ['red fox'], 'over what formatting picked');
  assert.deepEqual(await words('red cat dog', ['Mod+B'], [4, 7], ({ paste }) => paste({ ...fox, selection: [2, 5] })), ['refoxat dog']);
  assert.deepEqual(await words('red cat dog', ['Mod+B'], [4, 7], ({ key }) => key('Enter', [2, 5])), ['re', 'at dog']);
  const pasted = await after('red cat dog', ['Mod+B'], [0, 11], ({ select, paste }) => { select(4, 7); paste({ text: 'fox', html: '<i>fox</i>', selection: [4, 7] }); });
  assert.deepEqual(pasted.words, ['red fox dog']);
  const divided = await after('red cat dog', ['Mod+B'], [0, 11], ({ key }) => key('Enter', [4, 7]));
  assert.deepEqual(divided.words, ['red ', ' dog']);

  const plural = ({ paste, input }) => { paste({ text: 'cat', html: '<i>cat</i>', selection: [4, 8] }); input('two s'); };
  assert.deepEqual(await words('two dogs', [], [4, 8], plural), ['two cats'], 'a letter the replaced word ends with too');
  const caretFirst = ({ paste, select, input }) => { paste({ text: 'cat', html: '<i>cat</i>', selection: [4, 8] }); select(5); input('two s'); };
  assert.deepEqual(await words('two dogs', [], [4, 8], caretFirst), ['two cats'], 'with the caret told before the letter');
  assert.deepEqual(await words('', ['Mod+B'], [0], ({ input, select }) => { input('text'); select(4); input('texts'); }), ['texts'], 'the word the placeholder shows');
  assert.equal((await after('a apple', ['Mod+B'], [0, 1], ({ input, select }) => { input('a apple'); select(1); input('an apple'); })).draft, '**an** apple');
  const bold = [run('red '), run('cat', { bold: true }), run(' dog')];
  assert.deepEqual(await words(bold, ['Mod+B'], [6, 9], ({ select, input }) => { select(0, 9); input('fox** dog'); }), ['fox dog'], 'over marks taken off');
  assert.deepEqual(await words(bold, ['Mod+B'], [6, 9], ({ key }) => key('Enter', [0, 9])), ['', ' dog']);
  // From the toolbar: no key says where the caret is.
  const italic = then => ({ select, button, ...page }) => { select(0, 7); button('Italic'); then(page); };
  assert.deepEqual(await words('red cat dog', ['Mod+B'], [4, 11], italic(({ key }) => key('Enter', [0, 7]))), ['', ' dog']);
  assert.equal((await after('red cat dog', ['Mod+B'], [4, 11], italic(({ input }) => input('fox dog')))).draft, '*fox* dog');
});

test('keys pressed before the page draws again act where the one before left the caret', async () => {
  const open = async (text, ...others) => {
    const source = createJinshuSource({ key: 'w3', defaultDoc: createDocument({ blocks: [paragraph(text, { id: 'a' }), ...others] }) });
    const page = await mountLive(source);
    const field = () => findIn(page.screen.root, n => typeof n.props.inputValue === 'string').at(-1);
    page.screen.press(openerOf(page.screen, 'a'));
    await page.settle();
    // All of these are heard by the handlers of one drawing.
    const { onInput, onKeyDown } = field().props;
    const tell = (handler, data) => page.screen.host.__lingxiaDispatch(handler, data, page.screen.now);
    return {
      ...page, source, field,
      input: words => tell(onInput, words),
      key: (key, start, end = start) => tell(onKeyDown, JSON.stringify({ key, selection: [start, end], ...(key === 'Backspace' ? { edge: 'start' } : {}) })),
      words: () => source.getState().doc.blocks.map(b => b.latex ?? plainText(b.runs)),
      others: ops => applyBatch(source, { batchId: 'other', origin: { kind: 'person', id: 'other' }, base: source.getState().revision, ops: ops.map(([at, words]) => ({ op: 'text', target: { blockId: 'a' }, from: at, to: at, insert: [run(words)] })) }),
    };
  };

  const twice = await open('The cat. The dog.');
  twice.key('Enter', 0, 9);
  twice.key('Enter', 0, 9);
  await twice.settle();
  assert.deepEqual(twice.words(), ['', '', 'The dog.'], 'the second Enter deletes nothing');

  const bold = await open('red cat');
  bold.key('Mod+B', 4, 7);
  bold.key('Enter', 0);
  await bold.settle();
  assert.deepEqual(bold.words(), ['', 'red cat'], 'a caret that moved since counts');

  const other = await open('red cat dog');
  other.key('Mod+B', 3);
  other.key('Enter', 8, 11);
  await other.settle();
  assert.deepEqual(other.words(), ['red cat ', ''], 'places are read in the text the field still shows');

  const held = await open('one', paragraph('two', { id: 'b' }), paragraph('three', { id: 'c' }));
  held.screen.press(openerOf(held.screen, 'c'));
  await held.settle();
  const { onKeyDown: back } = held.field().props;
  for (let i = 0; i < 3; i++) held.screen.host.__lingxiaDispatch(back, JSON.stringify({ key: 'Backspace', selection: [0, 0], edge: 'start' }), held.screen.now);
  await held.settle();
  assert.deepEqual(held.words(), ['one', 'twothree'], 'Backspace held down joins one paragraph');

  const heading = await open('hello');
  for (const words of ['#hello', '# hello']) heading.input(words);
  heading.key('Enter', 2);
  await heading.settle();
  assert.deepEqual(heading.words(), ['', 'hello'], 'the marker the field still shows is counted');

  const formula = await open('');
  for (const words of ['$', '$$']) formula.input(words);
  assert.equal(formula.key('Enter', 2), 'prevented', 'no line break before the formula');
  await formula.settle();
  formula.screen.type(formula.field(), 'x');
  await formula.settle();
  formula.screen.key(formula.field(), 'Escape');
  await formula.settle();
  assert.deepEqual(formula.words(), ['x']);

  const merged = await open('one two');
  merged.screen.selectText(merged.field(), 4, 4);
  merged.screen.type(merged.field(), 'one cotwo', { composing: true });
  await merged.settle();
  await merged.others([[7, '!'], [0, 'Z']]);
  await merged.settle();
  const { onInput, onSelectionChange, onKeyDown } = merged.field().props;
  for (const [handler, data] of [
    [onInput, 'one cool two'],
    [onSelectionChange, JSON.stringify({ start: 9, end: 9, caret: null, rects: [] })],
    [onKeyDown, JSON.stringify({ key: 'Enter', selection: [9, 9] })],
  ]) merged.screen.host.__lingxiaDispatch(handler, data, merged.screen.now);
  await merged.settle();
  assert.deepEqual(merged.words(), ['Zone cool ', 'two!'], 'a caret told between the word and the key counts others\' words on both sides');

  const next = await open('base', paragraph('abcdefghij', { id: 'b' }));
  next.screen.type(next.field(), 'base wo', { composing: true });
  await next.settle();
  await next.others([[0, 'Z']]);
  await next.settle();
  next.screen.type(next.field(), 'base wow', { composing: false });
  await next.settle();
  next.screen.press(openerOf(next.screen, 'b'));
  await next.settle();
  next.screen.key(next.field(), 'Enter', { selection: { start: 8, end: 8 } });
  await next.settle();
  assert.deepEqual(next.words(), ['Zbase wow', 'abcdefgh', 'ij'], 'where a word ended in one paragraph says nothing in another');
});

test('a block deleted elsewhere under its open menu leaves the handles to the row under the pointer', async () => {
  const source = createJinshuSource({ key: 'w3', defaultDoc: createDocument({ blocks: ['a', 'b', 'c'].map(id => paragraph(id, { id })) }) });
  const { screen, settle } = await mountLive(source);
  const row = id => screen.queryAll(n => String(n.props.elementId ?? '').endsWith(`-r-${id}`))[0];
  const menu = id => findIn(row(id), n => labelOf(n) === 'Block actions')[0];
  screen.fire(row('b'), 'onPointerEnter');
  await settle();
  screen.press(menu('b'));
  await settle();
  await applyBatch(source, { batchId: 'gone', origin: { kind: 'person', id: 'other' }, base: source.getState().revision, ops: [{ op: 'delete', id: 'b' }] });
  await settle();
  source.undo('gone');
  await settle();
  screen.fire(row('c'), 'onPointerEnter');
  await settle();
  assert.ok(menu('c'));
});

test('a menu that closes gives the focus back to the field of the code that had it', async () => {
  const { screen, settle } = await mountLive(createJinshuSource({ key: 'w3', defaultDoc: createDocument({ blocks: [codeBlock('let a', { id: 'c', language: 'js' })] }) }));
  screen.press(byLabel(screen, 'Edit code'));
  await settle();
  const asked = () => ['Language', 'Code'].map(name => byLabel(screen, name).props.focusRequest ?? 0);
  screen.focus(byLabel(screen, 'Language'));
  await settle();
  const before = asked();
  for (let i = 0; i < 2; i++) { screen.press(byLabel(screen, 'Block actions')); await settle(); }
  const after = asked();
  assert.ok(after[0] > before[0]);
  assert.equal(after[1], before[1]);
});

test('a line break typed or dictated into the title is a space: a title is one line', async () => {
  const source = createJinshuSource({ key: 'w3', defaultDoc: createDocument({ title: 'Week 3', blocks: [paragraph('One')] }) });
  const { screen, settle } = await mountLive(source);
  screen.press(byLabel(screen, 'Edit document title'));
  await settle();
  screen.type(byLabel(screen, 'Document title'), 'Week 3\nPart\r\ntwo');
  await settle();
  assert.equal(byLabel(screen, 'Document title').props.inputValue, 'Week 3 Part two');
  screen.blur(byLabel(screen, 'Document title'));
  await settle();
  assert.equal(source.getState().doc.title, 'Week 3 Part two');
});

test('one block\'s handles are drawn at a time: the one under the pointer, else the one written in, and while its menu is open that one', async () => {
  const source = createJinshuSource({ key: 'w3', defaultDoc: createDocument({ blocks: [paragraph('One', { id: 'a' }), paragraph('Two', { id: 'b' }), paragraph('Three', { id: 'c' })] }) });
  const { screen, settle } = await mountLive(source);
  const row = id => screen.queryAll(n => String(n.props.elementId ?? '').endsWith(`-r-${id}`))[0];
  const handles = id => row(id) && findIn(row(id), n => n.props.position === 'absolute' && findIn(n, m => m.props.ariaLabel === 'Block actions').length > 0)[0];
  const drawn = () => ['a', 'b', 'c'].filter(id => handles(id) && handles(id).props.opacity !== 0);
  assert.deepEqual(drawn(), []);
  screen.press(openerOf(screen, 'a'));
  await settle();
  assert.deepEqual(drawn(), ['a'], 'the block written in');
  screen.fire(row('b'), 'onPointerEnter');
  await settle();
  assert.deepEqual(drawn(), ['b'], 'the one under the pointer alone');
  assert.ok(handles('a'), 'the other keeps its place for the keyboard');
  screen.press(findIn(handles('b'), n => n.props.ariaLabel === 'Block actions')[0]);
  await settle();
  screen.fire(row('b'), 'onPointerLeave');
  screen.fire(row('c'), 'onPointerEnter');
  await settle();
  assert.deepEqual(drawn(), ['b'], 'the pointer on its way to the menu changes nothing');
  await source.apply([{ op: 'delete', id: 'b' }]);
  await settle();
  assert.deepEqual(drawn(), ['c'], 'a block that went holds nothing');
});

test('opening the title or a code block, or selecting a picture, moves nothing on a phone', async () => {
  const doc = createDocument({ title: 'Week 3', blocks: [codeBlock('const a = 1;', { language: 'ts', filename: 'a.ts', id: 'c' }), image('a.png', { alt: 'A chart', id: 'i' })] });
  const { screen, settle } = await mountLive(createJinshuSource({ key: 'w3', defaultDoc: doc }), { pointer: 'coarse', sizeClass: 'compact' });
  screen.press(byLabel(screen, 'Edit document title'));
  await settle();
  const title = byLabel(screen, 'Document title');
  assert.equal(title.tag, 'textarea', 'a long title wraps as it does at rest, and no control height is added');
  assert.deepEqual([title.props.paddingTop, title.props.paddingLeft], [0, 0]);
  screen.press(byLabel(screen, 'Edit code'));
  await settle();
  // As high as its line of text, however large that is; the room around it, for a finger, is given back.
  for (const name of ['File name', 'Language']) {
    const { minHeight, paddingTop, paddingBottom, marginTop, marginBottom } = byLabel(screen, name).props;
    assert.deepEqual([minHeight, paddingTop + marginTop, paddingBottom + marginBottom], [0, 0, 0], name);
    assert.ok(paddingTop >= 12, `${name}: room for a finger`);
  }
  const boxes = () => {
    const around = [screen.queryAll(n => n.tag === 'image')[0]];
    while (around.at(-1).parent && !String(around.at(-1).props.elementId ?? '').endsWith('-r-i')) around.push(around.at(-1).parent);
    return around.map(n => n.props).map(({ paddingTop, paddingLeft, marginTop, marginLeft, borderTopWidth }) => [paddingTop, paddingLeft, marginTop, marginLeft, borderTopWidth]);
  };
  const atRest = boxes();
  screen.press(byLabel(screen, 'Image: A chart'));
  await settle();
  assert.ok(selectionBar(screen), 'it is selected');
  assert.deepEqual(boxes(), atRest);
});

test('Mod+B edits the open field in place and keeps the words selected', async () => {
  const doc = createDocument({ blocks: [paragraph('make this bold', { id: 'p' })] });
  const source = createJinshuSource({ key: 'w3', defaultDoc: doc });
  const { screen, settle } = await mountLive(source);
  screen.press(openerOf(screen, 'p'));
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
  screen.press(openerOf(screen, 'p'));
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
  screen.press(openerOf(screen, 'p'));
  await settle();
  const field = () => byLabel(screen, 'Edit paragraph');
  assert.equal(field().props.inputValue, 'a **bold**`code` and [docs](https://x.y) 2*3');
  // A caret at 10 touches the bold (2..10) and the code (10..16): the engine shows both.
  assert.deepEqual(field().children.map(r => JSON.stringify([r.text, r.props.shorthand ?? null])), [
    ['a ', null], ['**', [2, 10]], ['bold', null], ['**', [2, 10]],
    ['`', [10, 16]], ['code', null], ['`', [10, 16]], [' and ', null],
    ['[', [21, 40]], ['docs', null], ['](https://x.y)', [21, 40]],
    [' 2*3', null],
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
  code.screen.press(byLabel(code.screen, 'Edit code'));
  await code.settle();
  assert.equal(byLabel(code.screen, 'Code').props.inputValue, 'a **b**');
  assert.equal(byLabel(code.screen, 'Code').children.length, 0, 'code is not shorthand');
});

test('a format with only a caret marks the word it is in; Enter breaks the line at the caret', async () => {
  const doc = createDocument({ blocks: [paragraph('Hello world', { id: 'p' })] });
  const source = createJinshuSource({ key: 'w3', defaultDoc: doc });
  const { screen, settle } = await mountLive(source, { pointer: 'coarse', sizeClass: 'compact' });
  screen.press(openerOf(screen, 'p'));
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
  screen.press(openerOf(screen, 'p'));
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
  assert.equal(byLabel(screen, 'LaTeX equation').props.inputValue, 'x^2', 'the selection fills the formula');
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
  screen.type(byLabel(screen, 'Markdown text'), '# Week 3\n\nOther.\n');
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
    screen.advance(1700);
    await settle();
  };
  screen.press(byLabel(screen, 'Summary'));
  await settle();
  screen.type(byLabel(screen, 'Summary'), 'Hint, again');
  await settle();
  await pause();
  assert.equal(plainText(source.getState().doc.blocks[0].summary), 'Hint, again');
  assert.equal(byLabel(screen, 'Summary').tag, 'textarea', 'still typing in the summary');

  screen.press(openerOf(screen, 'l'));
  await settle();
  screen.type(byLabel(screen, 'Edit paragraph'), 'Left side');
  await settle();
  await pause();
  assert.equal(plainText(source.getState().doc.blocks[1].columns[0].blocks[0].runs), 'Left side');
  assert.ok(hasLabel(screen, 'Edit paragraph'), 'still typing in the column');

  screen.press(openerOf(screen, 'm'));
  await settle();
  screen.type(byLabel(screen, 'Edit equation'), 'x^3');
  await settle();
  await pause();
  assert.equal(source.getState().doc.blocks[2].latex, 'x^3');
  assert.ok(hasLabel(screen, 'Edit equation'), 'still typing in the formula');
});

/** An edit from another person or device; an agent's into a block being edited waits as a suggestion instead. */
const peerApply = (source, ops) => applyBatch(source, { batchId: `x${Math.random().toString(36).slice(2, 8)}`, origin: { kind: 'app', id: 'peer' }, base: source.getState().revision, ops });
const agentApply = (source, ops) => applyBatch(source, { batchId: `a${Math.random().toString(36).slice(2, 8)}`, origin: { kind: 'agent', id: 'codex', label: 'Codex' }, base: source.getState().revision, ops });

test('details: an untouched fold follows the document, and a toolbar insert does not write old text over a change made elsewhere', async () => {
  const doc = createDocument({ blocks: [details('Why limits', [paragraph('Because.', { id: 'dp' })], { id: 'd', defaultOpen: true }), paragraph('End', { id: 'e' })] });
  const source = createJinshuSource({ key: 'w3', defaultDoc: doc });
  const { screen, settle } = await mountLive(source);
  screen.press(byLabel(screen, 'Summary'));
  await settle();
  peerApply(source, [{ op: 'replace', id: 'd', blocks: [details('Why limits matter', [paragraph('Because they do.', { id: 'dp' })], { id: 'd', defaultOpen: true })] }]);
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
  screen.press(byLabel(screen, 'Summary'));
  await settle();
  screen.type(byLabel(screen, 'Summary'), 'Mine');
  screen.blur(byLabel(screen, 'Summary'));
  await settle();
  assert.equal(plainText(source.getState().doc.blocks.find(b => b.id === 'd').summary), 'Mine');
  peerApply(source, [{ op: 'text', target: { blockId: 'd', field: 'summary' }, from: 0, to: 4, insert: [{ text: 'Theirs' }] }]);
  await settle();
  assert.equal(byLabel(screen, 'Summary').props.inputValue, 'Theirs');
});

test('turn into: typed text survives the change, and a type that would lose content is offered disabled, saying why', async () => {
  const phone = { pointer: 'coarse', sizeClass: 'compact' };
  const doc = createDocument({ blocks: [paragraph('Plain', { id: 'p' }), { ...paragraph('', { id: 'b' }), runs: [{ text: 'Very ' }, { text: 'bold', bold: true }] }] });
  const source = createJinshuSource({ key: 'w3', defaultDoc: doc });
  const { screen, settle } = await mountLive(source, phone);
  screen.press(openerOf(screen, 'p'));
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
  assert.equal(source.getState().history.length, 2, 'the typing, then the change: undo takes back only the change');

  screen.press(openerOf(screen, 'b'));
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
  assert.ok(hasText(screen, '1/9'));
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
  screen.press(openerOf(screen, 'p1'));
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
  assert.ok(hasText(screen, '1/3'));
  assert.equal(blockView(screen, 'p1').props.background, 'warning-soft', 'the current match’s block');
  assert.equal(blockView(screen, 'p3').props.background, 'warning-soft/30', 'another match’s block, fainter');
  assert.equal(blockView(screen, 'p2').props.background, undefined);
  assert.deepEqual(currentMatchText(screen), ['limit']);

  screen.press(byLabel(screen, 'Next match'));
  await settle();
  assert.ok(hasText(screen, '2/3'));
  assert.equal(blockView(screen, 'p3').props.background, 'warning-soft');
  assert.equal(blockView(screen, 'p1').props.background, 'warning-soft/30');
  assert.deepEqual(currentMatchText(screen), ['Limit']);
  screen.key(byLabel(screen, 'Find text'), 'Enter');
  await settle();
  assert.ok(hasText(screen, '3/3'), 'Enter in the field goes on');
  screen.press(byLabel(screen, 'Next match'));
  await settle();
  assert.ok(hasText(screen, '1/3'), 'past the last it starts over');
  screen.press(byLabel(screen, 'Previous match'));
  await settle();
  assert.ok(hasText(screen, '3/3'));
  screen.key(byLabel(screen, 'Find text'), 'Shift+Enter');
  await settle();
  assert.ok(hasText(screen, '2/3'), 'Shift+Enter goes back');
  assert.ok(screen.command('Mod+G'));
  await settle();
  assert.ok(hasText(screen, '3/3'), 'Mod+G goes on from anywhere');
  assert.ok(screen.command('Mod+Shift+G'));
  await settle();
  assert.ok(hasText(screen, '2/3'), 'Mod+Shift+G goes back');
});

test('find: opening it with words selected searches for them; a selection across marks keeps the last search', async () => {
  const doc = createDocument({ blocks: [paragraph([run('Push the '), run('limit', { bold: true }), run(' past the limit.')], { id: 'p' })] });
  const { screen, settle } = await mountLive(createJinshuSource({ key: 'w3', defaultDoc: doc }));
  screen.press(openerOf(screen, 'p'));
  await settle();
  const field = () => byLabel(screen, 'Edit paragraph');
  const text = field().props.inputValue;
  const plainAt = text.lastIndexOf('limit');
  screen.selectText(field(), plainAt, plainAt + 'limit'.length);
  await settle();
  assert.ok(screen.command('Mod+F'));
  await settle();
  assert.equal(byLabel(screen, 'Find text').props.inputValue, 'limit', 'the selected words');
  assert.ok(hasText(screen, '1/2'), 'searched at once');
  screen.press(byLabel(screen, 'Close find'));
  await settle();
  assert.ok(hasLabel(screen, 'Edit paragraph'), 'the block stays open');
  screen.selectText(field(), text.indexOf('**'), text.indexOf('**') + '**limit**'.length);
  await settle();
  assert.ok(screen.command('Mod+F'));
  await settle();
  assert.equal(byLabel(screen, 'Find text').props.inputValue, 'limit', 'shorthand is not searched as typed; the last search stays');
});

test('find: Escape leaves the caret behind the match, whatever it is in, past the marks before it', async () => {
  const blocks = [
    heading(2, 'Head one', { id: 'h' }), paragraph([{ text: 'Some ' }, { text: 'bold', bold: true }, { text: ' and two more' }], { id: 'p' }), quote([paragraph('Said three', { id: 'q1' })], { id: 'q' }),
    list('bullet', [listItem('first'), listItem('item four here')], { id: 'l' }), table(['A', 'B'], [['x', 'cell five']], { id: 't' }), codeBlock('let six = 6;', { language: 'ts', id: 'c' }), mathBlock('seven^2', { id: 'm' }),
  ];
  for (const [word, before] of [['one', 'Head one'], ['two', 'Some **bold** and two'], ['three', 'Said three'], ['four', 'item four'], ['five', 'cell five'], ['six', 'let six'], ['seven', 'seven']]) {
    const { screen, settle } = await liveDoc(blocks);
    screen.command('Mod+F');
    await settle();
    screen.type(byLabel(screen, 'Find text'), word);
    await settle();
    screen.key(byLabel(screen, 'Find text'), 'Escape');
    await settle();
    assert.ok(!hasLabel(screen, 'Find text'), word);
    const field = only(screen);
    const [start, end] = selected(field);
    assert.deepEqual([field.props.inputValue.slice(0, start), start], [before, end], word);
  }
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
  assert.ok(hasText(screen, '1/3'));
  screen.press(byLabel(screen, 'Match case'));
  await settle();
  assert.ok(hasText(screen, '1/2'));
  const steps = source.getState().history.length;
  pressText(screen, 'Replace');
  await settle();
  assert.deepEqual(source.getState().doc.blocks.map(b => plainText(b.runs)), ['Limit and bound.', 'limit', 'a a']);
  assert.equal(source.getState().history.length, steps + 1, 'one step');
  assert.ok(hasText(screen, '1/1'));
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
  assert.ok(hasText(screen, `1/${before}`));
  // To the first match in "a a".
  for (let i = 0; i < before - 2; i++) screen.press(byLabel(screen, 'Next match'));
  await settle();
  pressText(screen, 'Replace');
  await settle();
  assert.equal(plainText(source.getState().doc.blocks[2].runs), 'aa a');
  assert.ok(hasText(screen, `${before + 1}/${before + 1}`), 'on the next "a", after the new text');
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
  assert.ok(hasText(screen, '1/2'));
  const steps = source.getState().history.length;
  pressText(screen, 'Replace all');
  await settle();
  assert.equal(plainText(source.getState().doc.blocks[0].runs), 'Lovelace Ada ($), Turing Alan ($)');
  assert.equal(source.getState().history.length, steps + 1, 'Replace all is one step');
  assert.ok(hasText(screen, 'Replaced 2'), 'and says how many it replaced');
  screen.press(byLabel(screen, 'Undo'));
  await settle();
  assert.ok(!hasText(screen, 'Replaced 2') && hasText(screen, '1/2'), 'taken back, the matches are counted again');
  pressText(screen, 'Replace all');
  await settle();
  assert.ok(hasText(screen, 'Replaced 2'));
  screen.type(byLabel(screen, 'Find text'), 'zz');
  await settle();
  assert.ok(!hasText(screen, 'Replaced 2') && hasText(screen, '0 matches'), 'a new search counts its own');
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
  assert.ok(hasText(screen, '1/999+'));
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
  screen.press(openerOf(screen, 'l'));
  await settle();
  screen.selectText(byLabel(screen, 'Edit paragraph'), 4);
  screen.key(byLabel(screen, 'Edit paragraph'), 'Enter');
  await settle();
  assert.deepEqual(cols()[0].blocks.map(b => plainText(b.runs)), ['Left', ' side']);
  assert.equal(byLabel(screen, 'Edit paragraph').props.inputValue, ' side', 'the caret moved on with the rest');

  screen.press(labeled(screen, 'Block actions').at(-1));
  await settle();
  pressText(screen, 'Delete block');
  await settle();
  assert.deepEqual(cols()[0].blocks.map(b => plainText(b.runs)), ['Left']);

  // The layout is the columns block's own: selected from its block menu, never on a child's bar.
  screen.press(openerOf(screen, 'r'));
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

  screen.press(openerOf(screen, 'm'));
  await settle();
  screen.type(byLabel(screen, 'Edit equation'), '$$x^3$$');
  pressText(screen, 'Done');
  await settle();
  assert.equal(cols()[1].blocks.find(b => b.id === 'm').latex, 'x^3', 'without the delimiters it was typed with');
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
  screen.press(openerOf(screen, 'p'));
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
  screen.press(openerOf(screen, 'p'));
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
  await tools.edit({ key: 'w3', ops: [{ op: 'edit', id: 'p1', find: 'First', replace: 'One' }], mode: 'direct' });
  await tools.edit({ key: 'w3', ops: [{ op: 'edit', id: 'p2', find: 'Second', replace: 'Two' }, { op: 'delete', id: 'p3' }], mode: 'direct' });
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
  peerApply(source, [{ op: 'update', id: 'img', attributes: { caption: [{ text: 'Sales by month' }] } }]);
  await settle();
  assert.equal(byLabel(screen, 'Caption').props.inputValue, 'Sales by month');
  screen.key(byLabel(screen, 'Caption'), 'Escape');
  await settle();
  assert.equal(plainText(source.getState().doc.blocks[1].caption), 'Sales by month');
  assert.ok(!hasLabel(screen, 'Caption'), 'leaving the field closes it');
});

test('save state: a manually saved document shows Save while dirty, from the channel alone', async () => {
  let finish;
  const source = createJinshuSource({ key: 'w3', defaultDoc: lessonDoc(), save: () => new Promise(resolve => (finish = resolve)) });
  const { screen, settle } = await mountLive(source);
  assert.ok(hasText(screen, 'Saved'));
  applyBatch(source, { batchId: 'x', origin: { kind: 'agent', id: 'a' }, base: source.getState().revision, ops: [{ op: 'edit', id: 'p3', find: 'Third', replace: 'Last' }] });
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

test('a source without `save` says "Unsaved", never "Saved", offers no Save, and leaving still asks', async () => {
  const page = await mountLive(createJinshuSource({ key: 'w3', defaultDoc: lessonDoc() }), desk, 'confirmLeave');
  const { screen, settle } = page;
  assert.ok(!hasText(screen, 'Saved'));
  await typeIn(page, 'p2', 'Mine.');
  screen.key(paragraphField(screen), 'Mod+S');
  await settle();
  assert.ok(hasText(screen, 'Unsaved') && !hasText(screen, 'Saved') && !hasLabel(screen, 'Save'));
  screen.requestLeave('back');
  await settle();
  assert.ok(hasText(screen, 'You have unsaved changes') && !hasText(screen, 'Save and leave'));
});

test('a page-held doc offers Save only with saveAction, which the Save button calls', async () => {
  const page = withSave => linked => `import { JinshuEditor } from ${JSON.stringify(`${linked}/src/JinshuEditor/JinshuEditor`)};
import { createDocument, paragraph, run } from ${JSON.stringify(`${linked}/src/schema/index`)};
import { useLocal } from '@lingxia/view';
const doc = createDocument({ blocks: [paragraph([run('Draft')], { id: 'p1' })] });
export function render() {
  const saves = useLocal(0);
  return <page><text>{'saves:' + saves.value}</text><JinshuEditor doc={doc} onChange={() => {}} saveStatus="dirty" confirmLeave={false}${withSave ? ' saveAction={() => saves.set(saves.value + 1)}' : ''} /></page>;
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
import { createDocument, paragraph, run } from ${JSON.stringify(`${linked}/src/schema/index`)};
const doc = createDocument({ blocks: [
  paragraph([run('See '), run('the ref', { link: '#a1' })], { id: 'p1' }),
  paragraph([run('Held '), { id: 'a1', inline: 'x-app-ref', version: 1, attributes: { to: 1 }, fallback: 'ref' }], { id: 'p2' }),
] });
export function render() {
  const nav = useJinshuNav();
  return <page><text>{'target:' + String(nav.state.targetBlockId)}</text><JinshuEditor doc={doc} onChange={() => {}} nav={nav} confirmLeave={false} /></page>;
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
  screen.press(openerOf(screen, 'p1'), { text: { id, offset: 6 } });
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
  screen.press(openerOf(screen, 'p1'));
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
  screen.press(openerOf(screen, 'p2'));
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

test('an image picked from the menu of an empty line takes its place; a picker that fails says so until a next one is asked for', async () => {
  let isAllowed = false;
  const source = createJinshuSource({ key: 'w3', defaultDoc: lessonDoc(), media: { pick: async () => { if (isAllowed) return { src: 'https://cdn.example/a.png' }; throw new Error('denied'); } } });
  const { screen, settle } = await mountLive(source);
  const askForImage = async () => {
    screen.press(openerOf(screen, 'p3'));
    await settle();
    screen.type(byLabel(screen, 'Edit paragraph'), '/');
    await settle();
    pressText(screen, 'Image');
    await flush();
    await settle();
  };
  await askForImage();
  assert.ok(hasText(screen, "Couldn't get a file to add"));
  isAllowed = true;
  await askForImage();
  assert.ok(!hasText(screen, "Couldn't get a file to add"));
  assert.deepEqual(source.getState().doc.blocks.map(b => b.type), ['heading', 'paragraph', 'paragraph', 'image']);
  source.undo();
  assert.deepEqual(source.getState().doc.blocks.map(b => b.id), ['h', 'p1', 'p2', 'p3']);
});

test('a paste no document has room for changes nothing and says why', async () => {
  const source = createJinshuSource({ key: 'w3', defaultDoc: lessonDoc() });
  const { screen, settle } = await mountLive(source);
  screen.press(openerOf(screen, 'p1'));
  await settle();
  const before = source.getState().doc;
  assert.equal(screen.paste(byLabel(screen, 'Edit paragraph'), { text: `${'word '.repeat(5_000)}\n\n`.repeat(100), selection: { start: 0, end: 0 } }).prevented, true);
  await settle();
  assert.deepEqual(source.getState().doc, before);
  assert.ok(hasText(screen, 'The document is full: it cannot get any bigger.'));
});

test('a document the page holds whose blocks share an id, or have none that can be one, is drawn and edited as any other', async () => {
  const doc = { version: 1, blocks: [{ id: 'a', type: 'paragraph', runs: [{ text: 'One' }] }, { id: 'a', type: 'paragraph', runs: [{ text: 'Two' }] }, { type: 'paragraph', runs: [{ text: 'Three' }] }, { id: 'Not An Id', type: 'paragraph', runs: [{ text: 'Four' }] }] };
  const reader = await renderPage(lib => `import { JinshuView } from ${JSON.stringify(`${lib}/src/index`)};
    export function render() { return <page><JinshuView doc={${JSON.stringify(doc)}} /></page>; }`, { env: desk });
  const editor = await renderPage(lib => `import { useLocal } from '@lingxia/view'; import { JinshuEditor } from ${JSON.stringify(`${lib}/src/index`)};
    export function render() { const doc = useLocal(${JSON.stringify(doc)}); return <page><JinshuEditor doc={doc.value} onChange={next => doc.set(next)} /></page>; }`, { env: desk });
  for (const screen of [reader, editor]) for (const text of ['One', 'Two', 'Three', 'Four']) assert.ok(hasText(screen, text), text);
  for (const [text, more] of [['Two', 'Two and more'], ['Four', 'Four and more']]) {
    editor.press(labeled(editor, `Edit paragraph: ${text}`)[0] ?? byLabel(editor, `Edit paragraph: ${text}`));
    await editor.settle();
    editor.type(byLabel(editor, 'Edit paragraph'), more);
    await editor.settle();
    editor.press(labeled(editor, 'Edit paragraph: One')[0] ?? byLabel(editor, 'Edit paragraph: One'));
    await editor.settle();
    assert.ok(hasText(editor, more), more);
  }
});

test('without an upload the editor takes no files, so a document never keeps a session-only path', async () => {
  const source = createJinshuSource({ key: 'w4', defaultDoc: lessonDoc(), media: { pick: async () => null } });
  const { screen } = await mountLive(source);
  assert.equal(screen.queryAll(n => n.props.onDrop).length, 0);
});


// ---------------------------------------------------------------------------------------------
// Keys across blocks, and shortcuts.

const selected = field => Array.from(field.props.selectionRequest ?? []).slice(1);

test('a heading that holds bold shows none, neither read nor in its field, and keeps it unless its words are changed', async () => {
  const doc = createDocument({ blocks: [heading(2, [{ text: 'A ' }, { text: 'bold', bold: true }, { text: ' word' }], { id: 'h' }), paragraph('Below.', { id: 'p' })] });
  const source = createJinshuSource({ key: 'w3', defaultDoc: doc });
  const { screen, settle } = await mountLive(source);
  assert.ok(screen.getByText('A bold word'), 'one run, none of it apart');
  screen.press(openerOf(screen, 'h'));
  await settle();
  const field = () => screen.queryAll(n => n.tag === 'textarea')[0];
  assert.equal(field().props.inputValue, 'A bold word');
  screen.press(openerOf(screen, 'p'));
  await settle();
  assert.deepEqual(source.getState().doc.blocks[0].runs, doc.blocks[0].runs);
});

test('keys: Backspace at the start turns a heading back into text, then joins the paragraph above, one step each, the caret at the join', async () => {
  const doc = createDocument({ blocks: [paragraph('Hello ', { id: 'a' }), heading(2, 'world', { id: 'b' })] });
  const source = createJinshuSource({ key: 'w3', defaultDoc: doc });
  const { screen, settle } = await mountLive(source);
  screen.press(openerOf(screen, 'b'));
  await settle();
  screen.selectText(byLabel(screen, 'Edit heading'), 0);
  screen.key(byLabel(screen, 'Edit heading'), 'Backspace', { selection: { start: 0, end: 0 } });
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
  screen.press(openerOf(screen, 'p2'));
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
  screen.press(openerOf(screen, 'p1'));
  await settle();
  screen.type(byLabel(screen, 'Edit paragraph'), 'Intro **now**');
  await settle();
  assert.ok(screen.command('Mod+Shift+C'));
  await settle();
  screen.press(openerOf(screen, 'h'));
  await settle();
  screen.command('Mod+Shift+C');
  await settle();
  assert.deepEqual(screen.clipboard.map(copy => copy.text), ['Intro **now**', '## Limits']);
  assert.match(screen.clipboard[0].html, /Intro <strong>now<\/strong>/);
  assert.match(screen.clipboard[1].html, /<h2>Limits<\/h2>/);
  assert.equal(source.getState().history.length, 1, 'only leaving the paragraph wrote its typing');
});

test('keys: ArrowUp and ArrowDown leave a paragraph only from its first or last line', async () => {
  const doc = createDocument({ blocks: [paragraph('One', { id: 'p1' }), paragraph('A long paragraph\nthat wraps over\nthree lines', { id: 'p2' }), paragraph('Three', { id: 'p3' })] });
  const source = createJinshuSource({ key: 'w3', defaultDoc: doc });
  const { screen, settle } = await mountLive(source);
  screen.press(openerOf(screen, 'p2'));
  await settle();
  const field = () => byLabel(screen, 'Edit paragraph');
  screen.selectText(field(), 20, 20, { line: 0, lineCount: 1 });
  // Not prevented: the key goes on to the field, which moves the caret a line.
  assert.deepEqual(screen.key(field(), 'ArrowUp'), { prevented: false });
  assert.deepEqual(screen.key(field(), 'ArrowDown'), { prevented: false });
  await settle();
  assert.equal(field().props.inputValue, 'A long paragraph\nthat wraps over\nthree lines', 'a middle line keeps the caret in the block');
  screen.selectText(field(), 40, 40, { line: 2, lineCount: 3 });
  screen.key(field(), 'ArrowDown');
  await settle();
  assert.equal(field().props.inputValue, 'Three', 'the last line goes on to the block below');
  screen.selectText(field(), 0, 0, { line: 0, lineCount: 1 });
  screen.key(field(), 'ArrowUp');
  await settle();
  assert.equal(field().props.inputValue, 'A long paragraph\nthat wraps over\nthree lines');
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
  screen.key(byLabel(screen, 'Edit item 3'), 'Backspace', { selection: { start: 0, end: 0 } });
  await settle();
  assert.deepEqual(blocks().map(x => x.type), ['paragraph', 'list', 'paragraph'], 'the empty item left the list');
  assert.equal(steps(), 3);
  screen.key(byLabel(screen, 'Edit paragraph'), 'Backspace', { selection: { start: 0, end: 0 } });
  await settle();
  assert.deepEqual(blocks().map(x => x.id), ['p', 'l'], 'the empty line went');
  assert.equal(byLabel(screen, 'Edit item 2').props.inputValue, 'Two', 'the caret ends the list again');
  assert.equal(steps(), 4);

  screen.selectText(byLabel(screen, 'Edit item 2'), 0);
  screen.key(byLabel(screen, 'Edit item 2'), 'Backspace', { selection: { start: 0, end: 0 } });
  await settle();
  assert.deepEqual(blocks()[1].items.map(i => plainText(i.runs)), ['OneTwo']);
  assert.equal(byLabel(screen, 'Edit item 1').props.inputValue, 'OneTwo');
  assert.deepEqual(selected(byLabel(screen, 'Edit item 1')), [3, 3], 'the caret sits at the join');
  assert.equal(steps(), 5);

  screen.selectText(byLabel(screen, 'Edit item 1'), 0);
  screen.key(byLabel(screen, 'Edit item 1'), 'Backspace', { selection: { start: 0, end: 0 } });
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
  screen.press(openerOf(screen, 'qp'));
  await settle();
  screen.key(byLabel(screen, 'Edit paragraph'), 'Backspace', { selection: { start: 0, end: 0 } });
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
  screen.press(byLabel(screen, 'Edit row 1, column 1'));
  await settle();
  screen.type(byLabel(screen, 'Row 1, column 1'), 'x');
  screen.key(byLabel(screen, 'Row 1, column 1'), 'Tab');
  await settle();
  assert.ok(hasLabel(screen, 'Row 1, column 2'), 'Tab went to the next cell');
  assert.equal(plainText(source.getState().doc.blocks[0].rows[1].cells[0].runs), 'x', 'the cell left saved what it held');
  screen.key(byLabel(screen, 'Row 1, column 2'), 'Shift+Tab');
  await settle();
  screen.key(byLabel(screen, 'Row 1, column 1'), 'Shift+Tab');
  await settle();
  assert.ok(hasLabel(screen, 'Header, column 2'), 'Shift+Tab goes back across the row break');
  screen.key(byLabel(screen, 'Header, column 2'), 'Tab');
  await settle();
  screen.key(byLabel(screen, 'Row 1, column 1'), 'Tab');
  await settle();
  screen.key(byLabel(screen, 'Row 1, column 2'), 'Tab');
  await settle();
  assert.equal(source.getState().doc.blocks[0].rows.length, 3, 'a row was added');
  assert.ok(hasLabel(screen, 'Row 2, column 1'));
});

test('shortcuts: Mod+2 and Mod+0 turn the line, Mod+B marks the selection as the format bar does, Mod+K opens the link panel with the selection', async () => {
  const doc = createDocument({ blocks: [paragraph('Jinshu stores documents', { id: 'p' })] });
  const source = createJinshuSource({ key: 'w3', defaultDoc: doc });
  const { screen, settle } = await mountLive(source);
  screen.press(openerOf(screen, 'p'));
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
  screen.press(openerOf(screen, 'e'));
  await settle();
  screen.key(byLabel(screen, 'Edit paragraph'), 'Mod+/');
  await settle();
  assert.equal(byLabel(screen, 'Edit paragraph').props.inputValue, '', 'nothing is typed for it');
  assert.ok(menuOpen());
  screen.key(byLabel(screen, 'Edit paragraph'), 'Mod+/');
  await settle();
  assert.ok(!menuOpen(), 'the same keys close it');
  assert.equal(byLabel(screen, 'Edit paragraph').props.inputValue, '');

  screen.press(openerOf(screen, 'k'));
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
    screen.press(openerOf(screen, id));
    await settle();
    screen.type(field(), text);
    await settle();
  };
  /** Key by key, as rules at a line's start need. */
  const keysInto = async (id, text) => {
    screen.press(openerOf(screen, id));
    await settle();
    await keyIn({ screen, settle }, text);
  };
  const block = id => source.getState().doc.blocks.find(b => b.id === id);
  return { source, screen, settle, field, typeInto, keysInto, block };
}

test('line-start rules from a Chinese keyboard: full-width marks and the shapes it types work as the half-width ones', async () => {
  const { screen, settle, field, keysInto, block } = await mountBlank(['h', 'q1', 'q2', 'b1', 'b2', 't', 'o', 'c', 'g', 'm']);
  await keysInto('h', '＃＃　标题！');
  screen.blur(only(screen));
  await settle();
  assert.deepEqual([block('h').type, block('h').level, plainText(block('h').runs)], ['heading', 2, '标题！'], 'the words keep their own punctuation');
  await keysInto('q1', '＞ 引用');
  assert.equal(block('q1').type, 'quote');
  await keysInto('q2', '》 引用');
  assert.equal(block('q2').type, 'quote');
  assert.equal(byLabel(screen, 'Edit paragraph').props.inputValue, '引用');
  await keysInto('b1', '－ 一项');
  assert.deepEqual([block('b1').type, block('b1').style], ['list', 'bullet']);
  await keysInto('b2', '—— 一项');
  assert.deepEqual([block('b2').type, block('b2').style], ['list', 'bullet']);
  await keysInto('t', '【】 任务');
  assert.deepEqual([block('t').style, block('t').items[0].checked === true], ['task', false]);
  await keysInto('o', '３．　第三');
  assert.deepEqual([block('o').style, block('o').start], ['ordered', 3]);
  await keysInto('c', '···py');
  screen.key(field(), 'Enter');
  await settle();
  assert.deepEqual([block('c').type, block('c').language], ['code', 'py']);
  await keysInto('g', '｜ 周 ｜ 主题 ｜');
  screen.key(field(), 'Enter');
  await settle();
  assert.equal(block('g').type, 'table');
  assert.equal(plainText(block('g').rows[0].cells[1].runs), '主题');
  // Chinese punctuation bounds inline shorthand.
  await keysInto('m', '好，**粗**。');
  screen.blur(field());
  await settle();
  assert.deepEqual(block('m').runs.map(r => [r.text, r.bold === true]), [['好，', false], ['粗', true], ['。', false]]);
});

test('undo a line-start rule: the first undo gives back the paragraph with the marker typed, the second the typing', async () => {
  const { source, screen, settle, field, keysInto, block } = await mountBlank(['h', 'l', 'c']);
  await keysInto('h', '# ');
  assert.equal(block('h').type, 'heading');
  assert.equal(source.getState().history.length, 2, 'the typing and the change, one step each');
  assert.equal(source.getState().history[1].noteWord.key, '@jinshu.note.turnInto');
  source.undo();
  assert.deepEqual([block('h').type, plainText(block('h').runs)], ['paragraph', '# ']);
  source.undo();
  assert.equal(plainText(block('h').runs), '');

  await keysInto('l', '－ ');
  assert.equal(block('l').type, 'list');
  source.undo();
  assert.deepEqual([block('l').type, plainText(block('l').runs)], ['paragraph', '－ '], 'as typed, full-width');

  await keysInto('c', '```js');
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
  assert.equal(text, 'see https://x.com/a_(b). ', 'the field shows the address alone');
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
  screen.press(openerOf(screen, 'p'));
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

test('a panel of the toolbar takes the focus as it opens, and closed without a word gives it back to the text', async () => {
  const doc = createDocument({ blocks: [paragraph('Some words here.', { id: 'a' })] });
  const { screen, settle } = await mountLive(createJinshuSource({ key: 'w3', defaultDoc: doc }));
  screen.press(openerOf(screen, 'a'));
  await settle();
  const field = () => byLabel(screen, 'Edit paragraph');
  for (const [button, first] of [['Link', 'Link text'], ['Equation', 'LaTeX equation'], ['Insert', null], ['Insert Table', null]]) {
    const before = field().props.focusRequest ?? 0;
    const opener = findIn(screen.root, n => n.tag === 'button' && n.props.ariaLabel === button).at(-1);
    screen.press(opener);
    await settle();
    if (first) assert.ok(byLabel(screen, first).props.focusRequest, `${button}: the keys go to its first field`);
    screen.press(opener);
    await settle();
    assert.equal(field().props.focusRequest, before + 1, `${button}: the keys are back in the text`);
  }
});

test('the bar beside the selection opens the link panel there, offers only what the document holds, and stays off a coarse pointer', async () => {
  const doc = createDocument({ blocks: [paragraph('see the docs here', { id: 'p' })] });
  const { screen, settle } = await mountLive(createJinshuSource({ key: 'w3', defaultDoc: doc, format: 'markdown' }));
  const bubble = () => screen.queryAll(n => n.testId === 'w3-format-bubble')[0];
  const inBubble = label => screen.queryAll(n => labelOf(n) === label && within(n, bubble()))[0];
  screen.press(openerOf(screen, 'p'));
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
  phone.screen.press(openerOf(phone.screen, 'p'));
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
  const other = { kind: 'app', id: 'sync' };
  assert.deepEqual(applyBatch(source, { batchId: 'x', origin: other, base: source.getState().revision, ops: [{ op: 'edit', id: 'i2', find: 'Eggs', replace: 'Bread' }] }).problems, []);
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
  applyBatch(source, { batchId: 'x', origin: { kind: 'app', id: 'sync' }, base: source.getState().revision, ops: [{ op: 'edit', id: 'i2', find: 'Eggs', replace: 'Bread' }] });
  await settle();
  screen.type(byLabel(screen, 'Edit item 1'), 'Buy oat milk');
  screen.selectText(byLabel(screen, 'Edit item 1'), 12);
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
  assert.equal(only(screen).props.inputValue, 'Buy milk', 'the caret goes to what came back');
  screen.press(byLabel(screen, 'Edit item 2'));
  await settle();
  screen.type(byLabel(screen, 'Edit item 2'), 'Typed after undo');
  screen.selectText(byLabel(screen, 'Edit item 2'), 16);
  screen.key(byLabel(screen, 'Edit item 2'), 'Enter');
  await settle();
  assert.deepEqual(source.getState().doc.blocks[0].items.map(item => plainText(item.runs)), ['Buy milk', 'Typed after undo', '']);
});

/** Goes on in what stands over the document until it says `text`. */
async function stepTo(screen, settle, text) {
  for (let n = 0; n < 9 && !hasText(screen, text); n++) {
    screen.press(byLabel(screen, 'Next item'));
    await settle();
  }
  assert.ok(hasText(screen, text), text);
}

const LOST_STALE = 'This changed while you were typing, so your text was not applied';

test('a quote saved over a change made after it opened is refused, and the editor says so instead of reverting silently', async () => {
  const doc = createDocument({ blocks: [quote([paragraph('Said', { id: 'q1' })], { id: 'q' }), paragraph('End', { id: 'z' })] });
  const source = createJinshuSource({ key: 'w3', defaultDoc: doc });
  const { screen, settle } = await mountLive(source);
  screen.press(openerOf(screen, 'q1'));
  await settle();
  screen.type(byLabel(screen, 'Edit paragraph'), 'Said by me');
  const other = { kind: 'app', id: 'sync' };
  applyBatch(source, { batchId: 'x', origin: other, base: source.getState().revision, ops: [{ op: 'edit', id: 'q1', find: 'Said', replace: 'Said elsewhere' }] });
  await settle();
  assert.ok(!hasText(screen, LOST_STALE));
  screen.key(byLabel(screen, 'Edit paragraph'), 'Escape');
  await settle();
  assert.equal(plainText(source.getState().doc.blocks[0].blocks[0].runs), 'Said elsewhere', 'the other change is not written over');
  assert.ok(hasText(screen, LOST_STALE));
  assert.ok(hasText(screen, 'Said by me'), 'with the words that were typed');
  // An edit elsewhere landing does not take the notice away.
  screen.press(openerOf(screen, 'z'));
  await settle();
  screen.type(byLabel(screen, 'Edit paragraph'), 'The end');
  screen.key(byLabel(screen, 'Edit paragraph'), 'Escape');
  await settle();
  assert.equal(plainText(source.getState().doc.blocks[1].runs), 'The end');
  assert.ok(hasText(screen, LOST_STALE));
  pressText(screen, 'Discard…');
  await settle();
  assert.ok(hasText(screen, 'Said by me'), 'one press deletes nothing');
  pressText(screen, 'Delete permanently');
  await settle();
  assert.ok(!hasText(screen, LOST_STALE));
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
  for (const label of labeled(cMount.screen, 'Edit item 1').map((_, index) => index)) {
    cMount.screen.press(labeled(cMount.screen, 'Edit item 1')[label]);
    await cMount.settle();
    cMount.screen.key(cMount.screen.queryAll(n => n.tag === 'textarea')[0], 'Escape');
    await cMount.settle();
  }
  assert.deepEqual(containerSource.getState().doc.blocks.map(b => b.id), ['q', 'c', 'k'], 'non-paragraph containers survive open+close');
  assert.equal(containerSource.getState().doc.blocks[0].blocks.length, 1, 'no ghost empty paragraph injected');
  assert.equal(containerSource.getState().doc.blocks[0].blocks[0].type, 'list');

  // J-02: Enter split preserves InlineAtom after caret and records one atomic undo batch.
  const atomDoc = createDocument({
    blocks: [paragraph([{ text: 'Hello ' }, { inline: 'x-app-mention', version: 1, id: 'at1', fallback: '@Ada', attributes: { userId: 'u1' } }], { id: 'p1' })],
  });
  const atomSource = createJinshuSource({ key: 'w3', defaultDoc: atomDoc });
  const aMount = await mountLive(atomSource);
  aMount.screen.press(openerOf(aMount.screen, 'p1'));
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
  uMount.screen.press(openerOf(uMount.screen, 'p1'));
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
  sMount.screen.press(byLabel(sMount.screen, 'Edit code'));
  await sMount.settle();
  const codeInput = sMount.screen.queryAll(n => n.tag === 'textarea' && n.props.inputValue === 'const a = 1;')[0];
  sMount.screen.type(codeInput, 'const a = 2;');
  await sMount.settle();
  pressText(sMount.screen, 'Save');
  await sMount.settle();
  assert.ok(savedTexts.at(-1)?.includes('const a = 2;'), 'channel Save flushes unblurred CodeBlockEditor draft');

  const cellBtn = byLabel(sMount.screen, 'Edit row 1, column 1');
  sMount.screen.press(cellBtn);
  await sMount.settle();
  const cellField = () => sMount.screen.queryAll(n => n.tag === 'textarea' && (n.props.inputValue === 'old' || n.props.inputValue === 'line1\nline2'))[0];
  sMount.screen.type(cellField(), 'line1\nline2');
  await sMount.settle();
  sMount.screen.blur(cellField());
  await sMount.settle();
  assert.equal(plainText(saveSource.getState().doc.blocks[1].rows[1].cells[0].runs), 'line1 line2', 'Markdown table cell normalizes multiline text');

  sMount.screen.press(openerOf(sMount.screen, 'p2'));
  await sMount.settle();
  sMount.screen.type(byLabel(sMount.screen, 'Edit paragraph'), '——');
  sMount.screen.type(byLabel(sMount.screen, 'Edit paragraph'), '——\u3000');
  await sMount.settle();
  assert.equal(saveSource.getState().doc.blocks[2].type, 'list', 'em-dash + full-width space triggers bullet list');
});

test('inline markdown, regex atom preservation, URL auto-linking, duplicate atom IDs, and CJK spacing', async () => {
  const { toggleMarkAt, splitAt, linkAt, urlEndingAt, inlinesToShorthand } = await import('./inlineMarkdown.ts');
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
  assert.deepEqual(splitAt('*italic **and bold***', { start: 18, end: 18 }).map(half => inlinesToShorthand(half)), ['*italic **and bold***', '']);
  assert.deepEqual(splitAt('***abc***', { start: 3, end: 3 }).map(half => inlinesToShorthand(half)), ['', '***abc***']);
  assert.deepEqual(splitAt('**a *b***', { start: 6, end: 6 }).map(half => inlinesToShorthand(half)), ['**a *b***', '']);
  assert.deepEqual(splitAt('**ab** **cd**', { start: 3, end: 10 }).map(half => inlinesToShorthand(half)), ['**a**', '**d**']);

  // J-07 & J-08: linkAt preserves outer whitespace and escapes unbalanced parens; urlEndingAt strips paired closing marks and urlLinkOp links the right bare URL.
  const site = ['ht', 'tps://x.dev'].join('');
  assert.equal(linkAt('see word here', { start: 4, end: 9 }, `${site}/a b)`, '').text, `see [word](<${site}/a b)>) here`);
  assert.deepEqual(urlEndingAt(`~~${site}~~`, site.length + 4), { start: 2, end: 2 + site.length, href: site });
  assert.deepEqual(urlEndingAt(`==${site}==`, site.length + 4), { start: 2, end: 2 + site.length, href: site });
  const linkSource = createJinshuSource({
    key: 'w3',
    defaultDoc: createDocument({ blocks: [paragraph([{ text: '官网', link: site }, { text: ` ${site}, and ${site}` }], { id: 'p1' })] }),
  });
  const lMount = await mountLive(linkSource);
  lMount.screen.press(openerOf(lMount.screen, 'p1'));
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
    { env: desk, channels: { syncDoc: (params, channel) => serveOn(source, params, channel) } },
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

  focusScreen.press(openerOf(focusScreen, 'cp1'));
  await focusScreen.settle();
  assert.deepEqual(dimmedIds(), ['h1', 'l1'], 'focusMode dims only non-active top-level blocks, keeping Columns undimmed');
  const colField = () => byLabel(focusScreen, 'Edit paragraph');
  focusScreen.selectText(colField(), 0, 3);
  await focusScreen.settle();
  const boldBtn = byLabel(focusScreen, 'Bold');
  assert.notEqual(boldBtn.props.ariaDisabled, 1, 'bottom format bar Bold is enabled for open column paragraph');
  focusScreen.press(boldBtn);
  await focusScreen.settle();
  assert.equal(colField().props.inputValue, '**col** text', 'format bar Bold formats text inside ColumnsBlockEditor');

  focusScreen.key(colField(), 'Escape');
  await focusScreen.settle();
  assert.deepEqual(dimmedIds(), [], 'leaving the column lights every block again');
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
    applyBatch(source, {
      batchId: id,
      origin: { kind: 'person', id: 'peer' },
      base: source.getState().revision,
      mode: 'direct',
      ops,
    });

  // 1. Open CodeBlockEditor untouched -> direct external edit & undo -> open textarea reflects both and Done does not clobber.
  screen.press(byLabel(screen, 'Edit code'));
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
  screen.key(codeField(), 'Escape');
  await settle();
  assert.equal(source.getState().doc.blocks[0].code, 'const x = 3;', 'closing untouched CodeBlockEditor preserves external update');

  // 2. Open TableBlockEditor cell untouched -> direct update & blur -> keeps external update without clobbering.
  screen.press(byLabel(screen, 'Edit row 1, column 1'));
  await settle();
  const cellField = () => byLabel(screen, 'Row 1, column 1');
  assert.equal(cellField().props.inputValue, 'Alice');
  directApply('ext-t1', [{ op: 'replace', id: 't1', blocks: [table(['Name'], [['Bob']], { id: 't1' })] }]);
  await settle();
  assert.equal(cellField().props.inputValue, 'Bob', 'open untouched table cell reflects external update');
  screen.blur(cellField());
  await settle();
  assert.equal(plainText(source.getState().doc.blocks[1].rows[1].cells[0].runs), 'Bob', 'blurring untouched table cell keeps external update');

  // 3. Open ColumnsBlockEditor paragraph (after bold edit + Undo while still open) & MathBlockEditor untouched -> sync cleanly.
  screen.press(openerOf(screen, 'cp1'));
  await settle();
  const colField = () => byLabel(screen, 'Edit paragraph');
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

  screen.press(openerOf(screen, 'cm1'));
  await settle();
  const mathField = () => byLabel(screen, 'Edit equation');
  assert.equal(mathField().props.inputValue, 'a + b');
  directApply('ext-m1', [{ op: 'update', id: 'cm1', attributes: { latex: 'x^2 + y^2' } }]);
  await settle();
  assert.equal(mathField().props.inputValue, 'x^2 + y^2', 'open untouched MathBlockEditor reflects external update');
  screen.blur(mathField());
  await settle();
  assert.equal(source.getState().doc.blocks[2].columns[1].blocks[0].latex, 'x^2 + y^2');

  // 4. Dirty edit in open CodeBlockEditor concurrent with external edit carries stale base so source refuses silent overwrite.
  screen.press(byLabel(screen, 'Edit code'));
  await settle();
  screen.type(codeField(), 'const x = 99;');
  await settle();
  directApply('ext-c3', [{ op: 'update', id: 'c1', attributes: { code: 'const x = 42;' } }]);
  await settle();
  screen.key(codeField(), 'Escape');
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

  screen.press(openerOf(screen, 'cp1'));
  await settle();
  const colField = () => byLabel(screen, 'Edit paragraph');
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
  screen.press(openerOf(screen, 'cp2'));
  await settle();
  const rightField = () => byLabel(screen, 'Edit paragraph');
  const inlineHtml = '<meta charset="utf-8"><b>very</b> <em>clear</em> ';
  const resInline = screen.paste(rightField(), { text: 'very clear ', html: inlineHtml, selection: { start: 0, end: 0 } });
  assert.equal(resInline.prevented, true);
  await settle();
  assert.equal(rightField().props.inputValue, '**very** *clear* right side');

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
  screen.press(openerOf(screen, 'p1'));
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

test('phone: the block worked in has its actions in the keyboard bar, at any depth, with those of what is around it', async () => {
  const source = createJinshuSource({
    key: 'w3',
    defaultDoc: createDocument({
      blocks: [
        columns([{ id: 'c1', blocks: [paragraph('Left', { id: 'l' })] }, { id: 'c2', blocks: [paragraph('Right', { id: 'r' })] }], { id: 'cols' }),
        list('bullet', [listItem('One', { id: 'i1' }), listItem('Two', { id: 'i2' })], { id: 'ul' }),
        codeBlock('a = 1', { id: 'k' }),
        table(['A'], [['1']], { id: 't' }),
      ],
    }),
  });
  const { screen, settle } = await mountLive(source, phone);
  const act = async (...path) => {
    screen.press(byLabel(screen, 'Block actions'));
    await settle();
    for (const word of path) {
      pressText(screen, word);
      await settle();
    }
  };
  assert.ok(!hasLabel(screen, 'Block actions'), 'nothing is worked in');
  screen.press(openerOf(screen, 'r'));
  await settle();
  const button = byLabel(screen, 'Block actions');
  assert.ok(!insideRow(button, 'cols'), 'in the bar with Done, not over the text');
  await act('Duplicate block');
  const cols = () => findBlockById(source.getState().doc, 'cols');
  assert.deepEqual(cols().columns[1].blocks.map(b => plainText(b.runs)), ['Right', 'Right']);
  await act('Whole column layout', 'Move down');
  assert.deepEqual(source.getState().doc.blocks.map(b => b.id), ['ul', 'cols', 'k', 't'], 'the columns around it move whole');

  screen.press(byLabel(screen, 'Edit item 2'));
  await settle();
  await act('Indent');
  assert.equal(findBlockById(source.getState().doc, 'ul').items[0].blocks[0].items[0].id, 'i2');
  await act('Outdent');
  assert.deepEqual(findBlockById(source.getState().doc, 'ul').items.map(i => i.id), ['i1', 'i2']);
  await act('Delete item');
  assert.deepEqual(findBlockById(source.getState().doc, 'ul').items.map(i => i.id), ['i1']);
  assert.ok(hasLabel(screen, 'Edit item 1') && screen.queryAll(n => n.tag === 'textarea').length === 1, 'the caret goes to the item above');

  screen.press(byLabel(screen, 'Edit code'));
  await settle();
  await act('Move up');
  assert.deepEqual(source.getState().doc.blocks.map(b => b.id), ['ul', 'k', 'cols', 't']);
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

test('phone: after a selected block is deleted the one before it is in hand, its text open or itself selected; for a first one, the columns around it or nothing', async () => {
  const first = createDocument({ blocks: [image('https://cdn.example/a.png', { id: 'img', alt: 'A chart' }), paragraph('End', { id: 'e' })] });
  // `word` is one only the bar of the block then selected has.
  for (const [what, name, fieldText, word, doc = mediaDoc()] of [
    ['after text', 'Image: A chart', 'Intro', null],
    ['after media', 'Video: Lecture', null, 'Small'],
    ['first in a column', 'Image: Inset', null, 'Equal widths'],
    ['first of the document', 'Image: A chart', null, null, first],
  ]) {
    const { screen, settle } = await mountLive(withMedia({ defaultDoc: doc }), phone);
    screen.press(byLabel(screen, name));
    await settle();
    screen.press(findIn(selectionBar(screen), n => labelOf(n) === 'Delete')[0]);
    await settle();
    const [field] = screen.queryAll(n => n.tag === 'textarea');
    assert.equal(field?.props.inputValue ?? null, fieldText, what);
    assert.ok(word ? barWords(screen).includes(word) : selectionBar(screen) === null, what);
    if (fieldText) assert.deepEqual(selected(field), [fieldText.length, fieldText.length], 'the caret at its end');
  }
});

test('the toolbar has a way to the tools an edge hides, and none where the row fits', async () => {
  const { screen, settle } = await mountLive(createJinshuSource({ key: 'w3', defaultDoc: lessonDoc() }));
  const row = () => findIn(byLabel(screen, 'Document toolbar'), n => n.tag === 'scroll')[0];
  const ways = () => ['First tools', 'Last tools'].filter(label => hasLabel(screen, label));
  for (const [what, frame, tools, edges, shown] of [
    ['fits', 600, 500, {}, []],
    ['too wide, at its start', 300, 500, { start: true, end: false }, ['Last tools']],
    ['too wide, in the middle', 300, 500, { start: false, end: false }, ['First tools', 'Last tools']],
    ['too wide, at its end', 300, 500, { start: false, end: true }, ['First tools']],
    ['fits again', 600, 500, { start: true, end: true }, []],
  ]) {
    screen.layout(row(), { width: frame, height: 40 });
    screen.layout(row().children[0], { width: tools, height: 40 });
    for (const [edge, at] of Object.entries(edges)) screen.scrollEdge(row(), edge, at);
    await settle();
    assert.deepEqual(ways(), shown, what);
  }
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
  const keysOf = name => screen.queryAll(n => n.tag === 'textarea' && labelOf(n) === name)[0];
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
  screen.key(screen.queryAll(n => n.tag === 'textarea' && labelOf(n) === 'Columns')[0], 'Enter');
  await settle();
  assert.ok(screen.queryAll(n => n.tag === 'textarea' && labelOf(n) === 'Image: Inset')[0], 'the first block of the first column');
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
  screen.key(screen.queryAll(n => n.tag === 'textarea' && labelOf(n) === 'Columns')[0], 'Enter');
  await settle();
  assert.equal(byLabel(screen, 'Edit paragraph').props.inputValue, 'Left');
  assert.equal(selectionBar(screen), null);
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
  await applyBatch(source, { batchId: 'x', origin: { kind: 'person', id: 'me' }, base: source.getState().revision, ops: [{ op: 'delete', id: 'cf' }] });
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
  screen.press(openerOf(screen, 'p'));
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
  screen.press(openerOf(screen, 'p'));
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
  mdView.screen.press(byLabel(mdView.screen, 'Select: Image without a description'));
  await mdView.settle();
  assert.ok(!hasText(mdView.screen, 'Add a caption'));
  pressText(mdView.screen, 'Add alt text');
  await mdView.settle();
  mdView.screen.type(byLabel(mdView.screen, 'Alt text'), 'A chart');
  mdView.screen.key(byLabel(mdView.screen, 'Alt text'), 'Enter');
  await mdView.settle();
  assert.equal(md.getState().doc.blocks[1].alt, 'A chart');
  assert.match(md.file(), /!\[A chart\]/);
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

const typedFields = {
  'the title': { open: 'Edit document title', field: 'Document title' },
  'a paragraph': { open: 'p1', field: 'Edit paragraph' },
  'a code block': { open: 'Edit code', field: 'Code' },
  'the language of code': { open: 'Edit code', field: 'Language' },
  'an image’s alt text': { open: 'Image: A chart', steps: ['More', 'Alt text'], field: 'Alt text' },
  'a file’s name': { open: 'File: Notes', steps: ['More', 'Name and description'], field: 'File name' },
  'a file’s description': { open: 'File: Notes', steps: ['More', 'Name and description'], field: 'File description' },
  'an audio’s title': { open: 'Audio: Talk', steps: ['More', 'Title'], field: 'Title' },
  'a formula in its panel': { open: 'p1', button: 'Equation', field: 'LaTeX equation' },
  'a link’s address in its panel': { open: 'p1', button: 'Link', field: 'Link address', words: 'https://kept.example/words' },
  'a link’s text, its address still missing': { open: 'p1', button: 'Link', field: 'Link text' },
};
for (const [what, { open, button, steps = [], field, words = 'Kept words' }] of Object.entries(typedFields)) {
  test(`words typed in ${what} are unsaved from the first letter, and in the copy and the file while it is open`, async () => {
    const [copies, files] = [[], []];
    const doc = createDocument({
      title: 'Week 3',
      blocks: [
        paragraph('Intro', { id: 'p1' }),
        codeBlock('let a;', { id: 'c', language: 'js' }),
        image('https://cdn.example/a.png', { id: 'img', alt: 'A chart' }),
        fileBlock('https://cdn.example/n.pdf', 'Notes', { id: 'f' }),
        audio('https://cdn.example/t.mp3', { id: 'au', title: 'Talk' }),
      ],
    });
    const source = createJinshuSource({
      key: 'w3', defaultDoc: doc,
      save: async ({ text }) => (files.push(text), { status: 'saved', version: String(files.length) }),
      saveAs: async ({ text }) => (copies.push(text), { status: 'saved' }),
    });
    const { screen, settle } = await mountLive(source, open.includes(': ') ? phone : desk);
    screen.press(open === 'p1' ? openerOf(screen, 'p1') : byLabel(screen, open));
    await settle();
    if (button) screen.press(byLabel(screen, button));
    for (const step of steps) {
      await settle();
      pressText(screen, step);
    }
    await settle();
    const place = () => screen.queryAll(n => (n.tag === 'input' || n.tag === 'textarea') && labelOf(n) === field)[0];
    const stands = () => [source.getState().unsaved, source.getState().saveStatus];
    screen.type(place(), 'pinyin', { composing: true });
    await screen.advance(1100);
    await settle();
    assert.deepEqual(stands(), ['in-memory', 'dirty']);
    screen.type(place(), words, { composing: true });
    await settle();
    assert.deepEqual(stands(), ['in-memory', 'dirty']);
    const copying = source.saveAs();
    await settle();
    assert.equal((await copying).status, 'saved');
    assert.ok(copies[0].includes(words), copies[0]);
    assert.equal((await saved(source, settle)).status, 'saved');
    assert.ok(files.at(-1).includes(words), files.at(-1));
    assert.equal(place().props.inputValue, words, 'it stays open as it was');
    screen.type(place(), `${words}2`);
    await settle();
    assert.deepEqual(stands(), ['in-memory', 'dirty'], 'the first letter after a save is told at once');
  });
}

test('every field a person types in tells the editor of each letter, but for those that hold no words of the document, and takes a paste with no text', () => {
  // The find bar looks for words; the selection of blocks has a hidden field for its keys.
  const others = ['internal/FindBar.tsx changeQuery', 'JinshuEditor/JinshuEditor.tsx bind:replaceQuery', 'JinshuEditor/BlockKeys.tsx bind:empty'];
  const ways = /^(?:\(text, event\) => typed\(\w+, text, event\)|text => typed\(.*\)|field\.onChange|typeTitle|fieldInput\(shown\)|input)$/;
  const src = new URL('../', import.meta.url);
  const [silent, seen, native] = [[], [], []];
  for (const path of readdirSync(src, { recursive: true }).filter(name => name.endsWith('.tsx') && !name.includes('.examples.'))) {
    const text = readFileSync(new URL(path, src), 'utf8');
    for (const [, tag, props] of text.matchAll(/<(textarea|input|TextInput|TextArea)\n([\s\S]*?)\n\s*\/?>/g)) {
      const change = /\bonChange=\{(.*)\}$/m.exec(props)?.[1] ?? 'bind:' + /\bbind=\{(\w+)\}/.exec(props)?.[1];
      const field = `${path} ${change}`;
      seen.push(field);
      if (!others.includes(field) && !ways.test(change)) silent.push(`${field} (${tag})`);
      if (tag !== 'TextInput' && !/\bonPaste=/.test(props)) native.push(field);
    }
  }
  assert.deepEqual([silent, native], [[], []]);
  assert.deepEqual(others.filter(field => !seen.includes(field)), []);
  assert.ok(seen.length > 12, String(seen));
});

test('a word typed and cells pasted right after it are two steps', async () => {
  const source = createJinshuSource({ key: 'w3', defaultDoc: createDocument({ blocks: [table(null, [['a', 'b'], ['c', 'd']], { id: 't' })] }) });
  const { screen, settle } = await mountLive(source);
  const cells = () => findBlockById(source.getState().doc, 't').rows.map(row => row.cells.map(cell => plainText(cell.runs ?? cell)));
  screen.press(byLabel(screen, 'Edit row 1, column 1'));
  await settle();
  const typed = `${only(screen).props.inputValue} typed`;
  screen.type(only(screen), typed);
  await settle();
  screen.paste(only(screen), { text: 'one\ttwo', selection: { start: 0, end: typed.length } });
  await settle();
  const pasted = cells();
  assert.deepEqual(pasted[0], ['one', 'two']);
  source.undo();
  await settle();
  assert.equal(cells()[0][0], typed);
  source.redo();
  await settle();
  assert.deepEqual(cells(), pasted);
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
  screen.cut(only(screen));
  await settle();
  assert.ok(findBlockById(source.getState().doc, 'img'), 'Cut leaves the replacement in progress');
  finish({ src: 'https://cdn.example/new.png' });
  await flush();
  await settle();
  const img = findBlockById(source.getState().doc, 'img');
  assert.deepEqual([img.src, img.alt], ['https://cdn.example/new.png', 'A chart']);
  assert.ok(!hasLabel(screen, 'Replacing'));
});

test('a new block whose upload failed says so, also once the rest is saved, and Discard removes it', async () => {
  const source = createJinshuSource({ key: 'w3', defaultDoc: lessonDoc(), save: async () => ({ status: 'saved', version: 'v2' }), media: { pick: async () => null, upload: async () => { throw new Error('offline'); } } });
  const { screen, settle } = await mountLive(source);
  screen.drop(screen.queryAll(n => n.props.onDrop)[0], ['shot.png']);
  await settle();
  await flush();
  await settle();
  assert.ok(hasText(screen, "Couldn't upload the file"));
  await saved(source, settle);
  await settle();
  assert.deepEqual([hasText(screen, 'Saved'), hasText(screen, '1 file not uploaded')], [false, true]);
  pressText(screen, 'Discard');
  await settle();
  assert.ok(!hasText(screen, '1 file not uploaded'));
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
  const keys = () => screen.queryAll(n => n.tag === 'textarea' && labelOf(n) === 'Image: Inset')[0];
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
  screen.key(screen.queryAll(n => n.tag === 'textarea' && labelOf(n) === 'Columns')[0], 'Enter');
  await settle();
  assert.ok(keys(), 'Enter goes back down to the image');
  screen.key(keys(), 'Escape');
  await settle();
  screen.key(screen.queryAll(n => n.tag === 'textarea' && labelOf(n) === 'Columns')[0], 'Escape');
  await settle();
  assert.equal(selectionBar(screen), null);

  screen.press(byLabel(screen, 'A chart'));
  await settle();
  screen.key(screen.queryAll(n => n.tag === 'textarea' && labelOf(n) === 'Image: A chart')[0], 'ArrowDown');
  await settle();
  const onVideo = screen.queryAll(n => n.tag === 'textarea' && labelOf(n) === 'Video: Lecture')[0];
  assert.ok(onVideo, 'Down selects the video');
  const videoKeys = () => screen.queryAll(n => n.tag === 'textarea' && labelOf(n) === 'Video: Lecture')[0];
  screen.type(onVideo, ' ');
  await settle();
  assert.deepEqual(ops, ['play'], 'Space plays');
  screen.key(videoKeys(), 'Backspace', { selection: { start: 0, end: 0 } });
  await settle();
  assert.equal(findBlockById(source.getState().doc, 'v'), undefined);
  assert.equal(selectionBar(screen), null, 'nothing is selected in its place');
  screen.key(gapField(screen), 'ArrowUp');
  await settle();
  assert.ok(screen.queryAll(n => n.tag === 'textarea' && labelOf(n) === 'Image: A chart')[0], 'an arrow goes on to the block before');
  screen.key(screen.queryAll(n => n.tag === 'textarea' && labelOf(n) === 'Image: A chart')[0], 'ArrowUp');
  await settle();
  assert.equal(byLabel(screen, 'Edit paragraph').props.inputValue, 'Intro', 'Up into text opens it');
});

test('desktop: Space shows the selected image large, and a second click on it does too', async () => {
  const { screen, settle } = await mountLive(withMedia());
  screen.press(byLabel(screen, 'A chart'));
  await settle();
  screen.type(screen.queryAll(n => n.tag === 'textarea' && labelOf(n) === 'Image: A chart')[0], ' ');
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
    getVersion: async () => (gone ? { missing: reason } : { version: 'v1' }),
    save: async () => ({ status: 'saved', version: 'v2' }),
    saveAs: async () => ({ status: 'saved' }),
  });
  return { source, lose: () => void (gone = true) };
}
const FILE_ACTIONS = 'recoveryActions={<view data-testid="app-reopen" />}';

for (const [reason, title, detail] of [
  ['not-found', 'File not found', 'It was moved or deleted.'],
  ['access-revoked', "Can't access this file", 'The app no longer has access to it.'],
]) {
  test(`file ${reason}: one notice with the app's actions; nothing to retry, and what is shown is unsaved only where it is the last copy`, async () => {
    const { source, lose } = fileSource(reason);
    const { screen, settle } = await mountLive(source, desk, FILE_ACTIONS);
    lose();
    await source.refresh();
    await settle();
    assert.ok(hasText(screen, title));
    assert.ok(hasText(screen, detail));
    assert.ok(screen.getByTestId('app-reopen'), "the app's action sits in the notice");
    assert.ok(!hasText(screen, 'Retry save'));
    for (const text of ['Save as…', 'Unsaved']) assert.equal(hasText(screen, text), reason === 'not-found', text);
  });

  test(`file ${reason} with unsaved changes: Save as joins the app's actions in the notice`, async () => {
    const { source, lose } = fileSource(reason);
    const { screen, settle } = await mountLive(source, desk, FILE_ACTIONS);
    lose();
    await source.refresh();
    applyBatch(source, { batchId: 'u1', origin: { kind: 'person', id: 'me' }, base: source.getState().revision, ops: [{ op: 'edit', id: 'p1', find: 'First', replace: 'Kept' }] });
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
async function mountLost(component, error, sources = lostSources(error), props = '') {
  const screen = await renderPage(
    linked => `import { useView } from '@lingxia/view';
import { ${component} } from ${JSON.stringify(`${linked}/src/index`)};
function Doc() {
  const { actions } = useView();
  if (!actions?.syncDoc) return <view />;
  return <${component} channel={actions.syncDoc} docKey="lost" ${component === 'JinshuEditor' ? 'confirmLeave={false} ' : ''}recoveryActions={<view data-testid="app-reopen" />} ${props} />;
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
    [Object.assign(new Error('no JSON'), { code: 'E_INVALID_DATA' }), "This document can't be opened", "The file can't be read as a document. It was not changed."],
  ]) {
    test(`${component}, no document and ${title}: only what happened and the app's actions`, async () => {
      const screen = await mountLost(component, error);
      assert.ok(hasText(screen, title));
      assert.ok(hasText(screen, detail));
      assert.ok(screen.getByTestId('app-reopen'));
      assert.ok(!hasText(screen, 'Retry'));
      assert.ok(!hasLabel(screen, 'Document toolbar'), 'no editing dock over nothing');
      assert.ok(!hasText(screen, 'Save as…'));
    });
  }
}

for (const component of ['JinshuEditor', 'JinshuView']) {
  test(`${component}, a document that could not be loaded: Retry beside the app's actions, and it comes once it can; offline it comes by itself`, async () => {
    let isUp = false;
    const sources = () => createJinshuSources(() => ({
      load: async () => {
        if (!isUp) throw new Error('offline');
        return { doc: createDocument({ blocks: [paragraph('Here at last.', { id: 'a' })] }), version: '1' };
      },
    }));
    const settled = async screen => {
      await flush();
      await screen.settle();
    };
    const screen = await mountLost(component, null, sources());
    assert.ok(hasText(screen, "Couldn't load this document") && screen.getByTestId('app-reopen'));
    assert.ok(!hasLabel(screen, 'Document toolbar'));
    pressText(screen, 'Retry');
    await settled(screen);
    assert.ok(hasText(screen, "Couldn't load this document"), 'still down');
    isUp = true;
    pressText(screen, 'Retry');
    await settled(screen);
    assert.ok(hasText(screen, 'Here at last.') && !hasText(screen, 'Retry'));

    isUp = false;
    let connected = false;
    const watchers = new Set();
    globalThis.lx = { network: { status: { get: () => ({ connected }), watch: tell => (watchers.add(tell), tell({ connected }), () => watchers.delete(tell)) } } };
    try {
      const away = await mountLost(component, null, sources());
      assert.ok(hasText(away, "You're offline") && hasText(away, 'Retry') && away.getByTestId('app-reopen'));
      pressText(away, 'Retry');
      await settled(away);
      assert.ok(hasText(away, "You're offline"));
      isUp = connected = true;
      [...watchers].forEach(tell => tell({ connected }));
      await settled(away);
      assert.ok(hasText(away, 'Here at last.') && !hasText(away, "You're offline"));
      assert.equal(watchers.size, 0);
    } finally {
      delete globalThis.lx;
    }
  });
}

test("a reader's own fallback stands for a document that could not be loaded", async () => {
  const screen = await mountLost('JinshuView', new Error('down'), undefined, 'fallback={<view data-testid="own" />}');
  assert.ok(screen.getByTestId('own') && !hasText(screen, 'Retry'));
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
  screen.press(openerOf(screen, 'p'));
  await settle();
  screen.type(byLabel(screen, 'Edit paragraph'), '/');
  await settle();
  assert.ok(hasText(screen, 'Table'));
  for (const mark of marks(screen)) assert.ok(textMarks.has(mark), `slash menu draws "${mark}" as text`);
});

test('the slash menu floats at the caret, scrolls inside, and arrows keep the chosen row named and in view', async () => {
  const doc = createDocument({ blocks: [paragraph('', { id: 'e' })] });
  const { screen, settle } = await mountLive(createJinshuSource({ key: 'w3', defaultDoc: doc }));
  screen.press(openerOf(screen, 'e'));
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


// ---------------------------------------------------------------------------------------------
// Never losing work: saving, leaving, undo, refused text and drafts.

const you = { kind: 'person', id: 'other-page' };
const agentOf = source => (ops, note) => applyBatch(source, { note, batchId: `a${source.getState().revision}`, origin: { kind: 'agent', id: 'codex', label: 'Codex' }, base: source.getState().revision, ops });
/** A device's draft store, with what it holds at hand. */
const deviceStore = (over = {}) => {
  const held = new Map();
  return { held, storage: { get: async k => held.get(k), set: async (k, v) => void held.set(k, structuredClone(v)), delete: async k => void held.delete(k), ...over } };
};
const paragraphField = screen => byLabel(screen, 'Edit paragraph');
const textOf = (source, id) => plainText(findBlockById(source.getState().doc, id).runs);
const isDisabled = node => node.props.enabled === 0;
async function typeIn({ screen, settle }, id, text) {
  screen.press(openerOf(screen, id));
  await settle();
  screen.type(paragraphField(screen), text);
  await settle();
}

test('leaving: the words typed last are in the draft, and the dialog says it is kept', async () => {
  const { held, storage } = deviceStore();
  const source = createJinshuSource({ key: 'w3', defaultDoc: lessonDoc(), storage, save: async () => ({ status: 'saved', version: 'v2' }) });
  const page = await mountLive(source, desk, 'confirmLeave');
  const { screen, settle } = page;
  await typeIn(page, 'p2', 'Typed last.');
  screen.requestLeave('back');
  await settle();
  assert.ok(hasText(screen, 'Your changes will stay on this device as a draft.'));
  assert.ok(!hasText(screen, 'Discard and leave'));
  pressText(screen, 'Keep draft and leave');
  await settle();
  await flush();
  assert.equal(textOf(source, 'p2'), 'Typed last.');
  assert.ok(JSON.stringify([...held.values()]).includes('Typed last.'));
});

test('leaving with nothing that keeps a draft: the dialog says the changes will be lost', async () => {
  const failing = deviceStore({ set: async () => { throw Error('disk full'); } });
  for (const storage of [undefined, failing.storage]) {
    const source = createJinshuSource({ key: 'w3', defaultDoc: lessonDoc(), ...(storage ? { storage } : {}), save: async () => ({ status: 'saved', version: 'v2' }) });
    const page = await mountLive(source, desk, 'confirmLeave');
    const { screen, settle } = page;
    await typeIn(page, 'p2', 'Typed last.');
    screen.key(paragraphField(screen), 'Escape');
    await settle();
    await flush();
    await settle();
    assert.equal(hasText(screen, "Your changes aren't kept on this device"), storage !== undefined, 'a store that fails says so while there is time to save');
    screen.requestLeave('back');
    await settle();
    assert.ok(hasText(screen, 'Leaving without saving will erase your unsaved changes.'));
    assert.ok(hasText(screen, 'Discard and leave'));
  }
});

test('leaving an auto-saving document asks nothing while its draft is kept, and asks once saving failed', async () => {
  for (const fails of [false, true]) {
    const { storage } = deviceStore();
    const source = createJinshuSource({ key: 'w3', defaultDoc: lessonDoc(), storage, saveMode: 'auto', save: async () => { if (fails) throw Error('away'); return { status: 'saved', version: 'v2' }; } });
    const page = await mountLive(source, desk, 'confirmLeave');
    const { screen, settle } = page;
    await typeIn(page, 'p2', 'Typed last.');
    if (fails) {
      screen.key(paragraphField(screen), 'Escape');
      await saved(source, settle);
      await settle();
    }
    screen.requestLeave('back');
    await settle();
    assert.equal(hasText(screen, 'You have unsaved changes'), fails);
  }
});

test('manual save: what is typed reaches the draft on a pause, the field still open; typing is told at most twice a second', async () => {
  const { held, storage } = deviceStore();
  const source = createJinshuSource({ key: 'w3', defaultDoc: lessonDoc(), storage, save: async () => ({ status: 'saved', version: 'v2' }) });
  let told = 0;
  const serve = (...args) => serveOn(source, ...args);
  const counted = { ...source, serve: (params, channel) => serve(params, { ...channel, closed: channel.closed, send: m => channel.send(m), onData: fn => channel.onData(m => { if (m.t === 'typing') told += 1; fn(m); }) }) };
  const page = await mountLive(counted);
  const { screen, settle } = page;
  screen.press(openerOf(screen, 'p2'));
  await settle();
  for (let n = 1; n <= 30; n++) screen.type(paragraphField(screen), 'Words '.repeat(n));
  await settle();
  assert.ok(told >= 1 && told <= 3, `${told} messages for 30 keys`);
  await new Promise(resolve => setTimeout(resolve, 1900));
  await settle();
  assert.ok(JSON.stringify([...held.values()]).includes('Words Words Words'));
  assert.ok(hasLabel(screen, 'Edit paragraph'));
});

test('text that was refused stays, to copy or to insert below; one undo takes the insert back', async () => {
  const source = createJinshuSource({ key: 'w3', defaultDoc: lessonDoc() });
  const page = await mountLive(source);
  const { screen, settle } = page;
  await typeIn(page, 'p2', 'Mine, with **weight**.');
  applyBatch(source, { batchId: 'x', origin: you, base: source.getState().revision, ops: [{ op: 'edit', id: 'p2', find: 'Second', replace: 'Their' }] });
  await settle();
  screen.key(paragraphField(screen), 'Escape');
  await settle();
  assert.equal(textOf(source, 'p2'), 'Their paragraph.');
  assert.ok(hasText(screen, 'Mine, with **weight**.'));
  assert.ok(hasText(screen, 'Copy the text'));
  pressText(screen, 'Insert below');
  await settle();
  const blocks = source.getState().doc.blocks;
  const at = blocks.findIndex(b => b.id === 'p2') + 1;
  assert.equal(plainText(blocks[at].runs), 'Mine, with weight.');
  assert.ok(blocks[at].runs.some(r => r.text === 'weight' && r.marks?.bold !== undefined || JSON.stringify(r).includes('bold')), 'its marks are kept');
  assert.ok(!hasText(screen, LOST_STALE));
  screen.press(byLabel(screen, 'Undo'));
  await settle();
  assert.equal(source.getState().doc.blocks.length, lessonDoc().blocks.length);
});

test('text past what one block holds: a paste is split, typing is told before the field closes, and what is refused says why', async () => {
  const words = count => 'All of it. '.repeat(count);
  const lengths = source => source.getState().doc.blocks.map(b => (b.code ?? plainText(b.runs)).length);
  const pasted = await liveDoc([paragraph('Start. ', { id: 'p' })]);
  pasted.screen.press(openerOf(pasted.screen, 'p'));
  await pasted.settle();
  pasted.screen.paste(only(pasted.screen), { text: words(6000) });
  await pasted.settle();
  assert.equal(lengths(pasted.source).length, 2);
  assert.equal(pasted.source.getState().doc.blocks.map(b => plainText(b.runs)).join('').trimEnd(), `Start. ${words(6000)}`.trimEnd());

  const { source, screen, settle } = await liveDoc([codeBlock('x'.repeat(49_999), { id: 'c' }), paragraph('Next', { id: 'n' })]);
  screen.press(byLabel(screen, 'Edit code'));
  await settle();
  screen.type(byLabel(screen, 'Code'), 'x'.repeat(50_002));
  await screen.advance(600);
  await settle();
  assert.ok(hasText(screen, 'This block is too long'), 'while the field is open');
  screen.press(openerOf(screen, 'n'));
  await settle();
  assert.ok(hasText(screen, 'Your text could not be applied') && hasText(screen, 'One block holds at most 50,000 characters.'));
  pressText(screen, 'Insert below');
  await settle();
  assert.deepEqual(lengths(source), [49_999, 50_000, 2, 4]);
  assert.ok(!hasText(screen, 'Your text could not be applied'));
});

test('Enter in a document that is full says so, and does not call words lost that are still there', async () => {
  const { source, screen, settle } = await liveDoc([paragraph('One', { id: 'p' }), ...[1249, 1249, 1249, 1248].map(length => quote(Array.from({ length }, () => paragraph('x'))))]);
  screen.press(openerOf(screen, 'p'));
  await settle();
  screen.type(only(screen), 'One more');
  screen.key(only(screen), 'Enter');
  await settle();
  assert.ok(hasText(screen, 'The document is full: it holds at most 5,000 blocks.'));
  assert.ok(!hasText(screen, 'Your text could not be applied'));
  screen.key(only(screen), 'Escape');
  await settle();
  assert.equal(textOf(source, 'p'), 'One more');
});

test('accepting a suggestion while typing: the typed words go in first and are not written over', async () => {
  const source = createJinshuSource({ key: 'w3', defaultDoc: lessonDoc() });
  const page = await mountLive(source);
  const { screen, settle } = page;
  await toolsOver({ w3: source }).edit({ key: 'w3', mode: 'suggest', note: 'Stronger start', ops: [{ op: 'edit', id: 'p1', find: 'First', replace: 'Opening' }] });
  await settle();
  await typeIn(page, 'p3', 'Third, and more.');
  screen.press(byLabel(screen, 'Accept'));
  await settle();
  assert.equal(textOf(source, 'p1'), 'Opening paragraph.');
  assert.equal(textOf(source, 'p3'), 'Third, and more.');
  assert.ok(!hasText(screen, LOST_STALE));
});

test('a save conflict: Compare shows what theirs would change; Use saved version is one step that undo takes back', async () => {
  const theirs = { ...lessonDoc(), blocks: lessonDoc().blocks.map(b => (b.id === 'p1' ? paragraph('Their opening.', { id: 'p1' }) : b)) };
  const source = createJinshuSource({ key: 'w3', defaultDoc: lessonDoc(), defaultVersion: 'v1', save: async () => ({ status: 'conflict', remoteDoc: theirs, remoteVersion: 'v2' }) });
  const page = await mountLive(source);
  const { screen, settle } = page;
  await typeIn(page, 'p3', 'Third, mine.');
  screen.key(paragraphField(screen), 'Escape');
  await settle();
  await saved(source, settle);
  await settle();
  pressText(screen, 'Compare');
  await settle();
  assert.ok(hasText(screen, 'Compare with the saved version'));
  assert.ok(!hasText(screen, 'Comparing…'), 'the answer came');
  const shown = JSON.stringify(screen.queryAll(n => n.tag === 'text' || n.tag === 'span').map(n => n.text ?? n.props.text ?? ''));
  assert.match(shown, /Their|opening/);
  const [theirsButton] = screen.queryAll(n => labelOf(n) === 'Use saved version' || (n.tag === 'button' && n.text === 'Use saved version')).slice(-1);
  screen.press(theirsButton ?? screen.getByText('Use saved version'));
  await settle();
  assert.ok(!hasText(screen, 'Compare with the saved version'));
  assert.equal(textOf(source, 'p1'), 'Their opening.');
  screen.press(byLabel(screen, 'Undo'));
  await settle();
  assert.deepEqual([textOf(source, 'p1'), textOf(source, 'p3')], ['First paragraph.', 'Third, mine.']);
});

test('a draft from before says it is back, and the saved version is one press away; one that breaks the rules can be copied, and discarding asks again', async () => {
  const { held, storage } = deviceStore();
  const open = extra => createJinshuSources(() => ({ storage, load: async () => ({ doc: lessonDoc(), version: 'v1' }), save: async () => ({ status: 'saved', version: 'v2' }), ...extra })).open('w3');
  const addLast = (source, words, n) => applyBatch(source, { batchId: `x${n}`, origin: you, base: source.getState().revision, ops: [{ op: 'insert', at: { end: 'doc' }, blocks: [paragraph(words, { id: `d${n}` }), image('https://a.example/x.png', { alt: 'x', id: `im${n}` })] }] });
  addLast(await open(), 'Only in the draft.', 1);
  await flush();
  assert.ok(held.has('jinshu:draft:w3'));
  const { screen, settle } = await mountLive(await open());
  assert.ok(hasText(screen, 'Your unsaved changes are back'));
  assert.ok(hasText(screen, 'Only in the draft.'));
  pressText(screen, 'Use saved version');
  await settle();
  await flush();
  await settle();
  assert.ok(!hasText(screen, 'Only in the draft.'));
  assert.ok(!hasText(screen, 'Your unsaved changes are back'));

  addLast(await open(), 'Kept words.', 2);
  await flush();
  const later = await mountLive(await open({ allowedSrcSchemes: ['lx'] }));
  assert.ok(hasText(later.screen, "An earlier draft couldn't be opened"));
  assert.ok(hasText(later.screen, 'Copy the text'));
  pressText(later.screen, 'Discard…');
  await later.settle();
  assert.ok(JSON.stringify([...held.values()]).includes('Kept words.'), 'one press deletes nothing');
  pressText(later.screen, 'Delete permanently');
  await later.settle();
  await flush();
  await later.settle();
  assert.ok(!hasText(later.screen, "An earlier draft couldn't be opened"));
  assert.ok(!JSON.stringify([...held.values()]).includes('Kept words.'));
});

test('what stands over the document comes one at a time, the most urgent first; a save conflict answers for the restored draft too', async () => {
  const { storage } = deviceStore();
  let version = 'v1';
  const [ours, theirs] = [lessonDoc(), createDocument({ title: 'Week 3', blocks: [paragraph('Stored since.', { id: 'p1' })] })];
  const open = () => createJinshuSources(() => ({ storage, load: async () => ({ doc: version === 'v1' ? ours : theirs, version }), save: async () => ({ status: 'saved', version: 'v3' }) })).open('w3');
  const change = (source, origin, id, find, replace) => applyBatch(source, { batchId: replace, origin, base: source.getState().revision, ops: [{ op: 'edit', id, find, replace }], mode: 'direct' });
  change(await open(), you, 'p1', 'First', 'Mine');
  await flush();
  version = 'v2';
  const source = await open();
  const page = await mountLive(source, handset);
  const { screen, settle } = page;
  const [QUESTION, CONFLICT, BATCH] = ['Your unsaved changes are back', 'A newer version is saved', 'Codex changed 1 block'];
  const says = () => [QUESTION, CONFLICT, LOST_STALE, BATCH].filter(text => hasText(screen, text));
  assert.deepEqual(says(), [CONFLICT]);

  change(source, { kind: 'agent', id: 'codex', label: 'Codex' }, 'p3', 'Third', 'Agent');
  await settle();
  assert.deepEqual([says(), hasText(screen, '1 of 2')], [[CONFLICT], true], 'less urgent, it waits');
  await stepTo(screen, settle, BATCH);
  assert.deepEqual(says(), [BATCH]);
  await typeIn(page, 'p2', 'Typed here.');
  change(source, { kind: 'app', id: 'sync' }, 'p2', 'Second', 'Their');
  await settle();
  screen.blur(paragraphField(screen));
  await settle();
  assert.deepEqual([says(), hasText(screen, 'Typed here.'), hasText(screen, '1 of 3')], [[LOST_STALE], true, true], 'more urgent, it comes at once');
  await stepTo(screen, settle, CONFLICT);
  pressText(screen, 'Overwrite with mine');
  await settle();
  await flush();
  await settle();
  await stepTo(screen, settle, LOST_STALE);
  assert.ok(hasText(screen, '1 of 2'), 'the question about the draft is answered with it');
});

test('typed text whose place someone changed: in a notice while the page is open, kept when it goes, and put in below by the next one', async () => {
  const { held, storage } = deviceStore();
  const source = createJinshuSource({ key: 'w3', defaultDoc: lessonDoc(), storage });
  let cut;
  // Cut once, and not back: the page is gone.
  const page = await mountLive({ ...source, serve: (params, channel) => { if (!cut) serveOn(source, params, channel); cut = () => channel.close(); } });
  await typeIn(page, 'p2', 'Mine, still typed.');
  applyBatch(source, { batchId: 'o', origin: you, base: source.getState().revision, ops: [{ op: 'edit', id: 'p2', find: 'Second', replace: 'Their' }] });
  await page.settle();
  page.screen.key(paragraphField(page.screen), 'Escape');
  await page.settle();
  assert.ok(hasText(page.screen, 'This changed while you were typing, so your text was not applied'));
  assert.ok(!hasText(page.screen, "Something you added isn't in the document"), 'said once');
  await flush();
  assert.match(JSON.stringify([...held.values()]), /Mine, still typed\./);
  cut();
  await flush();

  assert.equal(asideOf(source)?.kind, 'displaced-edit');
  const next = await mountLive(source);
  assert.ok(hasText(next.screen, "Something you added isn't in the document"));
  assert.ok(hasText(next.screen, 'Mine, still typed.'));
  pressText(next.screen, 'Insert below');
  await next.settle();
  await next.settle();
  assert.ok(!hasText(next.screen, "Something you added isn't in the document"));
  assert.deepEqual(source.getState().doc.blocks.slice(2, 4).map(b => plainText(b.runs)), ['Their paragraph.', 'Mine, still typed.']);
});

test('while an earlier draft cannot be read the editor says so; a copy that lacks the latest words says that, and the conflict stays', async () => {
  const theirs = createDocument({ blocks: [paragraph('Theirs.', { id: 'p1' })] });
  let copied;
  const source = await createJinshuSources(() => ({
    storage: { get: async () => { throw new Error('locked'); }, set: async () => {}, delete: async () => {} },
    load: async () => ({ doc: lessonDoc(), version: 'v1' }),
    save: async () => ({ status: 'conflict', remoteDoc: theirs, remoteVersion: 'v2' }),
    saveAs: () => new Promise(resolve => { copied = () => resolve({ status: 'saved' }); }),
  })).open('w3');
  const edit = (find, replace) => applyBatch(source, { batchId: replace, origin: you, base: source.getState().revision, ops: [{ op: 'edit', id: 'p2', find, replace }] });
  edit('Second', 'My');
  const { screen, settle } = await mountLive(source);
  await stepTo(screen, settle, "Couldn't check for earlier unsaved changes");
  await saved(source, settle);
  await settle();
  pressText(screen, 'Save as a copy');
  await settle();
  edit('My', 'My later');
  copied();
  await flush();
  await settle();
  assert.ok(hasText(screen, "The copy doesn't have what you just typed"));
  assert.ok(hasText(screen, 'Save as a copy'), 'still asked');
  assert.equal(textOf(source, 'p2'), 'My later paragraph.');
});

test('Undo works while the only change is in the open field, and Redo brings it back', async () => {
  const source = createJinshuSource({ key: 'w3', defaultDoc: lessonDoc() });
  const page = await mountLive(source);
  const { screen, settle } = page;
  assert.ok(isDisabled(byLabel(screen, 'Undo')));
  await typeIn(page, 'p2', 'Second, changed.');
  assert.ok(!isDisabled(byLabel(screen, 'Undo')));
  screen.press(byLabel(screen, 'Undo'));
  await settle();
  assert.equal(paragraphField(screen).props.inputValue, 'Second paragraph.', 'the open field shows it');
  assert.equal(textOf(source, 'p2'), 'Second paragraph.');
  screen.press(byLabel(screen, 'Redo'));
  await settle();
  assert.equal(textOf(source, 'p2'), 'Second, changed.');
});

test('a page that holds the document gets it whole: a command right after letters builds on them, whenever and as whatever copy the page gives it back', async () => {
  for (const format of ['json', 'markdown']) for (const [how, onChange] of [
    ['at once', 'next => doc.set(next)'],
    ['late, as copies', 'next => void actions.keep({ next }).then((kept: any) => doc.set(kept))'],
  ]) {
    const back = [];
    const screen = await renderPage(
      linked => `import { useLocal, useView } from '@lingxia/view';
import { JinshuEditor } from ${JSON.stringify(`${linked}/src/JinshuEditor/JinshuEditor`)};
import { createDocument, paragraph } from ${JSON.stringify(`${linked}/src/schema/index`)};
const first = createDocument({ blocks: [paragraph('one', { id: 'a' }), paragraph('two', { id: 'b' })] });
export function render() {
  const { actions } = useView<any>();
  const doc = useLocal<any>(first);
  return <page><JinshuEditor doc={doc.value} format="${format}" onChange={${onChange}} confirmLeave={false} /><text>{'doc:' + JSON.stringify(doc.value.blocks.map((b: any) => [b.type, b.runs.map((r: any) => r.text).join('')]))}</text></page>;
}
`,
      { env: desk, actions: { keep: ({ next }) => new Promise(resolve => back.push(() => resolve(JSON.parse(JSON.stringify(next))))) } },
    );
    await screen.settle();
    screen.press(openerOf(screen, 'a'));
    await screen.settle();
    screen.type(only(screen), 'one more');
    screen.key(only(screen), 'Mod+2');
    await screen.settle();
    // The first copy comes back while the second edit is under way.
    back.shift()?.();
    await screen.settle();
    screen.press(openerOf(screen, 'b'));
    await screen.settle();
    screen.type(only(screen), 'two too');
    screen.key(only(screen), 'Escape');
    await screen.settle();
    while (back.length > 0) {
      back.shift()();
      await screen.settle();
    }
    assert.ok(hasText(screen, 'doc:[["heading","one more"],["paragraph","two too"]]'), `${format}, ${how}: ${screen.queryAll(n => String(n.text ?? n.props.text ?? '').startsWith('doc:')).map(n => n.text ?? n.props.text)}`);
  }
});

test('a document the page holds has undo and redo, and Mod+S saves it with the open text', async () => {
  const screen = await renderPage(
    linked => `import { useLocal } from '@lingxia/view';
import { JinshuEditor } from ${JSON.stringify(`${linked}/src/JinshuEditor/JinshuEditor`)};
import { applyOps, createDocument, paragraph, plainText } from ${JSON.stringify(`${linked}/src/schema/index`)};
const first = createDocument({ blocks: [paragraph('One.', { id: 'p1' }), paragraph('Two.', { id: 'p2' })] });
export function render() {
  const doc = useLocal<any>(first);
  const saved = useLocal('');
  const words = () => doc.value.blocks.map((b: any) => plainText(b.runs)).join('|');
  return <page>
    <text>{'doc:' + words()}</text><text>{'saved:' + saved.value}</text>
    <JinshuEditor doc={doc.value} onChange={next => doc.set(next)} saveStatus="dirty" saveAction={() => saved.set(words())} confirmLeave={false} />
  </page>;
}
`,
    { env: desk },
  );
  const page = { screen, settle: () => screen.settle() };
  await page.settle();
  await typeIn(page, 'p1', 'One, changed.');
  screen.key(paragraphField(screen), 'Escape');
  await page.settle();
  await typeIn(page, 'p2', 'Two, changed.');
  screen.press(byLabel(screen, 'Undo'));
  await page.settle();
  assert.ok(hasText(screen, 'doc:One, changed.|Two.'));
  assert.equal(paragraphField(screen).props.inputValue, 'Two.');
  screen.press(byLabel(screen, 'Undo'));
  await page.settle();
  assert.ok(hasText(screen, 'doc:One.|Two.'));
  assert.ok(isDisabled(byLabel(screen, 'Undo')));
  screen.press(byLabel(screen, 'Redo'));
  await page.settle();
  assert.ok(hasText(screen, 'doc:One, changed.|Two.'));
  assert.equal(paragraphField(screen).props.inputValue, 'One, changed.', 'the caret goes to what came back');
  await typeIn(page, 'p2', 'Two, saved.');
  assert.ok(screen.command('Mod+S'));
  await page.settle();
  assert.ok(hasText(screen, 'doc:One, changed.|Two, saved.'));
  assert.ok(hasText(screen, 'saved:One, changed.|Two, saved.'));
});

test('Mod+S saves the text of the open field, and does nothing when all is saved', async () => {
  const saves = [];
  const source = createJinshuSource({ key: 'w3', defaultDoc: lessonDoc(), save: async ({ doc }) => { saves.push(plainText(findBlockById(doc, 'p2').runs)); return { status: 'saved', version: `v${saves.length}` }; } });
  const page = await mountLive(source);
  await typeIn(page, 'p2', 'Saved by key.');
  assert.ok(page.screen.command('Mod+S'));
  await page.settle();
  await flush();
  await page.settle();
  assert.deepEqual(saves, ['Saved by key.']);
  assert.ok(hasText(page.screen, 'Saved'));
  page.screen.command('Mod+S');
  await page.settle();
  assert.equal(saves.length, 1);
});

test('a title typed while someone else changes it goes in beside their words, or is handed back where they changed the same', async () => {
  for (const [typed, title] of [['My Week 3', 'My Week 4'], ['Week 5', 'Week 4']]) {
    const source = createJinshuSource({ key: 'w3', defaultDoc: lessonDoc() });
    const { screen } = await mountLive(source);
    screen.press(byLabel(screen, 'Edit document title'));
    await screen.settle();
    screen.type(byLabel(screen, 'Document title'), typed);
    applyBatch(source, { batchId: 'b1', origin: { kind: 'person', id: 'other' }, base: source.getState().revision, ops: [{ op: 'set-meta', title: 'Week 4' }] });
    await screen.advance(600);
    screen.key(byLabel(screen, 'Document title'), 'Escape');
    await screen.settle();
    assert.equal(source.getState().doc.title, title);
    assert.ok(hasText(screen, title));
    assert.equal(hasText(screen, LOST_STALE), title === 'Week 4');
  }
});

test('Escape in the title keeps what was typed there', async () => {
  const source = createJinshuSource({ key: 'w3', defaultDoc: lessonDoc() });
  const { screen, settle } = await mountLive(source);
  screen.press(byLabel(screen, 'Edit document title'));
  await settle();
  screen.type(byLabel(screen, 'Document title'), 'Week 4');
  screen.key(byLabel(screen, 'Document title'), 'Escape');
  await settle();
  assert.equal(source.getState().doc.title, 'Week 4');
  assert.ok(!hasLabel(screen, 'Document title'), 'and the field closes');
  screen.press(byLabel(screen, 'Edit document title'));
  await settle();
  screen.key(byLabel(screen, 'Document title'), 'ArrowDown');
  await settle();
  assert.equal(only(screen).props.inputValue, 'Week 3');
  assert.equal(source.getState().doc.title, 'Week 4');
});

test('a failed save: the app\'s words, that the changes are kept and tried again, never the raw error; a phone keeps Retry over the keyboard', async () => {
  const { storage } = deviceStore();
  let fails = true;
  const source = createJinshuSource({ key: 'w3', defaultDoc: lessonDoc(), storage, saveMode: 'auto', save: async () => { if (fails) throw Error('fetch failed: ENOTFOUND api.example'); return { status: 'saved', version: 'v2' }; } });
  const page = await mountLive(source, { sizeClass: 'compact', pointer: 'coarse', viewport: { width: 390, height: 800 } });
  const { screen, settle } = page;
  await typeIn(page, 'p2', 'Typed.');
  screen.key(paragraphField(screen), 'Escape');
  await settle();
  await saved(source, settle);
  await settle();
  for (const text of ["Couldn't save your changes", 'Your changes are on this device.', 'Retrying automatically…']) assert.ok(hasText(screen, text), text);
  assert.ok(!JSON.stringify(screen.queryAll(n => n.tag === 'text').map(n => n.text)).includes('ENOTFOUND'));
  screen.press(openerOf(screen, 'p3'));
  await settle();
  fails = false;
  screen.press(byLabel(screen, 'Retry save'));
  await settle();
  await flush();
  await settle();
  assert.ok(!hasText(screen, "Couldn't save your changes"));
  assert.equal(source.getState().saveStatus, 'saved');
});

test('a save that would remove lines nobody changed shows them, saves nothing, and goes on when the person says so', async () => {
  const { storage, held } = deviceStore();
  const link = '[Link](https://e.org "credit")';
  const saved = [];
  const open = () => createJinshuSources(() => ({ format: 'markdown', storage, load: async () => ({ text: `First.\n\n${link}\n`, version: 'v1' }), save: async ({ text }) => { saved.push(text); return { status: 'saved', version: 'v2' }; } })).open('w3');
  const first = await open();
  applyBatch(first, { batchId: 'b', origin: { kind: 'person', id: 'u' }, base: first.getState().revision, ops: [{ op: 'edit', id: first.getState().doc.blocks[0].id, find: 'First', replace: 'Second' }] });
  await flush();
  // As from a fault in the writing: each part of the file is said to stand where the other does.
  const [key, draft] = [...held].find(([, value]) => value.content?.file);
  const { file } = draft.content;
  const [a, b] = file.segments;
  held.set(key, { ...draft, content: { ...draft.content, file: { ...file, segments: [{ ...a, ids: b.ids }, { ...b, ids: a.ids }] } } });
  const { screen, settle } = await mountLive(await open());
  screen.press(byLabel(screen, 'Save'));
  await settle();
  await flush();
  await settle();
  assert.deepEqual([hasText(screen, "Saving would lose or change this text"), hasText(screen, link), saved], [true, true, []]);
  screen.press(byLabel(screen, 'Save without these lines'));
  await settle();
  await flush();
  await settle();
  assert.deepEqual([saved, hasText(screen, link)], [['Second.\n\n[Link](https://e.org)\n'], false]);
});

test('history: each step says when, goes to its place on a press, says why its undo changed nothing, and undoes it anyway', async () => {
  const source = createJinshuSource({ key: 'w3', defaultDoc: lessonDoc() });
  const page = await mountLive(source);
  const { screen, settle } = page;
  agentOf(source)([{ op: 'edit', id: 'p2', find: 'Second', replace: 'Agent' }], 'Clearer');
  applyBatch(source, { batchId: 'mine', origin: { kind: 'person', id: 'editor' }, base: source.getState().revision, ops: [{ op: 'edit', id: 'p2', find: 'Agent', replace: 'My' }] });
  await settle();
  screen.press(byLabel(screen, 'History'));
  await settle();
  const entry = byLabel(screen, 'Clearer, show in the document');
  screen.host.__lingxiaTakeReveals();
  screen.press(entry);
  await settle();
  assert.match(screen.host.__lingxiaTakeReveals(), /-r-p2/);
  const undos = screen.queryAll(n => n.tag === 'button' && labelOf(n) === 'Undo');
  screen.press(undos[undos.length - 1]);
  await settle();
  assert.equal(textOf(source, 'p2'), 'My paragraph.');
  assert.ok(hasText(screen, 'Not undone: you edited this since'));
  screen.press(screen.queryAll(n => n.tag === 'button' && labelOf(n) === 'Undo anyway').at(-1));
  await settle();
  assert.equal(textOf(source, 'p2'), 'Second paragraph.');
});

test('undo of words someone wrote over since asks first: anyway, redo brings both back; left alone, Undo and Redo do not ask again', async () => {
  const source = createJinshuSource({ key: 'w3', defaultDoc: lessonDoc() });
  const { screen, settle } = await mountLive(source);
  const press = async (label, at = -1) => {
    screen.press(screen.queryAll(n => n.tag === 'button' && labelOf(n) === label).at(at));
    await settle();
  };
  const isOff = label => screen.queryAll(n => n.tag === 'button' && labelOf(n) === label).at(-1).props.enabled === 0;
  const write = (batchId, origin, id, find, replace) => applyBatch(source, { batchId, origin, base: source.getState().revision, ops: [{ op: 'edit', id, find, replace }], mode: 'direct' });
  const [me, agent] = [{ kind: 'person', id: 'editor' }, { kind: 'agent', id: 'codex', label: 'Codex' }];
  const before = textOf(source, 'p3');
  write('first', me, 'p3', before, 'Mine.');
  write('mine', me, 'p2', 'Second', 'My own');
  write('over', agent, 'p2', 'own', 'very own');
  await settle();
  await press('Dismiss');

  await press('Undo');
  assert.equal(textOf(source, 'p2'), 'My very own paragraph.');
  assert.ok(hasText(screen, 'Not undone: Codex edited this since'));
  await press('Undo anyway');
  assert.equal(textOf(source, 'p2'), 'Second paragraph.');
  assert.ok(!hasText(screen, 'Not undone: Codex edited this since'));
  await press('Redo');
  assert.equal(textOf(source, 'p2'), 'My very own paragraph.');

  await press('Undo');
  await press('Dismiss');
  assert.equal(isOff('Undo'), false);
  await press('Undo');
  assert.deepEqual([textOf(source, 'p2'), textOf(source, 'p3')], ['My very own paragraph.', before]);
  assert.equal(isOff('Undo'), true);

  write('over it', { kind: 'app', id: 'sync' }, 'p3', before, 'Theirs.');
  await settle();
  await press('Redo');
  assert.equal(textOf(source, 'p3'), 'Theirs.');
  await press('Dismiss');
  assert.equal(isOff('Redo'), true);
});

test('the bar of an agent change under the words of the person offers to undo it anyway', async () => {
  const source = createJinshuSource({ key: 'w3', defaultDoc: lessonDoc() });
  const { screen, settle } = await mountLive(source);
  agentOf(source)([{ op: 'edit', id: 'p2', find: 'Second', replace: 'Agent' }, { op: 'edit', id: 'p3', find: textOf(source, 'p3'), replace: 'Agent too.' }]);
  const was = textOf(source, 'p3');
  applyBatch(source, { batchId: 'mine', origin: { kind: 'person', id: 'editor' }, base: source.getState().revision, ops: [{ op: 'edit', id: 'p2', find: 'Agent', replace: 'My' }, { op: 'edit', id: 'p3', find: 'too.', replace: 'too. And I.' }] });
  await settle();
  screen.press(byLabel(screen, 'Undo this change'));
  await settle();
  assert.deepEqual([textOf(source, 'p2'), textOf(source, 'p3')], ['My paragraph.', `${was} And I.`]);
  assert.ok(hasText(screen, 'Not undone: you edited this since'));
  assert.ok(hasText(screen, 'View'));
  assert.ok(!hasText(screen, 'Undo this change'), 'no button that can do nothing');
  screen.press(byLabel(screen, 'Undo anyway'));
  await settle();
  assert.equal(textOf(source, 'p2'), 'Second paragraph.');
  assert.ok(!screen.queryAll(n => n.tag === 'button').some(n => labelOf(n) === 'Undo anyway'));
  screen.press(byLabel(screen, 'Redo'));
  await settle();
  assert.deepEqual([textOf(source, 'p2'), textOf(source, 'p3')], ['My paragraph.', `${was} And I.`]);
});

test('a paste over 64 KiB reaches Logic whole, as one step', async () => {
  const source = createJinshuSource({ key: 'w3', defaultDoc: lessonDoc() });
  const page = await mountLive(source);
  const { screen, settle } = page;
  screen.press(openerOf(screen, 'p3'));
  await settle();
  const text = Array.from({ length: 40 }, (_, i) => `${i} ${'plain words '.repeat(170)}`.trim()).join('\n\n');
  screen.paste(paragraphField(screen), { text, selection: { start: 6, end: 6 } });
  await settle();
  assert.ok(JSON.stringify(source.getState().doc).length > 80_000);
  assert.ok(source.getState().doc.blocks.length >= 40 + 3);
  assert.equal(source.getState().history.length, 1);
  source.undo();
  await settle();
  assert.equal(source.getState().doc.blocks.length, 4);
});

test('an edit that cannot be sent: the page goes back, the typed text stays in a notice, and nothing says "Saved"', async () => {
  const source = createJinshuSource({ key: 'w3', defaultDoc: lessonDoc(), save: async () => ({ status: 'saved', version: 'v2' }) });
  let close;
  const page = await mountLive({ ...source, serve: (params, channel) => { close = () => channel.close(); return serveOn(source, params, channel); } });
  const { screen, settle } = page;
  assert.ok(hasText(screen, 'Saved'));
  await typeIn(page, 'p2', 'Never arrived.');
  close();
  await settle();
  screen.key(paragraphField(screen), 'Escape');
  await settle();
  assert.ok(hasText(screen, 'Never arrived.'), 'in the notice');
  assert.ok(hasText(screen, 'Your text could not be applied'));
  assert.ok(hasText(screen, 'Second paragraph.'), 'the page shows what Logic has');
  assert.ok(!hasText(screen, 'Saved'));
  assert.ok(hasLabel(screen, 'Save'), 'it is not saved');
});

/** The editor on a source whose channel `cut` closes, so what is typed from then on cannot be sent. */
async function mountCut(doc) {
  const source = createJinshuSource({ key: 'w3', defaultDoc: doc });
  let cut;
  const page = await mountLive({ ...source, serve: (params, channel) => { cut = () => channel.close(); return serveOn(source, params, channel); } });
  return { ...page, cut: async () => { cut(); await page.settle(); } };
}

test('turning a block whose typed text cannot be sent leaves the field open with the text in it', async () => {
  const page = await mountCut(lessonDoc());
  const { screen, settle } = page;
  await typeIn(page, 'p2', 'Still here.');
  await page.cut();
  screen.press(screen.getByTestId('w3-turn-into'));
  await settle();
  pressText(screen, 'Heading 2');
  await settle();
  assert.equal(paragraphField(screen).props.inputValue, 'Still here.', 'open, and still a paragraph');
});

test('code whose text cannot be sent: leaving the block hands the typed code back', async () => {
  const page = await mountCut(createDocument({ blocks: [codeBlock('const a = 1;', { language: 'ts', id: 'c' }), paragraph('After.', { id: 'p' })] }));
  const { screen, settle } = page;
  screen.press(byLabel(screen, 'Edit code'));
  await settle();
  screen.type(byLabel(screen, 'Code'), 'const a = 2;');
  await settle();
  await page.cut();
  screen.press(openerOf(screen, 'p'));
  await settle();
  assert.ok(hasText(screen, 'const a = 2;'), 'in the notice');
  assert.ok(hasText(screen, 'Copy the text'));
});

const sourceSections = screen => screen.queryAll(n => n.tag === 'textarea' && /^Markdown text/.test(labelOf(n) ?? ''));

test('source mode: a document of any length opens, in parts that read on as one text; Backspace at the start of a part joins it to the one before', async () => {
  const blocks = Array.from({ length: 360 }, (_, i) => paragraph(`Paragraph ${i}. ${'A limit describes where a function heads. '.repeat(4)}`.trim(), { id: `p${i}` }));
  const source = createJinshuSource({ key: 'w3', defaultDoc: createDocument({ blocks }) });
  const { screen, settle } = await mountLive(source, desk, `${SOURCE_TOOL} scrollable`);
  screen.press(byLabel(screen, 'Edit as Markdown'));
  await settle();
  const parts = sourceSections(screen);
  assert.ok(parts.length > 1, 'over one field');
  assert.ok(parts.every(part => Buffer.byteLength(part.props.inputValue) < 64 * 1024));
  screen.type(parts[0], parts[0].props.inputValue.replace('Paragraph 0.', 'Paragraph nought.'));
  const [first, second] = sourceSections(screen);
  screen.key(second, 'Backspace', { selection: { start: 0, end: 0 } });
  assert.ok(sourceSections(screen)[0].props.inputValue.startsWith(first.props.inputValue), 'its first line went up');
  screen.press(byLabel(screen, 'Back to blocks'));
  await settle();
  const now = source.getState();
  assert.ok(plainText(now.doc.blocks[0].runs).startsWith('Paragraph nought.'));
  assert.ok(Math.abs(now.doc.blocks.length - 360) <= 1);
  assert.equal(plainText(now.doc.blocks.at(-1).runs), plainText(blocks.at(-1).runs));
  assert.equal(now.history.length, 1);
});

test('source mode: a join never makes a part longer than a field holds, and the caret stands where the two met', async () => {
  const doc = createDocument({ blocks: ['a', 'b', 'c', 'd', 'e', 'f'].map(letter => paragraph(letter.repeat(11_900), { id: letter })) });
  const { screen, settle } = await mountLive(createJinshuSource({ key: 'w3', format: 'markdown', defaultDoc: doc }), desk, `${SOURCE_TOOL} scrollable`);
  screen.press(byLabel(screen, 'Edit as Markdown'));
  await settle();
  const back = async index => {
    screen.key(sourceSections(screen)[index], 'Backspace', { selection: { start: 0, end: 0 } });
    await settle();
  };
  // Few enough to be built whole.
  for (const index of [5, 4, 3, 2]) {
    screen.type(sourceSections(screen)[index], '');
    await back(index);
  }
  screen.type(sourceSections(screen)[0], 'x'.repeat(58_000));
  await settle();
  await back(1);
  screen.advance(100);
  await settle();
  const parts = sourceSections(screen).map(part => part.props.inputValue);
  assert.ok(parts.every(part => Buffer.byteLength(part) < 64 * 1024), `${parts.map(part => part.length)}`);
  assert.ok(parts.join('').startsWith(`${'x'.repeat(58_000)}${'b'.repeat(11_900)}`), JSON.stringify(parts.map(part => [part.length, part.slice(0, 3), part.slice(-3)])));
  assert.match(beforeCaret(screen), /^x+$/);
  assert.equal(sourceSections(screen).find(part => part.props.selectionRequest).props.inputValue[beforeCaret(screen).length], 'b');
});

test('source mode: Mod+S puts the text in and stays; leaving the page with text typed asks, and an edit that cannot be sent keeps it', async () => {
  let saved = 0;
  const source = createJinshuSource({ key: 'w3', defaultDoc: lessonDoc(), save: async () => { saved += 1; return { status: 'saved', version: `v${saved}` }; } });
  let cut;
  const page = await mountLive({ ...source, serve: (params, channel) => { cut = () => channel.close(); return serveOn(source, params, channel); } }, desk, `${SOURCE_TOOL} confirmLeave`);
  const { screen, settle } = page;
  screen.press(byLabel(screen, 'Edit as Markdown'));
  await settle();
  const type = async (from, to) => {
    const [field] = sourceSections(screen);
    screen.type(field, field.props.inputValue.replace(from, to));
    await settle();
  };
  await type('Second paragraph.', 'Second, changed.');
  assert.ok(hasText(screen, 'Save'), 'there is something to save');
  screen.command('Mod+S');
  await settle();
  assert.equal(textOf(source, 'p2'), 'Second, changed.');
  assert.equal(saved, 1);
  assert.equal(sourceSections(screen).length, 1, 'still in source mode');
  await type('Second, changed.', 'Second, again.');
  screen.command('Mod+S');
  await settle();
  assert.equal(textOf(source, 'p2'), 'Second, again.', 'measured against what the save put in');
  await type('Second, again.', 'Never sent.');
  cut();
  await settle();
  screen.press(byLabel(screen, 'Back to blocks'));
  await settle();
  assert.ok(sourceSections(screen)[0].props.inputValue.includes('Never sent.'));
});

/** A person in the Markdown source of a short document, who types at its end and presses what the bar offers. */
const writer = page => {
  const { screen, settle } = page;
  const field = () => sourceSections(screen)[0];
  return {
    text: () => field().props.inputValue.trimEnd(),
    before: () => field().props.inputValue.slice(0, selected(field())[1]).trimEnd(),
    /** A key at a time, then a pause. */
    async write(words) {
      for (const char of words) screen.type(field(), `${field().props.inputValue.slice(0, -1)}${char}\n`);
      await screen.advance(1100);
      await settle();
    },
    can: label => !isDisabled(byLabel(screen, label)),
    async press(...labels) {
      for (const label of labels) {
        screen.press(byLabel(screen, label));
        await settle();
      }
    },
  };
};

test('source mode: Undo and Redo step through what was typed, then on through the document, the text and the caret with them', async () => {
  for (const env of [desk, handset]) {
    const source = createJinshuSource({ key: 'w3', defaultDoc: createDocument({ blocks: [paragraph('last', { id: 'p1' })] }) });
    const page = await mountLive(source, env, SOURCE_TOOL);
    await typeIn(page, 'p1', 'last word');
    const { text, before, write, can, press } = writer(page);
    // With the keyboard up the bar has no way into the source.
    const open = async () => {
      if (hasText(page.screen, 'Done')) pressText(page.screen, 'Done');
      await page.settle();
      await press('Edit as Markdown');
    };
    await open();
    await write('\n\nfirst');
    await write(' second');
    const all = 'last word\n\nfirst second';
    assert.equal(text(), all);
    // Each step back, and what the document says once it is the document's own.
    const steps = ['last word\n\nfirst', 'last word', 'last'];
    for (const step of steps) {
      await press('Undo');
      assert.equal(text(), step);
      assert.equal(before(), step, 'the caret is at what changed');
    }
    assert.equal(textOf(source, 'p1'), 'last');
    assert.ok(!can('Undo'));
    for (const step of [...steps].reverse().slice(1).concat(all)) {
      await press('Redo');
      assert.equal(text(), step);
      assert.equal(before(), step);
    }
    assert.ok(!can('Redo'));
    await press('Undo', 'Back to blocks');
    assert.deepEqual(textsOf(source), ['last word', 'first'], 'what the text said');
    assert.equal(sourceSections(page.screen).length, 0, 'nothing kept it out');
    await press('Undo');
    assert.deepEqual(textsOf(source), ['last word']);
    await press('Redo');
    await open();
    assert.equal(text(), 'last word\n\nfirst');
    await press('Undo');
    assert.equal(text(), 'last word', 'the step of an earlier visit');
  }
});

test('a table row or column chosen by its handle has the tools that fit where it stands, and each does what it says', async () => {
  const open = async handle => {
    const page = await liveDoc([table(['A', 'B', 'C'], [['1', '2', '3'], ['4', '5', '6']], { id: 't' })]);
    page.screen.press(byLabel(page.screen, handle));
    await page.settle();
    return { ...page, rows: () => page.source.getState().doc.blocks[0].rows.map(row => row.cells.map(cell => plainText(cell.runs)).join('|')) };
  };
  const [head, one, two] = ['A|B|C', '1|2|3', '4|5|6'];
  const tools = ['Insert above', 'Insert below', 'Move up', 'Move down', 'Delete row', 'Insert left', 'Insert right', 'Move left', 'Move right', 'Delete column'];
  for (const [handle, does] of [
    ['Select the header row', { 'Insert below': [head, '||', one, two] }],
    ['Select row 1', { 'Insert above': [head, '||', one, two], 'Insert below': [head, one, '||', two], 'Move down': [head, two, one], 'Delete row': [head, two] }],
    ['Select row 2', { 'Insert above': [head, one, '||', two], 'Insert below': [head, one, two, '||'], 'Move up': [head, two, one], 'Delete row': [head, one] }],
    ['Select column 1', { 'Insert left': ['Column 4|A|B|C', '|1|2|3', '|4|5|6'], 'Insert right': ['A|Column 4|B|C', '1||2|3', '4||5|6'], 'Move right': ['B|A|C', '2|1|3', '5|4|6'], 'Delete column': ['B|C', '2|3', '5|6'] }],
    ['Select column 3', { 'Insert left': ['A|B|Column 4|C', '1|2||3', '4|5||6'], 'Insert right': ['A|B|C|Column 4', '1|2|3|', '4|5|6|'], 'Move left': ['A|C|B', '1|3|2', '4|6|5'], 'Delete column': ['A|B', '1|2', '4|5'] }],
  ]) {
    const { screen } = await open(handle);
    assert.deepEqual(tools.filter(tool => hasText(screen, tool) || hasLabel(screen, tool)), tools.filter(tool => tool in does), handle);
    for (const [tool, after] of Object.entries(does)) {
      const { screen, settle, rows } = await open(handle);
      pressText(screen, tool);
      await settle();
      assert.deepEqual(rows(), after, `${handle}: ${tool}`);
    }
  }
});

test('source mode: what is typed in another place is a step of its own, however soon after', async () => {
  const page = await mountLive(createJinshuSource({ key: 'w3', defaultDoc: createDocument({ blocks: [paragraph('one two', { id: 'p1' })] }) }), desk, SOURCE_TOOL);
  const { text, press } = writer(page);
  await press('Edit as Markdown');
  for (const words of ['one two!', 'one two!!', 'A one two!!']) page.screen.type(sourceSections(page.screen)[0], `${words}\n`);
  await page.settle();
  await press('Undo');
  assert.equal(text(), 'one two!!');
  await press('Undo');
  assert.equal(text(), 'one two');
});

test('source mode: what is saved is what the text says after an Undo or Redo, and taking a saved text back leaves no step that brings it again', async () => {
  for (const holder of ['source', 'page']) {
    let saved;
    const first = createDocument({ blocks: [paragraph('last', { id: 'p1' })] });
    const source = createJinshuSource({ key: 'w3', defaultDoc: first, save: async ({ doc }) => { saved = doc.blocks.map(block => plainText(block.runs)); return { status: 'saved', version: 'v2' }; } });
    const own = holder === 'page' && await renderPage(linked => `import { useLocal } from '@lingxia/view';
import { JinshuEditor } from ${JSON.stringify(`${linked}/src/JinshuEditor/JinshuEditor`)};
import { applyOps, plainText } from ${JSON.stringify(`${linked}/src/schema/index`)};
export function render() {
  const doc = useLocal<any>(${JSON.stringify(first)});
  const saved = useLocal('');
  const words = () => doc.value.blocks.map((b: any) => plainText(b.runs)).join('|');
  return <page><text data-testid="saved">{saved.value}</text><text data-testid="doc">{words()}</text>
    <JinshuEditor doc={doc.value} onChange={next => doc.set(next)} ${SOURCE_TOOL} saveAction={() => saved.set(words())} confirmLeave={false} />
  </page>;
}
`, { env: desk });
    const page = own ? { screen: own, settle: () => own.settle() } : await mountLive(source, desk, SOURCE_TOOL);
    await page.settle();
    const said = id => { const at = own.getByTestId(id); return (at.text ?? at.children.map(n => n.text).join('')).split('|'); };
    await typeIn(page, 'p1', 'last word');
    const { text, write, press } = writer(page);
    const saves = async (...words) => {
      page.screen.command('Mod+S');
      await page.settle();
      await flush();
      await page.settle();
      assert.deepEqual(own ? said('saved') : saved, words, holder);
      assert.equal(text(), words.join('\n\n'), holder);
    };
    await press('Edit as Markdown');
    await write('\n\nfirst');
    await saves('last word', 'first');
    await write(' second');
    await saves('last word', 'first second');
    await press('Undo');
    await saves('last word', 'first');
    await press('Redo');
    await saves('last word', 'first second');
    await press('Undo', 'Undo');
    await saves('last word');
    await press('Back to blocks', 'Undo');
    assert.deepEqual(own ? said('doc') : textsOf(source), ['last'], `${holder}: the step before the source was opened`);
  }
});

test('source mode of a long document: Undo and Redo go to the part that changed, one far off included', async () => {
  const blocks = Array.from({ length: 360 }, (_, i) => paragraph(`Paragraph ${i}. ${'A limit describes where a function heads. '.repeat(4)}`.trim(), { id: `p${i}` }));
  const source = createJinshuSource({ key: 'w3', defaultDoc: createDocument({ blocks }) });
  const page = await mountLive(source, desk, SOURCE_TOOL);
  const { screen, settle } = page;
  const { press } = writer(page);
  // A step of the document, in its last block, for Undo to reach past what is typed.
  applyBatch(source, { batchId: 'mine', origin: { kind: 'person', id: 'person' }, base: source.getState().revision, ops: [{ op: 'edit', id: 'p359', find: 'Paragraph 359.', replace: 'The end.' }] });
  await settle();
  await press('Edit as Markdown');
  const parts = () => sourceSections(screen);
  const at = index => parts()[index].props.inputValue.slice(0, selected(parts()[index])[1]);
  screen.type(parts()[0], parts()[0].props.inputValue.replace('Paragraph 0.', 'Paragraph nought.'));
  screen.type(parts()[1], `Second part. ${parts()[1].props.inputValue}`);
  await settle();
  const step = async label => { await press(label); await screen.advance(1); await settle(); };
  await step('Undo');
  assert.ok(!parts()[1].props.inputValue.includes('Second part.'));
  assert.ok(parts()[0].props.inputValue.includes('nought'), 'a step of its own');
  await step('Undo');
  assert.equal(at(0), 'Paragraph 0');
  await step('Undo');
  assert.ok(at(-1 + parts().length).endsWith('Paragraph 359'));
  for (let i = 0; i < 3; i++) await step('Redo');
  assert.equal(at(1), 'Second part. ');
  await press('Back to blocks');
  assert.ok(textOf(source, 'p0').startsWith('Paragraph nought.'));
  assert.ok(textOf(source, 'p359').startsWith('The end.'));
});

test('source mode: after an Undo of the document the text has what others changed too, and only what is typed since goes in', async () => {
  const source = createJinshuSource({ key: 'w3', defaultDoc: lessonDoc() });
  const page = await mountLive(source, desk, SOURCE_TOOL);
  await typeIn(page, 'p1', 'First, mine.');
  const { text, write, press } = writer(page);
  await press('Edit as Markdown');
  agentApply(source, [{ op: 'edit', id: 'p2', find: 'Second', replace: 'Agent' }]);
  await page.settle();
  await press('Undo');
  assert.match(text(), /First paragraph\.[^]*Agent paragraph\./);
  await write(' More.');
  await press('Back to blocks');
  assert.deepEqual(textsOf(source), ['Week 3', 'First paragraph.', 'Agent paragraph.', 'Third. More.']);
});

test('source mode: text the document cannot take stays when Undo goes past what was typed', async () => {
  const { source, screen, settle } = await adriftSource();
  const { text, press } = writer({ screen, settle });
  assert.match(text(), /Mine\./);
  await press('Undo');
  assert.match(text(), /Second paragraph\./, 'what was typed is taken back');
  await press('Redo');
  assert.match(text(), /Mine\./);
  await press('Back to blocks');
  assert.match(text(), /Mine\./, 'kept, with the question');
  assert.equal(textOf(source, 'p2'), 'Their paragraph.');
});

/** `source`, with what its pages send noted and a way to cut the last one off without a word. */
const watched = source => {
  const sent = [];
  let cut;
  const serve = (params, channel) => {
    let isCut = false;
    const { promise: closed, resolve } = Promise.withResolvers();
    void channel.closed.then(resolve);
    const own = { ...channel, closed, send: m => channel.send(m), onData: fn => channel.onData(m => { if (isCut) return; sent.push(m); fn(m); }) };
    cut = async () => { isCut = true; resolve(); await closed; };
    return serveOn(source, params, own);
  };
  return { sent, cut: () => cut(), source: { ...source, serve } };
};

test('source mode of a long document: a key sends the part typed in, leaving sends no more than that, and no page ever holds or reads it whole', async () => {
  const blocks = Array.from({ length: 1200 }, (_, i) => paragraph(`Paragraph ${i}. ${'A limit describes where a function heads. '.repeat(4)}`.trim(), { id: `p${i}` }));
  const source = createJinshuSource({ key: 'w3', defaultDoc: createDocument({ blocks }) });
  const watch = watched(source);
  const { screen, settle } = await mountLive(watch.source, desk, `${SOURCE_TOOL} scrollable`);
  screen.press(byLabel(screen, 'Edit as Markdown'));
  await settle();
  const [part] = sourceSections(screen);
  watch.sent.length = 0;
  screen.type(part, part.props.inputValue.replace('Paragraph 0.', 'Paragraph nought.'));
  await settle();
  screen.press(byLabel(screen, 'Back to blocks'));
  await settle();
  const said = watch.sent.filter(m => m.t === 'source');
  assert.deepEqual(said.map(m => m.action), ['write', 'apply', 'close']);
  assert.equal(said[0].sections.length, 1);
  assert.ok(JSON.stringify(watch.sent).length < 30_000, `${JSON.stringify(watch.sent).length} characters for one key`);
  assert.ok(textOf(source, 'p0').startsWith('Paragraph nought.'));
  assert.ok(!hasLabel(screen, 'Edit as Markdown') || sourceSections(screen).length === 0, 'back to blocks');
});

test('source mode: text that would lose something waits for the next editor when the page is cut off', async () => {
  const source = createJinshuSource({ key: 'w3', defaultDoc: lessonDoc() });
  const watch = watched(source);
  const { screen, settle } = await mountLive(watch.source, desk, SOURCE_TOOL);
  screen.press(byLabel(screen, 'Edit as Markdown'));
  await settle();
  const [field] = sourceSections(screen);
  applyBatch(source, { batchId: 'x', origin: you, base: source.getState().revision, ops: [{ op: 'edit', id: 'p2', find: 'Second', replace: 'Their' }] });
  screen.type(field, field.props.inputValue.replace('Second paragraph.', 'Mine, half typed.'));
  screen.blur(sourceSections(screen)[0]);
  await settle();
  await watch.cut();
  const next = await mountLive(source, desk, SOURCE_TOOL);
  assert.ok(sourceSections(next.screen)[0]?.props.inputValue.includes('Mine, half typed.'), 'shown as it was left');
  assert.ok(hasText(next.screen, 'These blocks changed while you were editing. Your Markdown is still here; applying it may replace the newer edits.'));
  pressText(next.screen, 'Apply anyway');
  await next.settle();
  assert.equal(textOf(source, 'p2'), 'Mine, half typed.');
  assert.equal(sourceSections(next.screen).length, 0);
});

test('what is typed in an open field is kept when the page is cut off, and what was typed and taken back is not', async () => {
  for (const isSource of [false, true]) for (const [what, keys, expected, steps] of [
    ['at the first letter', [['Second, half', 0]], 'Second, half', 1],
    ['half a second after another', [['Second, half', 100], ['Second, half ty', 500]], 'Second, half ty', 1],
    // In a field the rest ends a step, which goes into the document as the next begins.
    ['at the first letter after a rest', [['Second, half', 2000], ['Second, half ty', 0]], 'Second, half ty', 2],
    ['taken back', [['Second, half', 100], ['Second paragraph.', 500]], 'Second paragraph.', 0],
  ]) {
    const source = createJinshuSource({ key: 'w3', defaultDoc: lessonDoc() });
    const watch = watched(source);
    const { screen, settle } = await mountLive(watch.source, desk, isSource ? SOURCE_TOOL : undefined);
    screen.press(isSource ? byLabel(screen, 'Edit as Markdown') : openerOf(screen, 'p2'));
    await settle();
    const first = isSource ? sourceSections(screen)[0].props.inputValue : 'Second paragraph.';
    for (const [text, pause] of keys) {
      screen.type(isSource ? sourceSections(screen)[0] : paragraphField(screen), first.replace('Second paragraph.', text));
      if (pause > 0) await screen.advance(pause);
      await settle();
    }
    assert.equal(textOf(source, 'p2'), steps > 1 && !isSource ? 'Second, half' : 'Second paragraph.', 'not in the document while it is typed');
    await watch.cut();
    const name = `${what}, ${isSource ? 'in Markdown mode' : 'in a field'}`;
    assert.equal(textOf(source, 'p2'), expected, name);
    assert.equal(source.getState().history.length, isSource ? Math.min(steps, 1) : steps, name);
  }
});

test('a save stopped by text another window cannot hand over can go on without it, also over a conflict', async () => {
  for (const [stopped, title, isConflict, ask] of [
    ['a save', 'Not saved', false, screen => pressText(screen, 'Save')],
    ['a copy', 'No copy was saved', false, screen => pressText(screen, 'Save as…')],
    ['the answer to a conflict', 'Not saved', true, screen => pressText(screen, 'Overwrite with mine')],
  ]) {
    const written = [];
    const write = doc => (written.push(plainText(doc.blocks[1].runs)), { status: 'saved', version: 'v9' });
    const source = createJinshuSource({
      key: 'w3',
      defaultDoc: lessonDoc(),
      ...(stopped === 'a copy' ? {} : { save: async ({ doc, baseVersion }) => (isConflict && baseVersion !== 'v5' ? { status: 'conflict', remoteVersion: 'v5', remoteDoc: lessonDoc() } : write(doc)) }),
      saveAs: async ({ doc }) => write(doc),
    });
    applyBatch(source, { batchId: 'mine', origin: { kind: 'person', id: 'editor' }, base: source.getState().revision, ops: [{ op: 'edit', id: 'p1', find: 'First', replace: 'My' }] });
    if (isConflict) await source.save();
    const other = fakeChannel();
    const { send } = other;
    other.send = msg => (send(msg), msg.t === 'flush' && other.emit({ t: 'flushed', ask: msg.ask, isHeld: true }));
    serveOn(source, { doc: 'w3', role: 'editor' }, other);
    other.emit({ t: 'typing' });
    const { screen, settle } = await mountLive(source);
    ask(screen);
    await settle();
    assert.ok(hasText(screen, title), stopped);
    assert.deepEqual(written, [], stopped);
    pressText(screen, stopped === 'a copy' ? 'Save copy without that text' : isConflict ? 'Overwrite without that text' : 'Save without that text');
    await settle();
    assert.deepEqual([written.length, hasText(screen, title)], [1, false], stopped);
  }
});

test('an editor that closes puts in what was typed on it, and not Markdown an earlier run left, which waits for the next', async () => {
  const { storage } = deviceStore();
  const open = async () => {
    const source = createJinshuSource({ key: 'w3', load: async () => ({ doc: lessonDoc(), version: 'v1' }), storage });
    await loadFirst(source);
    return source;
  };
  const left = await open();
  const watch = watched(left);
  const first = await mountLive(watch.source, desk, SOURCE_TOOL);
  first.screen.press(byLabel(first.screen, 'Edit as Markdown'));
  await first.settle();
  const [field] = sourceSections(first.screen);
  first.screen.type(field, field.props.inputValue.replace('Second paragraph.', 'Half typed.'));
  await first.settle();
  await watch.cut();
  await new Promise(resolve => setTimeout(resolve, 50));
  const source = await open();
  const next = await mountClosing(source);
  assert.ok(sourceSections(next)[0]?.props.inputValue.includes('Half typed.'));
  next.press(byLabel(next, 'Close editor'));
  await next.settle();
  await flush();
  assert.equal(textOf(source, 'p2'), 'Second paragraph.');
  const again = await mountLive(source, desk, SOURCE_TOOL);
  assert.ok(sourceSections(again.screen)[0]?.props.inputValue.includes('Half typed.'));
});

test('an agent\'s stream is drawn where it will land, and finished blocks are not drawn again as more arrive', async () => {
  const source = createJinshuSource({ key: 'w3', defaultDoc: lessonDoc() });
  const { screen, settle } = await mountLive(source);
  const writer = agentAs(source, { kind: 'agent', id: 'helper', label: 'Kimi' });
  writer.read();
  const stream = writer.stream({ at: { after: 'p1' }, mode: 'direct' });
  const wait = async () => { await new Promise(resolve => setTimeout(resolve, 150)); await settle(); };
  for (let i = 0; i < 12; i++) stream.push(`<p>Line ${i}.</p>`);
  await wait();
  const order = ['First paragraph.', 'Line 0.', 'Line 11.', 'Second paragraph.'].map(text => screen.nodes.findIndex(n => (n.text ?? n.props.text) === text));
  assert.ok(order.every(at => at >= 0), String(order));
  assert.deepEqual([...order].sort((a, b) => a - b), order, 'between the block it follows and the next');
  stream.push('<p>Line 12.</p>');
  await wait();
  assert.ok(hasText(screen, 'Line 12.'));
  assert.ok(screen.lastRender().components < 8, `${screen.lastRender().components} components for one more block`);
});

const pickBar = screen => screen.queryAll(n => n.testId === 'w3-pick-bar')[0];
const pickField = screen => screen.queryAll(n => n.tag === 'textarea' && /selected$/.test(labelOf(n) ?? ''))[0];
const gapField = screen => screen.queryAll(n => n.tag === 'textarea' && labelOf(n) === 'Between blocks')[0];
const copyPicked = screen => {
  const before = screen.clipboard.length;
  assert.ok(screen.copy(pickField(screen)).prevented);
  assert.equal(screen.clipboard.length, before + 1);
  return screen.clipboard.at(-1);
};
const heldText = screen => copyPicked(screen).text;
const reach = (screen, to) => to === 'all' ? screen.selectAll(pickField(screen)) : screen.key(pickField(screen), to < 0 ? 'Shift+ArrowUp' : 'Shift+ArrowDown');
const removeHeld = (screen, field = pickField(screen)) => screen.key(field, 'Backspace');
const textsOf = source => source.getState().doc.blocks.map(block => plainText(block.runs ?? []));

test('several blocks by keyboard: Escape selects the block, Shift with an arrow takes in the next, and they move, duplicate, copy and go as one step each', async () => {
  const source = createJinshuSource({ key: 'w3', defaultDoc: lessonDoc() });
  const { screen, settle } = await mountLive(source);
  screen.press(openerOf(screen, 'p1'));
  await settle();
  screen.key(byLabel(screen, 'Edit paragraph'), 'Escape');
  await settle();
  assert.ok(hasText(screen, '1 block selected'));
  assert.equal(heldText(screen), 'First paragraph.', 'what the clipboard takes');
  const shift = async to => {
    reach(screen, to);
    await settle();
  };
  await shift(1);
  assert.ok(hasText(screen, '2 blocks selected'));
  await shift(1);
  assert.ok(hasText(screen, '3 blocks selected'));
  await shift(-1);
  assert.ok(hasText(screen, '2 blocks selected'));

  screen.key(pickField(screen), 'Mod+Shift+ArrowDown');
  await settle();
  assert.deepEqual(textsOf(source), ['Week 3', 'Third.', 'First paragraph.', 'Second paragraph.']);
  assert.ok(hasText(screen, '2 blocks selected'), 'still selected');
  screen.key(pickField(screen), 'Mod+D');
  await settle();
  assert.deepEqual(textsOf(source).slice(2), ['First paragraph.', 'Second paragraph.', 'First paragraph.', 'Second paragraph.']);
  screen.press(byLabel(screen, 'Copy'));
  assert.equal(screen.clipboard.at(-1).text, 'First paragraph.\n\nSecond paragraph.');
  removeHeld(screen);
  await settle();
  assert.deepEqual(textsOf(source).slice(2), ['First paragraph.', 'Second paragraph.'], 'the copies went');
  assert.equal(source.getState().history.length, 3);
  assert.equal(pickBar(screen), undefined, 'nothing is selected, so another Backspace deletes nothing');
  removeHeld(screen, gapField(screen));
  await settle();
  assert.equal(textsOf(source).length, 4);
  screen.key(gapField(screen), 'Escape');
  await settle();
  assert.equal(gapField(screen), undefined);
});

test('Undo by key still works once Escape has let go of the last block, and the arrows and Enter go on from there', async () => {
  const source = createJinshuSource({ key: 'w3', defaultDoc: lessonDoc() });
  const { screen, settle } = await mountLive(source);
  const edit = async (id, text) => {
    screen.press(openerOf(screen, id));
    await settle();
    screen.type(byLabel(screen, 'Edit paragraph'), text);
    screen.key(byLabel(screen, 'Edit paragraph'), 'Escape');
    await settle();
  };
  await edit('p2', 'Mine.');
  screen.key(pickField(screen), 'Escape');
  await settle();
  assert.equal(pickBar(screen), undefined);
  screen.undo(gapField(screen));
  await settle();
  assert.equal(textOf(source, 'p2'), 'Second paragraph.');

  await edit('p2', 'Mine.');
  screen.key(pickField(screen), 'Escape');
  await settle();
  screen.key(gapField(screen), 'Enter');
  await settle();
  screen.type(byLabel(screen, 'Edit paragraph'), 'New.');
  screen.key(byLabel(screen, 'Edit paragraph'), 'Escape');
  await settle();
  assert.deepEqual(textsOf(source), ['Week 3', 'First paragraph.', 'Mine.', 'New.', 'Third.']);
});

test('several blocks by mouse: Shift+click reaches from the caret, across kinds and out of a nested block; a click lets go and types', async () => {
  const source = createJinshuSource({
    key: 'w3',
    defaultDoc: createDocument({ blocks: [paragraph('One.', { id: 'a' }), callout('tip', [paragraph('Inside.', { id: 'in' }), paragraph('Beside.', { id: 'in2' })], { id: 'c' }), table(['A'], [['1']], { id: 't' }), paragraph('Four.', { id: 'd' })] }),
  });
  const { screen, settle } = await mountLive(source);
  screen.press(openerOf(screen, 'in'));
  await settle();
  screen.press(openerOf(screen, 'in2'), { shiftKey: true });
  await settle();
  assert.ok(hasText(screen, '2 blocks selected'), 'in the callout');
  screen.press(openerOf(screen, 'd'), { shiftKey: true });
  await settle();
  assert.ok(hasText(screen, '3 blocks selected'), 'the callout, the table and the paragraph');
  screen.press(byLabel(screen, 'Delete'));
  await settle();
  assert.deepEqual(source.getState().doc.blocks.map(b => b.id), ['a']);
  source.undo();
  await settle();
  screen.press(openerOf(screen, 'a'));
  await settle();
  assert.equal(pickBar(screen), undefined);
  assert.ok(hasLabel(screen, 'Edit paragraph'));
});

test('several blocks by touch: Select blocks in the menu, then a tap reaches further or back; the last tap lets go', async () => {
  const source = createJinshuSource({ key: 'w3', defaultDoc: lessonDoc() });
  const { screen, asked, settle } = await mountLive(source, { pointer: 'coarse', sizeClass: 'compact' });
  screen.press(openerOf(screen, 'p1'));
  await settle();
  screen.press(byLabel(screen, 'Block actions'));
  await settle();
  pressText(screen, 'Select blocks');
  await settle();
  const covers = () => labeled(screen, 'Select up to this block');
  assert.equal(covers().length, 4);
  screen.press(covers()[3]);
  await settle();
  assert.equal(labelOf(pickBar(screen).children[0]), '3 blocks selected');
  screen.press(covers()[2]);
  await settle();
  assert.equal(labelOf(pickBar(screen).children[0]), '2 blocks selected');
  screen.press(byLabel(screen, 'Ask agent'));
  await settle();
  assert.deepEqual(asked, [{ ids: ['p1', 'p2'] }]);
  screen.press(covers()[1]);
  screen.press(covers()[1]);
  await settle();
  assert.equal(pickBar(screen), undefined);
});

test('by touch, all blocks or all items of a list are selected with one press of the bar', async () => {
  const { screen, settle } = await liveDoc([paragraph('one', { id: 'a' }), list('bullet', [listItem('first', { id: 'i1' }), listItem('second', { id: 'i2' })], { id: 'l' }), paragraph('last', { id: 'z' })], handset);
  for (const [name, entry, counts] of [['Edit paragraph', 'Select blocks', ['1 block selected', '3 blocks selected']], ['Edit item 2', 'Select items', ['1 item selected', '2 items selected', '1 block selected', '3 blocks selected']]]) {
    screen.press(byLabel(screen, name));
    await settle();
    screen.press(byLabel(screen, 'Block actions'));
    await settle();
    pressText(screen, entry);
    await settle();
    for (const [n, count] of counts.entries()) {
      if (n > 0) screen.press(byLabel(screen, 'Select all'));
      await settle();
      assert.equal(labelOf(pickBar(screen).children[0]), count);
    }
    assert.equal(byLabel(screen, 'Select all').props.enabled, 0, 'nothing is left to take in');
    screen.press(byLabel(screen, 'Clear selection'));
    await settle();
  }
});

test('a to-do is marked done, and not done again, while it is written in: by its key, by touch in the menu, and several at once', async () => {
  for (const env of [desk, handset]) {
    const { source, screen, settle } = await liveDoc([
      list('task', [listItem('first', { id: 'i1', checked: false }), listItem('second', { id: 'i2', checked: true }), listItem('third', { id: 'i3', checked: false })], { id: 'l' }),
      list('bullet', [listItem('no to-do', { id: 'b' })], { id: 'k' }),
    ], env);
    const done = () => source.getState().doc.blocks[0].items.map(item => item.checked === true);
    const tick = async (at, menuWord) => {
      if (env === desk) screen.key(at, 'Mod+Enter');
      else {
        screen.press(byLabel(screen, 'Block actions'));
        await settle();
        pressText(screen, menuWord);
      }
      await settle();
    };
    screen.press(byLabel(screen, 'Edit to-do 1, not done'));
    await settle();
    const field = () => only(screen);
    screen.type(field(), 'first, typed on');
    await tick(field(), 'Mark as done');
    assert.deepEqual([done(), field().props.inputValue], [[true, true, false], 'first, typed on'], 'the words stay in the field');
    await tick(field(), 'Mark as not done');
    assert.deepEqual(done(), [false, true, false]);
    if (env === handset) continue;

    screen.key(field(), 'Escape');
    await settle();
    screen.press(byLabel(screen, 'Select all'));
    await settle();
    await tick(field());
    assert.deepEqual(done(), [true, true, true], 'those that were not yet');
    await tick(field());
    assert.deepEqual(done(), [false, false, false]);
    screen.press(byLabel(screen, 'Undo'));
    await settle();
    assert.deepEqual(done(), [true, true, true], 'one step for all');
    const { revision } = source.getState();
    screen.press(byLabel(screen, 'Edit item 1'));
    await settle();
    screen.key(field(), 'Mod+Enter');
    await settle();
    assert.equal(source.getState().revision, revision);
  }
});

// ---------------------------------------------------------------------------------------------
// Writing: inserting, moving through and leaving every kind of block.

const openAreas = screen => screen.queryAll(n => n.tag === 'textarea');
const only = screen => {
  const areas = openAreas(screen);
  assert.equal(areas.length, 1, `one open field: ${areas.map(labelOf)}`);
  return areas[0];
};
const slashOptions = screen => screen.queryAll(n => n.props.role === 'option' || /-slash-/.test(String(n.props.elementId ?? ''))).filter(n => n.tag === 'button');
const liveDoc = async (blocks, env, attributes) => {
  const source = createJinshuSource({ key: 'w3', defaultDoc: createDocument({ blocks }) });
  return { source, ...(await mountLive(source, env, attributes)) };
};
/** Types `text` a character at a time after what the open field holds. */
const keyIn = async ({ screen, settle }, text) => {
  for (const c of text) screen.type(only(screen), only(screen).props.inputValue + c);
  await settle();
};
const kinds = source => source.getState().doc.blocks.map(b => b.type);

test('slash: each block goes in empty with the caret inside it, ready for the words typed next', async () => {
  for (const [query, type] of [['bullet', 'list'], ['todo', 'list'], ['quote', 'quote'], ['callout', 'callout'], ['toggle', 'details'], ['code', 'code'], ['table', 'table'], ['heading', 'heading']]) {
    const page = await liveDoc([paragraph('', { id: 'p' }), paragraph('After.', { id: 'q' })]);
    const { source, screen, settle } = page;
    screen.press(openerOf(screen, 'p'));
    await settle();
    await keyIn(page, `/${query}`);
    screen.key(only(screen), 'Enter');
    await settle();
    assert.equal(source.getState().doc.blocks[0].type, type, query);
    const field = only(screen);
    assert.equal(field.props.inputValue, '', `${query}: empty`);
    screen.type(field, 'Mine');
    screen.key(only(screen), 'Escape');
    await settle();
    assert.ok(JSON.stringify(source.getState().doc.blocks[0]).includes('Mine'), `${query}: the words went inside`);
  }
});

test('Escape right after a quote or list was started from its mark: one with words is selected, an empty one goes', async () => {
  const picks = screen => screen.queryAll(n => /^\d+ \w+ selected$/.test(String(labelOf(n) ?? ''))).length > 0;
  for (const [mark, type] of [['> ', 'quote'], ['- ', 'list']]) for (const words of ['Mine', '']) {
    const page = await liveDoc([paragraph('Before.', { id: 'a' }), paragraph('', { id: 'p' }), paragraph('After.', { id: 'z' })]);
    const { source, screen, settle } = page;
    screen.press(openerOf(screen, 'p'));
    await settle();
    await keyIn(page, mark);
    assert.equal(kinds(source)[1], type);
    if (words) await keyIn(page, words);
    screen.key(only(screen), 'Escape');
    await settle();
    assert.equal(picks(screen), words !== '', `${type} with "${words}"`);
    assert.equal(JSON.stringify(source.getState().doc.blocks).includes('Mine'), words !== '');
    assert.equal(kinds(source)[1], words ? type : 'paragraph');
  }
});

test('slash: opens after a word, in a heading, an item and a column, with ／ and 、 too; finds by pinyin; goes when nothing matches', async () => {
  const page = await liveDoc(
    [heading(2, 'Title', { id: 'h' }), list('bullet', [listItem('Item', { id: 'i' })], { id: 'l' }), columns([{ id: 'c1', blocks: [paragraph('Left', { id: 'left' })] }, { id: 'c2', blocks: [paragraph('Right', { id: 'right' })] }], { id: 'c' }), paragraph('Text', { id: 'p' }), paragraph('', { id: 'e' })],
    { ...desk, ...zh.env },
  );
  const { screen, settle } = page;
  const open = async id => {
    screen.press(id === 'i' ? byLabel(screen, '编辑列表项 1') : openerOf(screen, id));
    await settle();
  };
  for (const [id, typed] of [['h', ' /'], ['i', ' /'], ['left', ' ／'], ['p', ' /'], ['e', '、']]) {
    await open(id);
    await keyIn(page, typed);
    assert.ok(slashOptions(screen).length > 3, `${id}: ${typed}`);
    screen.key(only(screen), 'Backspace');
    await settle();
    assert.equal(slashOptions(screen).length, 0, `${id}: gone with its slash`);
  }
  for (const query of ['biaoti', 'bt', '标题']) {
    await keyIn(page, `/${query}`);
    const labels = slashOptions(screen).map(n => screen.queryAll(t => t.tag === 'text' && t.parent === n).map(t => t.text).join(''));
    assert.ok(labels.some(l => l.includes('标题')), `${query}: ${labels}`);
    screen.type(only(screen), '');
    await settle();
  }
  await keyIn(page, '/usr/bin');
  assert.equal(slashOptions(screen).length, 0, 'a path is text');
  screen.type(only(screen), '');
  await keyIn(page, 'and/or');
  assert.equal(slashOptions(screen).length, 0, 'a slash inside a word is text');
});

test('a line-start rule in the only block of a document keeps the caret, on a desktop and a phone, and in an item\'s only paragraph', async () => {
  for (const env of [desk, { sizeClass: 'compact', pointer: 'coarse', viewport: { width: 390, height: 844 } }]) {
    for (const [marker, type] of [['- ', 'list'], ['+ ', 'list'], ['1. ', 'list'], ['[] ', 'list'], ['[x] ', 'list'], ['!> ', 'callout'], ['> ', 'quote'], ['---', 'divider']]) {
      const page = await liveDoc([paragraph('', { id: 'p' })], env);
      page.screen.press(openerOf(page.screen, 'p'));
      await page.settle();
      await keyIn(page, `${marker}milk`);
      assert.equal(kinds(page.source)[0], type, marker);
      assert.equal(only(page.screen).props.inputValue, 'milk', `${marker} on ${env.sizeClass}`);
      if (marker === '[x] ') assert.equal(page.source.getState().doc.blocks[0].items[0].checked, true);
    }
  }
  const page = await liveDoc([list('bullet', [listItem('One', { id: 'i', blocks: [paragraph('', { id: 'p' })] })], { id: 'l' })]);
  page.screen.press(openerOf(page.screen, 'p'));
  await page.settle();
  await keyIn(page, '- milk');
  assert.equal(only(page.screen).props.inputValue, 'milk');
  assert.equal(findBlockById(page.source.getState().doc, 'p').type, 'list');
});

test('a line that starts like a list, heading or quote stays text while it is edited, and after an undo; only the marker\'s own space makes it one', async () => {
  for (const text of ['1. Intro', '- dash', '# tag line', '> quoted', '!> note', '[] box', '2024. was dry']) {
    const page = await liveDoc([paragraph(text, { id: 'p' }), paragraph('z', { id: 'z' })]);
    page.screen.press(openerOf(page.screen, 'p'));
    await page.settle();
    await keyIn(page, 's more ');
    // Deleted and brought back by the field's own undo.
    page.screen.type(only(page.screen), '');
    page.screen.type(only(page.screen), `${text}s more `);
    page.screen.key(only(page.screen), 'Enter');
    await page.settle();
    assert.deepEqual(kinds(page.source), ['paragraph', 'paragraph', 'paragraph'], text);
  }
  const page = await liveDoc([paragraph('', { id: 'p' }), paragraph('z', { id: 'z' })]);
  const { source, screen, settle } = page;
  screen.press(openerOf(screen, 'p'));
  await settle();
  await keyIn(page, '1. ');
  assert.equal(kinds(source)[0], 'list');
  screen.press(byLabel(screen, 'Undo'));
  await settle();
  assert.equal(only(screen).props.inputValue, '1. ', 'the marker is text again, the caret after it');
  await keyIn(page, 'Introduction');
  screen.key(only(screen), 'Enter');
  await settle();
  assert.deepEqual(kinds(source), ['paragraph', 'paragraph', 'paragraph']);
  // Before words that are there already it works as well.
  screen.press(openerOf(screen, 'z'));
  await settle();
  screen.type(only(screen), '-z');
  screen.selectText(only(screen), 1, 1);
  screen.type(only(screen), '- z');
  await settle();
  assert.equal(kinds(source)[2], 'list');
  assert.equal(only(screen).props.inputValue, 'z');
});

test('text before an open slash menu counts as unsaved: the label, the draft and the leave question', async () => {
  const { held, storage } = deviceStore();
  const source = createJinshuSource({ key: 'w3', defaultDoc: createDocument({ blocks: [paragraph('', { id: 'p' })] }), storage, save: async () => ({ status: 'saved', version: '2' }) });
  const page = await mountLive(source);
  const { screen, settle } = page;
  screen.press(openerOf(screen, 'p'));
  await settle();
  await keyIn(page, 'Hello world /');
  assert.ok(slashOptions(screen).length > 0);
  assert.ok(!hasText(screen, 'Saved'));
  await new Promise(resolve => setTimeout(resolve, 1900));
  await settle();
  assert.deepEqual(textsOf(source), ['Hello world '], 'the words, without the command');
  assert.ok(JSON.stringify([...held.values()]).includes('Hello world '), 'and the draft holds them');
  assert.ok(slashOptions(screen).length > 0, 'the menu stays open');
  assert.equal(only(screen).props.inputValue, 'Hello world /');
  screen.key(only(screen), 'Escape');
  screen.blur(only(screen));
  await settle();
  assert.deepEqual(textsOf(source), ['Hello world /'], 'closed, the slash is text');

  const asks = await mountLive(createJinshuSource({ key: 'w3', defaultDoc: createDocument({ blocks: [paragraph('', { id: 'p' })] }) }), desk, 'confirmLeave');
  asks.screen.press(openerOf(asks.screen, 'p'));
  await asks.settle();
  await keyIn(asks, 'Hello world /');
  asks.screen.requestLeave('back');
  await asks.settle();
  assert.ok(hasText(asks.screen, 'You have unsaved changes'));
});

test('a slash inside words opens nothing, in any language; after a space, at a line\'s start and after an opening bracket it does', async () => {
  const cn = { ...desk, ...zh.env };
  for (const text of ['请看图片/表格', '价格／标题', 'Mac/table', '男/', '（元）/标题', '1/2', '苹果、']) {
    const page = await liveDoc([paragraph('', { id: 'p' })], cn);
    page.screen.press(openerOf(page.screen, 'p'));
    await page.settle();
    await keyIn(page, text);
    assert.equal(slashOptions(page.screen).length, 0, text);
    page.screen.key(only(page.screen), 'Enter');
    await page.settle();
    assert.deepEqual(textsOf(page.source), [text, '']);
  }
  for (const text of ['/', '／', '、', '看 /', '（/', '(/', '「/']) {
    const page = await liveDoc([paragraph('', { id: 'p' })], cn);
    page.screen.press(openerOf(page.screen, 'p'));
    await page.settle();
    await keyIn(page, text);
    assert.ok(slashOptions(page.screen).length > 0, text);
  }
});

test('Enter in a slash menu after other words breaks the line until a choice is made: an arrow, or enough of a kind\'s name', async () => {
  const typed = async text => {
    const page = await liveDoc([paragraph('', { id: 'p' })]);
    page.screen.press(openerOf(page.screen, 'p'));
    await page.settle();
    await keyIn(page, text);
    return page;
  };
  for (const text of ['this and /or', 'yes /', 'so /l']) {
    const { source, screen, settle } = await typed(text);
    assert.ok(slashOptions(screen).length > 0, text);
    assert.equal(slashOptions(screen).filter(n => n.props.ariaSelected === 1).length, 0, 'nothing looks chosen');
    screen.key(only(screen), 'Enter');
    await settle();
    assert.deepEqual(textsOf(source), [text, '']);
  }
  const named = await typed('Some words /table');
  named.screen.key(only(named.screen), 'Enter');
  await named.settle();
  assert.deepEqual(kinds(named.source), ['paragraph', 'table']);
  assert.equal(textsOf(named.source)[0], 'Some words ');
  const begun = await typed('Some words /tab');
  begun.screen.key(only(begun.screen), 'Enter');
  await begun.settle();
  assert.deepEqual(kinds(begun.source), ['paragraph', 'table']);
  const stepped = await typed('Some words /');
  stepped.screen.key(only(stepped.screen), 'ArrowUp');
  await stepped.settle();
  stepped.screen.key(only(stepped.screen), 'Enter');
  await stepped.settle();
  assert.equal(kinds(stepped.source)[1], 'divider', 'up goes to the last');
});

test('a space in the slash menu keeps it open while each word finds a kind, and closes it when none does', async () => {
  const page = await liveDoc([paragraph('', { id: 'p' }), paragraph('z', { id: 'z' })]);
  const { source, screen, settle } = page;
  screen.press(openerOf(screen, 'p'));
  await settle();
  await keyIn(page, '/heading 2');
  assert.equal(slashOptions(screen).length, 1);
  screen.key(only(screen), 'Enter');
  await settle();
  assert.deepEqual([kinds(source)[0], source.getState().doc.blocks[0].level], ['heading', 2]);
  await keyIn(page, '/table we');
  assert.equal(slashOptions(screen).length, 0);
  assert.equal(only(screen).props.inputValue, '/table we');
});

test('Enter in an item that holds others: what follows the caret comes right below, with what hung under it; at the item\'s end the new one starts the list inside', async () => {
  const nested = () => [list('bullet', [listItem('Buy milk and eggs', { id: 'i', blocks: [list('bullet', [listItem('organic', { id: 'n' })], { id: 'nl' })] }), listItem('two', { id: 'j' })], { id: 'l' })];
  const shape = source => source.getState().doc.blocks[0].items.map(function item(i) { return i.blocks ? [plainText(i.runs), i.blocks[0].items.map(item)] : plainText(i.runs); });
  const enterAt = async at => {
    const page = await liveDoc(nested());
    page.screen.press(byLabel(page.screen, 'Edit item 1: Buy milk and eggs'));
    await page.settle();
    page.screen.selectText(only(page.screen), at, at);
    page.screen.key(only(page.screen), 'Enter', { selection: { start: at, end: at } });
    await page.settle();
    return page;
  };
  const middle = await enterAt(9);
  assert.deepEqual(shape(middle.source), ['Buy milk ', ['and eggs', ['organic']], 'two']);
  assert.equal(only(middle.screen).props.inputValue, 'and eggs');
  assert.equal(middle.source.getState().history.length, 1);
  assert.deepEqual(shape((await enterAt(0)).source), ['', ['Buy milk and eggs', ['organic']], 'two']);
  const end = await enterAt(17);
  assert.deepEqual(shape(end.source), [['Buy milk and eggs', ['', 'organic']], 'two']);
  assert.equal(only(end.screen).props.inputValue, '');
});

test('Markdown pasted into a quote keeps its lists, only what a quote cannot hold going in as text; between its blocks too', async () => {
  const shape = blocks => blocks.map(b => (b.type === 'list' ? b.items.map(i => plainText(i.runs)) : b.type === 'quote' ? { quote: shape(b.blocks) } : `${b.type} ${plainText(b.runs)}`));
  const text = '# Head\n\nBody **b**\n\n- a\n- b\n\n> - deep';
  const { source, screen, settle } = await liveDoc([quote([paragraph('', { id: 'q1' })], { id: 'q' }), quote([paragraph('Said:', { id: 'r1' })], { id: 'r' }), quote([paragraph('One', { id: 's1' }), paragraph('Two', { id: 's2' })], { id: 's' })]);
  const inside = at => shape(source.getState().doc.blocks[at].blocks);
  for (const [id, at, first] of [['q1', 0, []], ['r1', 1, ['paragraph Said:']]]) {
    screen.press(openerOf(screen, id));
    await settle();
    screen.paste(only(screen), { text });
    await settle();
    assert.deepEqual(inside(at), [...first, 'paragraph Head', 'paragraph Body b', ['a', 'b'], { quote: [['deep']] }]);
  }
  screen.press(openerOf(screen, 's1'));
  await settle();
  screen.key(only(screen), 'Escape');
  await settle();
  screen.paste(pickField(screen), { text });
  await settle();
  assert.deepEqual(inside(2), ['paragraph One', 'paragraph Head', 'paragraph Body b', ['a', 'b'], { quote: [['deep']] }, 'paragraph Two']);
});

test('selected blocks: no key typed over them deletes them, Space, Enter and letters included; Delete does', async () => {
  const { source, screen, settle } = await liveDoc([paragraph('One', { id: 'a' }), paragraph('Two', { id: 'b' }), paragraph('Three', { id: 'c' })]);
  screen.press(openerOf(screen, 'b'));
  await settle();
  screen.key(only(screen), 'Escape');
  await settle();
  const printable = Array.from({ length: 0x7f - 0x20 }, (_, i) => String.fromCharCode(0x20 + i));
  for (const key of [...printable, '\n', '中', '　']) {
    screen.type(pickField(screen), key);
    assert.equal(pickField(screen).props.inputValue, '');
    assert.deepEqual(textsOf(source), ['One', 'Two', 'Three'], JSON.stringify(key));
    assert.equal(heldText(screen), 'Two', `${JSON.stringify(key)} leaves the text for the clipboard`);
  }
  screen.key(pickField(screen), 'Delete');
  await settle();
  assert.deepEqual(textsOf(source), ['One', 'Three']);
  // At the gap: a second Backspace takes nothing, an arrow goes on into the text.
  removeHeld(screen, gapField(screen));
  await settle();
  assert.deepEqual(textsOf(source), ['One', 'Three']);
  screen.key(gapField(screen), 'ArrowDown');
  await settle();
  assert.equal(only(screen).props.inputValue, 'Three');
});

test('selected blocks longer than a field: the keyboard cuts them whole and the buttons copy the same text', async () => {
  const long = 'x'.repeat(30_500);
  const { source, screen, settle } = await liveDoc([paragraph(long, { id: 'a' }), paragraph(long, { id: 'b' }), paragraph('End', { id: 'c' }), paragraph(long, { id: 'd' })]);
  screen.press(openerOf(screen, 'c'));
  await settle();
  screen.key(only(screen), 'Escape');
  await settle();
  reach(screen, -1);
  await settle();
  assert.ok(!hasText(screen, 'Too long for the keyboard’s Copy and Cut. Use the buttons here.'));
  reach(screen, -1);
  await settle();
  assert.equal(pickField(screen).props.inputValue, '');
  screen.cut(pickField(screen));
  await settle();
  assert.equal(screen.clipboard.at(-1).text, `${long}\n\n${long}\n\nEnd`);
  assert.deepEqual(source.getState().doc.blocks.map(b => b.id), ['d']);
  screen.paste(gapField(screen), screen.clipboard.at(-1));
  await settle();
  assert.deepEqual(source.getState().doc.blocks.map(b => b.id), ['a', 'b', 'c', 'd']);

  screen.key(pickField(screen), 'Escape');
  await settle();
  screen.press(openerOf(screen, 'c'));
  await settle();
  screen.key(only(screen), 'Escape');
  await settle();
  reach(screen, 'all');
  await settle();
  screen.press(byLabel(screen, 'Copy'));
  await settle();
  assert.equal(screen.clipboard.at(-1).text, [long, long, 'End', long].join('\n\n'));
  assert.equal(source.getState().doc.blocks.length, 4);
});

const rich = () => [
  columns([[paragraph('L', { id: 'l' })], [paragraph('R', { id: 'r' })]], { id: 'co' }),
  details('Sum', [paragraph([run('hi', { highlight: 'accent' }), run('un', { underline: true })], { id: 'dp' })], { id: 'd' }),
  paragraph('Last', { id: 'z' }),
  paragraph('', { id: 'e' }),
  paragraph('End', { id: 'f' }),
];
const pickRich = async ({ screen, settle }) => {
  screen.press(openerOf(screen, 'z'));
  await settle();
  screen.key(only(screen), 'Escape');
  await settle();
  reach(screen, -1);
  await settle();
  reach(screen, -1);
  await settle();
};

test('blocks cut and pasted here come back as they were, ids included; a second paste and a copy get new ids; other text is read as Markdown', async () => {
  const page = await liveDoc(rich());
  const { source, screen, settle } = page;
  const before = source.getState().doc.blocks;
  await pickRich(page);
  screen.cut(pickField(screen));
  const clip = screen.clipboard.at(-1);
  assert.match(clip.text, /\*\*Sum\*\*/, 'other apps get Markdown');
  await settle();
  assert.deepEqual(source.getState().doc.blocks.map(b => b.id), ['e', 'f']);
  // A clipboard may hand line breaks back in its own way.
  screen.paste(gapField(screen), { ...clip, text: clip.text.replace(/\n/g, '\r\n') });
  await settle();
  const back = source.getState().doc.blocks;
  assert.deepEqual(back.map(b => b.id), ['co', 'd', 'z', 'e', 'f']);
  assert.deepEqual(back.slice(0, 3), before.slice(0, 3));

  screen.paste(pickField(screen), clip);
  await settle();
  const twice = source.getState().doc.blocks;
  assert.deepEqual(twice.map(b => b.type), ['columns', 'details', 'paragraph', 'columns', 'details', 'paragraph', 'paragraph', 'paragraph']);
  assert.deepEqual(twice[4].blocks[0].runs, before[1].blocks[0].runs, 'highlight and underline stay');
  const ids = twice.flatMap(function all(b) { return [b.id, ...(b.columns ?? []).flatMap(c => [c.id, ...c.blocks.flatMap(all)]), ...(b.blocks ?? []).flatMap(all)]; });
  assert.equal(new Set(ids).size, ids.length);

  screen.paste(pickField(screen), { text: '# Other\n\nwords' });
  await settle();
  assert.deepEqual(source.getState().doc.blocks.slice(6).map(b => b.type), ['heading', 'paragraph', 'paragraph', 'paragraph']);
});

test('a link among copied blocks leads to the block copied with it, and stays where it was when that was not copied', async () => {
  const { source, screen, settle } = await liveDoc([paragraph([run('Sum', { link: '#h' }), run('Rest', { link: '#x' })], { id: 'p' }), heading(2, 'Summary', { id: 'h' }), heading(2, 'Rest', { id: 'x' })]);
  screen.press(openerOf(screen, 'p'));
  await settle();
  screen.key(only(screen), 'Escape');
  await settle();
  reach(screen, 1);
  await settle();
  const clip = copyPicked(screen);
  screen.paste(pickField(screen), clip);
  await settle();
  const { blocks } = source.getState().doc;
  assert.deepEqual(blocks.map(({ type }) => type), ['paragraph', 'heading', 'paragraph', 'heading', 'heading']);
  assert.deepEqual(blocks.filter(({ type }) => type === 'paragraph').map(({ runs }) => runs.map(({ link }) => link)), [['#h', '#x'], [`#${blocks[3].id}`, '#x']]);
  assert.notEqual(blocks[3].id, 'h');
});

test('a mention copied into an open paragraph stays one, with what the app knows of it and without', async () => {
  const mention = attributes => ({ id: 'm', inline: 'x-app-tag', version: 1, attributes, fallback: '#urgent' });
  for (const attributes of [{ of: 'n1' }, {}]) {
    const { source, screen, settle } = await liveDoc([paragraph([mention(attributes)], { id: 'p' }), paragraph('Task ', { id: 'q' })]);
    screen.press(openerOf(screen, 'p'));
    await settle();
    screen.key(only(screen), 'Escape');
    await settle();
    const clip = copyPicked(screen);
    screen.press(openerOf(screen, 'q'));
    await settle();
    screen.selectText(only(screen), 5, 5);
    screen.paste(only(screen), clip);
    await settle();
    const [, , ...more] = source.getState().doc.blocks;
    const { runs } = source.getState().doc.blocks[1];
    assert.deepEqual(runs.map(({ id, ...one }) => one), [{ text: 'Task ' }, { inline: 'x-app-tag', version: 1, attributes, fallback: '#urgent' }], JSON.stringify(runs));
    assert.deepEqual(more, []);
  }
});

test('a paste with no text beside selected blocks, or beside a picture: what its HTML says goes in, or nothing changes', async () => {
  for (const [what, copy] of Object.entries({ HTML: { html: '<h2>Fresh</h2>' }, files: { files: [{ path: 'lx://temp/a.png', type: 'image/png', name: 'a.png', size: 5 }] }, nothing: {} })) {
    for (const at of ['p', 'img']) {
      const { source, screen, settle } = await liveDoc([paragraph('Plan', { id: 'p' }), image('https://cdn.example/a.png', { id: 'img', alt: 'A chart' })]);
      if (at === 'p') {
        screen.press(openerOf(screen, 'p'));
        await settle();
        screen.key(only(screen), 'Escape');
      } else screen.press(byLabel(screen, 'A chart'));
      await settle();
      const { blocks } = source.getState().doc;
      assert.equal(screen.paste(at === 'p' ? pickField(screen) : byLabel(screen, 'Image: A chart'), { text: '', ...copy }).prevented, true, `${what}, ${at}`);
      await settle();
      const now = source.getState().doc.blocks;
      assert.deepEqual(now.filter(block => blocks.some(({ id }) => id === block.id)), blocks, `${what}, ${at}`);
      assert.deepEqual(now.filter(block => !blocks.includes(block) && !['p', 'img'].includes(block.id)).map(block => block.type), what === 'HTML' ? ['heading'] : [], `${what}, ${at}`);
    }
  }
});

test('a link copied from a page keeps its address, though a block here with the same words was copied before', async () => {
  const { source, screen, settle } = await liveDoc([paragraph('Plan', { id: 'p' }), paragraph('Later', { id: 'z' })]);
  screen.press(openerOf(screen, 'p'));
  await settle();
  screen.key(only(screen), 'Escape');
  await settle();
  screen.press(byLabel(screen, 'Copy'));
  await settle();
  assert.equal(screen.clipboard.at(-1).text, 'Plan');
  screen.paste(pickField(screen), { text: 'Plan', html: '<a href="https://example.org/plan">Plan</a>' });
  await settle();
  assert.deepEqual(source.getState().doc.blocks.map(b => b.runs[0].link), [undefined, 'https://example.org/plan', undefined]);
});

test('blocks copied with the bar or cut paste into a text field as blocks too, the empty line they go in giving way', async () => {
  const page = await liveDoc(rich());
  const { source, screen, settle } = page;
  await pickRich(page);
  screen.press(byLabel(screen, 'Cut'));
  await settle();
  screen.press(openerOf(screen, 'e'));
  await settle();
  screen.paste(only(screen), screen.clipboard.at(-1));
  await settle();
  assert.deepEqual(source.getState().doc.blocks.map(b => b.id), ['co', 'd', 'z', 'f']);
  assert.deepEqual(source.getState().doc.blocks[1].blocks[0].runs.map(r => r.highlight ?? r.underline), ['accent', true]);
});

test('a block in a callout: its menu deletes the whole callout by name, beside Delete block, which leaves a line to type in', async () => {
  const phone = { sizeClass: 'compact', pointer: 'coarse', viewport: { width: 390, height: 844 } };
  for (const [name, left] of [['Delete block', ['callout', 'paragraph']], ['Delete whole callout', ['paragraph']]]) {
    const { source, screen, settle } = await liveDoc([callout('tip', [paragraph('Inside', { id: 'in' })], { id: 'c' }), paragraph('After', { id: 'z' })], phone);
    screen.press(openerOf(screen, 'in'));
    await settle();
    screen.press(labeled(screen, 'Block actions')[0]);
    await settle();
    assert.equal(screen.queryAll(n => n.text === 'Callout').length, 1, 'only Turn into names the kind alone');
    assert.ok(hasText(screen, 'Whole callout'));
    pressText(screen, name);
    await settle();
    assert.deepEqual(kinds(source), left);
  }
});

test('names: a closed field goes on with what it holds, and is called the same when open; a task box is a checkbox', async () => {
  const { source, screen, settle } = await liveDoc([
    list('task', [listItem('Buy milk', { id: 'i', checked: false }), listItem('', { id: 'j' })], { id: 'l' }), paragraph('Words', { id: 'p' }), mathBlock('x', { id: 'm' }),
    table(['Head'], [['Body']], { id: 't' }), callout('tip', [paragraph('In', { id: 'in' })], { id: 'c', title: [run('Take care')] }), details('Sum', [paragraph('Deep')], { id: 'd' }),
  ]);
  for (const name of ['Edit to-do 1, not done: Buy milk', 'Edit to-do 2, not done', 'Edit paragraph: Words', 'Edit equation: x', 'Edit header 1: Head', 'Edit row 1, column 1: Body', 'Callout title: Take care', 'Summary: Sum']) assert.ok(hasLabel(screen, name), name);
  const tip = screen.queryAll(n => n.props.role === 'group' && labelOf(n) === 'Tip');
  assert.equal(tip.length, 1, 'the tone of a titled callout is spoken');
  screen.press(openerOf(screen, 'p'));
  await settle();
  assert.equal(labelOf(only(screen)), 'Edit paragraph');
  screen.press(openerOf(screen, 'm'));
  await settle();
  assert.equal(labelOf(only(screen)), 'Edit equation');
  const boxes = screen.queryAll(n => n.tag === 'checkbox');
  assert.deepEqual(boxes.map(labelOf), ['Buy milk', 'Task']);
  screen.toggle(boxes[0], true);
  await settle();
  assert.equal(source.getState().doc.blocks[0].items[0].checked, true);
});

test('Undo takes back deleting, moving and duplicating blocks where nothing else holds the keys, for text and for a selected object', async () => {
  const { source, screen, settle } = await liveDoc([paragraph('One', { id: 'a' }), paragraph('Two', { id: 'b' }), image('https://cdn.example/c.png', { alt: 'A chart', id: 't' })]);
  const ids = () => source.getState().doc.blocks.map(b => b.id);
  screen.press(openerOf(screen, 'a'));
  await settle();
  screen.key(only(screen), 'Escape');
  await settle();
  const undoIn = async (field, act) => {
    await act();
    await settle();
    screen.undo(field());
    await settle();
  };
  const field = () => pickField(screen) ?? gapField(screen);
  await undoIn(field, () => screen.key(field(), 'Mod+Shift+ArrowDown'));
  assert.deepEqual(ids(), ['a', 'b', 't'], 'moved, and back');
  await undoIn(field, () => screen.key(field(), 'Mod+D'));
  assert.deepEqual(ids(), ['a', 'b', 't'], 'duplicated, and back');
  screen.key(field(), 'ArrowUp');
  await settle();
  assert.equal(only(screen).props.inputValue, 'One', 'from where the copy was, an arrow goes into the text');
  screen.key(only(screen), 'Escape');
  await settle();
  await undoIn(field, () => removeHeld(screen));
  assert.deepEqual(ids(), ['a', 'b', 't'], 'deleted, and back');
  assert.equal(screen.redo(field()).prevented, true);
  await settle();
  assert.deepEqual(ids(), ['b', 't'], 'and deleted again');
  assert.equal(screen.undo(field()).prevented, true);
  await settle();
  assert.deepEqual(ids(), ['a', 'b', 't'], 'the field handles the undo command');
  screen.redo(field());
  await settle();
  assert.deepEqual(ids(), ['b', 't']);

  screen.press(byLabel(screen, 'A chart'));
  await settle();
  const picture = () => screen.queryAll(n => n.tag === 'textarea' && labelOf(n) === 'Image: A chart')[0] ?? gapField(screen);
  screen.key(picture(), 'Backspace', { selection: { start: 0, end: 0 } });
  await settle();
  assert.deepEqual(ids(), ['b']);
  assert.ok(screen.undo(gapField(screen)).prevented);
  await settle();
  assert.deepEqual(ids(), ['b', 't'], 'a selected picture deleted, and back');
});

test('Undo of a split leaves the caret at the join, Redo in the text it split; every block deleted leaves an empty line with the caret in it', async () => {
  const { source, screen, settle } = await liveDoc([paragraph('Hello world', { id: 'p' })]);
  screen.press(openerOf(screen, 'p'));
  await settle();
  screen.selectText(only(screen), 5, 5);
  screen.key(only(screen), 'Enter', { selection: { start: 5, end: 5 } });
  await settle();
  screen.selectText(only(screen), 0, 0);
  screen.press(byLabel(screen, 'Undo'));
  await settle();
  assert.equal(only(screen).props.inputValue, 'Hello world');
  screen.press(byLabel(screen, 'Redo'));
  await settle();
  assert.equal(source.getState().doc.blocks.length, 2);
  assert.equal(only(screen).props.inputValue, plainText(source.getState().doc.blocks[0].runs));
  screen.key(only(screen), 'Escape');
  await settle();
  reach(screen, 'all');
  await settle();
  removeHeld(screen);
  await settle();
  assert.deepEqual(textsOf(source), ['']);
  assert.equal(labelOf(only(screen)), 'Edit paragraph');
});

test('arrows go through every kind of block, down and back up', async () => {
  const blocks = [
    paragraph('Start.', { id: 'a' }), list('bullet', [listItem('Item', { id: 'i' })], { id: 'l' }), quote([paragraph('Quoted', { id: 'qp' })], { id: 'q' }),
    callout('tip', [paragraph('Called', { id: 'cp' })], { id: 'c' }), codeBlock('let a;', { id: 'k', language: 'ts' }), mathBlock('a^2', { id: 'm' }), { id: 'd', type: 'divider' },
    table(['A'], [['1']], { id: 't' }), paragraph('End.', { id: 'z' }),
  ];
  const { screen, settle } = await liveDoc(blocks);
  const focused = () => {
    const [open] = openAreas(screen);
    return open ? open.props.inputValue : labelOf(screen.queryAll(n => n.tag === 'input')[0]);
  };
  const press = async (key, at) => {
    let target = openAreas(screen)[0] ?? screen.queryAll(n => n.tag === 'input')[0];
    if (target.props.onSelectionChange) screen.selectText(target, at === 'end' ? target.props.inputValue.length : 0);
    target = openAreas(screen)[0] ?? target;
    screen.key(target, key);
    await settle();
    return focused();
  };
  screen.press(openerOf(screen, 'a'));
  await settle();
  const down = ['Start.'];
  for (let i = 0; i < 14 && down.at(-1) !== 'End.'; i++) down.push(await press('ArrowDown', 'end'));
  for (const stop of ['Item', 'Quoted', 'Called', 'let a;', 'a^2', 'End.']) assert.ok(down.includes(stop), `${stop} in ${down}`);
  const up = ['End.'];
  for (let i = 0; i < 14 && up.at(-1) !== 'Start.'; i++) up.push(await press('ArrowUp', 'start'));
  for (const stop of ['a^2', 'let a;', 'Called', 'Quoted', 'Item', 'Start.']) assert.ok(up.includes(stop), `${stop} in ${up}`);
});

test('Backspace at a paragraph\'s start selects the block above it when that is no text, and an empty paragraph goes', async () => {
  for (const above of [codeBlock('let a;', { id: 'x', language: 'ts' }), { id: 'x', type: 'divider' }, table(['A'], [['1']], { id: 'x' }), mathBlock('a^2', { id: 'x' })]) {
    const { source, screen, settle } = await liveDoc([above, paragraph('', { id: 'p' }), paragraph('End.', { id: 'z' })]);
    screen.press(openerOf(screen, 'p'));
    await settle();
    screen.key(only(screen), 'Backspace', { selection: { start: 0, end: 0 } });
    await settle();
    assert.deepEqual(source.getState().doc.blocks.map(b => b.id), ['x', 'z'], above.type);
    assert.ok(openAreas(screen).length + screen.queryAll(n => n.tag === 'input').length > 0, `${above.type}: the keys go on from the block above`);
  }
});

test('Enter: at a heading\'s start an empty line goes in above; on an empty last line of a quote or callout the caret leaves it', async () => {
  const head = await liveDoc([heading(2, 'Title', { id: 'h' })]);
  head.screen.press(openerOf(head.screen, 'h'));
  await head.settle();
  head.screen.selectText(only(head.screen), 0);
  head.screen.key(only(head.screen), 'Enter', { selection: { start: 0, end: 0 } });
  await head.settle();
  assert.deepEqual(kinds(head.source), ['paragraph', 'heading']);
  assert.equal(plainText(head.source.getState().doc.blocks[1].runs), 'Title');

  for (const make of [() => quote([paragraph('Said.', { id: 'in' })], { id: 'q' }), () => callout('tip', [paragraph('Said.', { id: 'in' })], { id: 'q' })]) {
    const { source, screen, settle } = await liveDoc([make()]);
    screen.press(openerOf(screen, 'in'));
    await settle();
    for (let i = 0; i < 2; i++) {
      const field = only(screen);
      screen.selectText(field, field.props.inputValue.length);
      screen.key(only(screen), 'Enter');
      await settle();
    }
    assert.deepEqual(kinds(source), [make().type, 'paragraph']);
    screen.type(only(screen), 'Below.');
    screen.key(only(screen), 'Escape');
    await settle();
    assert.equal(plainText(source.getState().doc.blocks[1].runs), 'Below.');
    assert.equal(source.getState().doc.blocks[0].blocks.length, 1, 'no empty line stays in it');
  }
});

test('Enter in a quote, callout or list just started, nothing in it yet, leaves a line with the caret in it', async () => {
  for (const env of [desk, handset]) for (const mark of ['> ', '!> ', '- ']) {
    const page = await liveDoc([paragraph('', { id: 'a' }), paragraph('After.', { id: 'z' })], env);
    const { source, screen, settle } = page;
    screen.press(openerOf(screen, 'a'));
    await settle();
    await keyIn(page, mark);
    assert.notEqual(kinds(source)[0], 'paragraph', mark);
    screen.key(only(screen), 'Enter');
    await settle();
    assert.deepEqual(kinds(source), ['paragraph', 'paragraph'], mark);
    screen.type(only(screen), 'Below.');
    screen.key(only(screen), 'Escape');
    await settle();
    assert.deepEqual(textsOf(source), ['Below.', 'After.'], mark);
  }
});

test('paste in any field: a Markdown list in an item joins the list, cells split by tabs become a table, a URL over words links them', async () => {
  const items = await liveDoc([list('bullet', [listItem('One', { id: 'i' })], { id: 'l' })]);
  items.screen.press(byLabel(items.screen, 'Edit item 1'));
  await items.settle();
  items.screen.paste(only(items.screen), { text: '- two\n- three with **weight**' });
  await items.settle();
  const [listed] = items.source.getState().doc.blocks;
  assert.ok(listed.items.length >= 2, JSON.stringify(listed));
  assert.ok(JSON.stringify(listed).includes('"bold":true'));

  const cells = await liveDoc([paragraph('', { id: 'p' })]);
  cells.screen.press(openerOf(cells.screen, 'p'));
  await cells.settle();
  cells.screen.paste(only(cells.screen), { text: 'Name\tAge\nAnn\t7\nBo\t9' });
  await cells.settle();
  const made = cells.source.getState().doc.blocks.find(b => b.type === 'table');
  assert.deepEqual(made?.rows.map(row => row.cells.map(cell => plainText(cell.runs))), [['Name', 'Age'], ['Ann', '7'], ['Bo', '9']]);

  const link = await liveDoc([quote([paragraph('See the docs now', { id: 'in' })], { id: 'q' })]);
  link.screen.press(openerOf(link.screen, 'in'));
  await link.settle();
  link.screen.paste(only(link.screen), { text: 'https://example.com/docs', selection: { start: 8, end: 12 } });
  await link.settle();
  link.screen.key(only(link.screen), 'Escape');
  await link.settle();
  const { runs } = link.source.getState().doc.blocks[0].blocks[0];
  assert.equal(plainText(runs), 'See the docs now');
  assert.equal(runs.find(run => run.link)?.link, 'https://example.com/docs');
});

test('what a callout and a toggle hold is edited in place: a list item, a code block and a nested callout', async () => {
  const { source, screen, settle } = await liveDoc([
    callout('info', [list('bullet', [listItem('Inner item', { id: 'i' })], { id: 'l' }), codeBlock('let a;', { id: 'k', language: 'ts' })], { id: 'c' }),
    details('More', [callout('tip', [paragraph('Deep', { id: 'deep' })], { id: 'cc' })], { id: 'd', defaultOpen: true }),
  ]);
  screen.press(byLabel(screen, 'Edit item 1'));
  await settle();
  screen.type(only(screen), 'Inner item, edited');
  await settle();
  screen.press(byLabel(screen, 'Edit code'));
  await settle();
  screen.type(byLabel(screen, 'Code'), 'let b;');
  await settle();
  screen.press(openerOf(screen, 'deep'));
  await settle();
  screen.type(only(screen), 'Deeper');
  screen.key(only(screen), 'Escape');
  await settle();
  const { doc } = source.getState();
  assert.equal(plainText(findBlockById(doc, 'l').items[0].runs), 'Inner item, edited');
  assert.equal(findBlockById(doc, 'k').code, 'let b;');
  assert.equal(plainText(findBlockById(doc, 'deep').runs), 'Deeper');
});

test('a text too long for one field shows whole, and says how to edit it; a paragraph splits into several', async () => {
  const words = '极限描述函数在自变量趋近某个值时的走向。'.repeat(1200);
  const { source, screen, settle } = await liveDoc([paragraph(words, { id: 'p' }), paragraph('Short.', { id: 'q' })]);
  assert.equal(screen.queryAll(n => n.tag === 'text' && (n.text ?? '').includes('极限')).map(n => n.text).join(''), words);
  screen.press(openerOf(screen, 'p'));
  await settle();
  assert.equal(openAreas(screen).length, 0);
  assert.ok(hasText(screen, 'This text is too long to edit in one field'));
  assert.ok(hasText(screen, 'Edit as Markdown'));
  pressText(screen, 'Split into paragraphs');
  await settle();
  const { blocks } = source.getState().doc;
  assert.ok(blocks.length > 2);
  assert.equal(blocks.slice(0, -1).map(b => plainText(b.runs)).join(''), words);
  assert.equal(source.getState().history.length, 1);
  assert.ok(only(screen).props.inputValue.startsWith('极限'));
});

// ---------------------------------------------------------------------------------------------
// Suggestions: what each would do, taken whole or in part.

test('a suggestion shows each change as the document would read, and can be taken in part; undo brings the part back', async () => {
  const source = createJinshuSource({ key: 'w3', defaultDoc: lessonDoc() });
  const { screen, settle } = await mountLive(source);
  await toolsOver({ w3: source }).edit({
    key: 'w3', mode: 'suggest', note: 'Tidy up', ops: [
      { op: 'edit', id: 'p1', find: 'First', replace: 'Opening' },
      { op: 'delete', id: 'p3' },
      { op: 'insert', at: { after: 'p2' }, blocks: [{ type: 'paragraph', runs: [{ text: 'Brand new.' }] }] },
    ],
  });
  await settle();
  const [waiting] = suggestionsOf(source);
  assert.equal(waiting.changes.length, 3);
  for (const text of ['Tidy up', 'Opening', 'Removed', 'Added', 'Brand new.']) assert.ok(hasText(screen, text), text);
  assert.ok(!screen.nodes.some(n => /\bp[13]\b|set-type|"op"/.test(n.text ?? '')), 'no ids or op names');
  assert.equal(labeled(screen, 'Accept this change').length, 3);
  screen.press(labeled(screen, 'Accept this change')[1]);
  await settle();
  assert.equal(findBlockById(source.getState().doc, 'p3'), undefined);
  assert.equal(textOf(source, 'p1'), 'First paragraph.', 'the others wait');
  assert.equal(labeled(screen, 'Accept this change').length, 2);
  screen.press(labeled(screen, 'Reject this change')[1]);
  await settle();
  assert.equal(labeled(screen, 'Accept this change').length, 0, 'a single change is left, with the whole card\'s buttons');
  screen.press(screen.queryAll(n => n.tag === 'button' && screen.queryAll(t => t.parent === n && t.text === 'Accept').length > 0).at(-1));
  await settle();
  assert.equal(textOf(source, 'p1'), 'Opening paragraph.');
  assert.deepEqual(source.getState().doc.blocks.map(b => b.id), ['h', 'p1', 'p2']);
  assert.equal(suggestionsOf(source).length, 0);
});

// ---------------------------------------------------------------------------------------------
// Where the document comes from: one the page holds, or a source named by its key.

const subjectPage = (body, first = '') => linked => `import { useLocal, useView } from '@lingxia/view';
import { JinshuDiff, JinshuEditor, JinshuProvider, JinshuView } from ${JSON.stringify(`${linked}/src/index`)};
import { applyOps, createDocument, paragraph, plainText } from ${JSON.stringify(`${linked}/src/schema/index`)};
const held = createDocument({ blocks: [paragraph('Held by the page.', { id: 'p2' })] });
export function render() {
  const { actions } = useView();
  const doc = useLocal<any>(held);
  ${first}
  return <page>{actions?.syncDoc ? ${body} : <view />}</page>;
}
`;

test('a document the page holds is the one shown and edited under a provider; a key beside it reads the provider\'s source', async () => {
  const source = createJinshuSource({ key: 'w3', defaultDoc: lessonDoc() });
  const opened = [];
  const channels = { syncDoc: (params, channel) => (opened.push(`${params.role} ${params.doc}`), serveOn(source, params, channel)) };
  const mount = async body => {
    opened.length = 0;
    const screen = await renderPage(subjectPage(`<JinshuProvider channel={actions.syncDoc}><view>${body}</view></JinshuProvider>`), { env: desk, channels });
    await screen.settle();
    return screen;
  };

  const reader = await mount('<JinshuView doc={doc.value} />');
  assert.ok(hasText(reader, 'Held by the page.'));
  assert.deepEqual(opened, [], 'no source is opened');

  const editor = await mount("<text>{'doc:' + plainText(doc.value.blocks[0].runs)}</text><JinshuEditor doc={doc.value} onChange={next => doc.set(next)} confirmLeave={false} />");
  assert.ok(hasText(editor, 'Held by the page.'));
  assert.deepEqual(opened, [], 'no source is opened');
  const page = { screen: editor, settle: () => editor.settle() };
  await typeIn(page, 'p2', 'Changed in the page.');
  editor.key(paragraphField(editor), 'Escape');
  await page.settle();
  assert.ok(hasText(editor, 'doc:Changed in the page.'), 'the edit comes back to the page');

  const live = await mount('<JinshuView docKey="w3" /><JinshuEditor docKey="w3" confirmLeave={false} />');
  assert.deepEqual([...opened].sort(), ['editor w3', 'reader w3']);
  assert.ok(hasText(live, 'Second paragraph.'));
});

test('null is a document still on its way: placeholders in the reader, the editor and the diff, then the document', async () => {
  const bodies = {
    JinshuView: '<JinshuView doc={shown.value ? held : null} />',
    JinshuEditor: '<JinshuEditor doc={shown.value ? held : null} onChange={() => {}} confirmLeave={false} />',
    JinshuDiff: '<JinshuDiff before={held} after={shown.value ? createDocument({ blocks: [paragraph("Held by the page.", { id: "p2" }), paragraph("Added.", { id: "p3" })] }) : null} />',
  };
  for (const [name, body] of Object.entries(bodies)) {
    const screen = await renderPage(subjectPage(`<view><button aria-label="Arrive" onClick={() => shown.set(true)}><text>Arrive</text></button>${body}</view>`, 'const shown = useLocal(false);'), { env: desk, channels: { syncDoc: () => {} } });
    await screen.settle();
    const waits = () => screen.queryAll(n => labelOf(n) === 'Loading document…').length;
    assert.equal(waits(), 1, name);
    screen.press(byLabel(screen, 'Arrive'));
    await screen.settle();
    assert.equal(waits(), 0, name);
    assert.ok(hasText(screen, name === 'JinshuDiff' ? '1 change' : 'Held by the page.'), name);
  }
});

test('a key with no channel around it says what to pass', async () => {
  for (const body of ['<JinshuView docKey="w3" />', '<JinshuEditor docKey="w3" />'])
    await assert.rejects(async () => {
      const screen = await renderPage(subjectPage(body), { env: desk, channels: { syncDoc: () => {} } });
      await screen.settle();
    }, /JinshuProvider channel=/);
});

test('block actions: with no pointer to hover, every kind of block can be moved, duplicated and deleted, alone and inside a callout, on a phone, a tablet and in a narrow window', async () => {
  const each = prefix => {
    const id = kind => `${prefix}-${kind}`;
    return [
      paragraph('Words', { id: id('paragraph') }), heading(2, 'Title', { id: id('heading') }), mathBlock('a^2', { id: id('math') }), codeBlock('let a;', { id: id('code'), language: 'ts' }),
      list('bullet', [listItem('Item', { id: id('item') })], { id: id('list') }), quote([paragraph('Said', { id: id('said') })], { id: id('quote') }), table(['A'], [['1']], { id: id('table') }),
      image('https://example.com/i.png', { alt: 'Figure', id: id('image') }), { id: id('divider'), type: 'divider' },
    ];
  };
  const kindsOf = ['paragraph', 'heading', 'math', 'code', 'list', 'quote', 'table', 'image', 'divider'];
  const envs = { phone, tablet: { pointer: 'coarse', sizeClass: 'regular', viewport: { width: 1024, height: 768 } }, narrow: { pointer: 'fine', sizeClass: 'compact', viewport: { width: 420, height: 800 } } };
  const pressLast = (screen, text) => {
    let entry = screen.queryAll(n => n.text === text).at(-1);
    while (entry.tag !== 'button') entry = entry.parent;
    screen.press(entry);
  };
  for (const [name, env] of Object.entries(envs)) {
    for (const prefix of ['top', 'in']) {
      const blocks = prefix === 'top' ? each('top') : [callout('info', each('in'), { id: 'box' })];
      const { source, screen, settle } = await liveDoc([paragraph('First', { id: 'first' }), ...blocks, paragraph('Last', { id: 'last' })], env);
      const siblings = () => (prefix === 'top' ? source.getState().doc.blocks : findBlockById(source.getState().doc, 'box').blocks);
      for (const kind of kindsOf) {
        const what = `${name}, ${prefix}: ${kind}`;
        const id = `${prefix}-${kind}`;
        // A press anywhere on it, on the first thing in it that takes one.
        const root = screen.queryAll(n => String(n.props.elementId ?? '').endsWith(`-b-${id}`))[0];
        assert.ok(root, `${what} is drawn`);
        let target;
        for (let at = root; at && !target; at = at.parent) target = findIn(at, n => n.tag === 'button' && !n.props.ariaHasPopup)[0];
        screen.press(target);
        await settle();
        const before = siblings().length;
        const button = labeled(screen, 'Block actions')[0] ?? labeled(screen, 'More')[0];
        assert.ok(button, `${what}: its actions show`);
        screen.press(button);
        await settle();
        // The caret is in the quote's paragraph, whose menu holds the quote's.
        if (kind === 'quote') {
          pressLast(screen, 'Whole quote');
          await settle();
        }
        // The first and the last can move one way only.
        const says = word => screen.nodes.some(n => word.test(n.text ?? '') || word.test(labelOf(n) ?? ''));
        for (const word of [/^Move (up|down)/, /^Duplicate block/, /^Delete/]) assert.ok(says(word), `${what}: ${word}`);
        pressLast(screen, 'Duplicate block');
        await settle();
        assert.equal(siblings().length, before + 1, `${what}: duplicated`);
        source.undo();
        await settle();
      }
    }
  }
});

test('code: Tab indents the selected lines and Shift+Tab takes it back, Enter keeps the depth, and the caret stays in the field', async () => {
  const { source, screen, settle } = await liveDoc([codeBlock('if (a) {\nb();', { id: 'k', language: 'ts' })]);
  screen.press(byLabel(screen, 'Edit code'));
  await settle();
  const code = () => byLabel(screen, 'Code');
  const press = async (key, start, end = start) => {
    screen.key(code(), key, { selection: { start, end } });
    await settle();
    return code().props.inputValue;
  };
  assert.equal(await press('Tab', 9, 12), 'if (a) {\n  b();');
  assert.equal(await press('Shift+Tab', 11, 14), 'if (a) {\nb();');
  assert.equal(await press('Tab', 9), 'if (a) {\n  b();');
  assert.equal(await press('Enter', 15), 'if (a) {\n  b();\n  ');
  screen.key(code(), 'Escape');
  await settle();
  assert.equal(findBlockById(source.getState().doc, 'k').code, 'if (a) {\n  b();\n  ');
});

test('code: what is typed after someone changed the open block goes in on top of their change', async () => {
  const { source, screen, settle } = await liveDoc([codeBlock('one();', { id: 'k', language: 'ts' }), paragraph('After.', { id: 'p' })]);
  screen.press(byLabel(screen, 'Edit code'));
  await settle();
  peerApply(source, [{ op: 'update', id: 'k', attributes: { filename: 'a.ts' } }, { op: 'edit', id: 'k', find: 'one', replace: 'two' }]);
  await settle();
  screen.type(byLabel(screen, 'Code'), `${byLabel(screen, 'Code').props.inputValue} three();`);
  await settle();
  screen.press(openerOf(screen, 'p'));
  await settle();
  assert.equal(findBlockById(source.getState().doc, 'k').code, 'two(); three();');
  assert.ok(!hasText(screen, 'Copy the text'));
});

test('a formula being edited is drawn as it is typed, and shown as LaTeX once it is too large to draw', async () => {
  const { screen, settle } = await liveDoc([mathBlock('x^2', { id: 'm' })]);
  screen.press(openerOf(screen, 'm'));
  await settle();
  const preview = async latex => {
    screen.type(byLabel(screen, 'Edit equation'), latex);
    await settle();
    return hasText(screen, latex) ? 'as LaTeX' : 'drawn';
  };
  const terms = count => Array.from({ length: count }, (_, i) => `x_{${i}}^2`).join('+');
  assert.deepEqual([await preview('y^3'), await preview(terms(400))], ['drawn', 'as LaTeX']);
});

test('a suggestion of many changes draws them all in one card', async () => {
  const source = createJinshuSource({ key: 'w3', defaultDoc: createDocument({ blocks: Array.from({ length: 90 }, (_, i) => paragraph(`Line ${i}.`, { id: `n${i}` })) }) });
  const { screen, settle } = await mountLive(source);
  await toolsOver({ w3: source }).edit({ key: 'w3', mode: 'suggest', ops: Array.from({ length: 80 }, (_, i) => ({ op: 'edit', id: `n${i}`, find: 'Line', replace: 'Row' })) });
  await settle();
  assert.ok(labeled(screen, 'Accept this change').length > 0);
  assert.equal(suggestionsOf(source).length, 1);
});

test('every refused text is kept, in order, each to copy, put back or let go, and none counts as saved', async () => {
  const source = createJinshuSource({ key: 'w3', defaultDoc: lessonDoc(), defaultVersion: 'v1', save: async () => ({ status: 'saved', version: 'v2' }) });
  const page = await mountLive(source, desk, 'confirmLeave');
  const { screen, settle } = page;
  const refuse = async (id, mine, find) => {
    await typeIn(page, id, mine);
    applyBatch(source, { batchId: `x-${id}`, origin: you, base: source.getState().revision, ops: [{ op: 'edit', id, find, replace: 'Their' }] });
    await settle();
    screen.key(paragraphField(screen), 'Escape');
    await settle();
  };
  await refuse('p1', 'Mine for one.', 'First');
  await refuse('p2', 'Mine for two.', 'Second');
  await refuse('p3', 'Mine for three.', 'Third');
  await saved(source, settle);
  await settle();
  for (const [at, words] of ['Mine for one.', 'Mine for two.', 'Mine for three.', 'Mine for one.', 'Mine for two.'].entries()) {
    if (at > 0) screen.press(byLabel(screen, 'Next item'));
    await settle();
    assert.ok(hasText(screen, `${(at % 3) + 1} of 3`));
    assert.deepEqual(screen.queryAll(n => n.tag === 'text' && /^Mine for/.test(n.text ?? '')).map(n => n.text), [words]);
    assert.ok(hasText(screen, 'Copy the text'));
  }
  assert.ok(!hasText(screen, 'Saved'), 'the document is, these are not');

  pressText(screen, 'Insert below');
  await settle();
  const blocks = source.getState().doc.blocks;
  assert.equal(plainText(blocks[blocks.findIndex(b => b.id === 'p2') + 1].runs), 'Mine for two.', 'below its own block');
  assert.ok(hasText(screen, '2 of 2') && hasText(screen, 'Mine for three.'), 'what follows it');
  screen.requestLeave('back');
  await settle();
  assert.ok(hasText(screen, 'You have unsaved changes'), 'two are left, so leaving asks');
});

test('text refused by a document that became read-only is still there to copy, with no button that does nothing', async () => {
  let readOnly = false;
  const source = createJinshuSource({ key: 'w3', load: async () => ({ doc: lessonDoc(), version: readOnly ? 'v2' : 'v1', readOnly }), getVersion: async () => ({ version: readOnly ? 'v2' : 'v1', readOnly }) });
  await loadFirst(source);
  const page = await mountLive(source, desk, 'confirmLeave');
  const { screen, settle } = page;
  await typeIn(page, 'p2', 'Typed before the lock.');
  readOnly = true;
  await source.refresh();
  await settle();
  assert.ok(hasText(screen, 'Typed before the lock.'));
  assert.ok(!hasText(screen, 'Insert below'));
  screen.requestLeave('back');
  await settle();
  assert.ok(hasText(screen, 'You have unsaved changes'), 'leaving would lose it');
});

test('an outdated suggestion shows the words it was made for and what it wanted, never pieces of the new text', async () => {
  for (const op of [{ op: 'edit', id: 'p2', find: 'Second paragraph', replace: 'Closing words' }, { op: 'replace', id: 'p2', blocks: [paragraph('Closing words here.')] }]) {
    const source = createJinshuSource({ key: 'w3', defaultDoc: lessonDoc() });
    const { screen, settle } = await mountLive(source);
    await toolsOver({ w3: source }).edit({ key: 'w3', mode: 'suggest', ops: [op] });
    applyBatch(source, { batchId: 'mine', origin: you, base: source.getState().revision, ops: [{ op: 'text', target: { blockId: 'p2' }, from: 0, to: 6, insert: [{ text: 'Wholly rewritten' }] }] });
    await settle();
    assert.equal(suggestionsOf(source)[0].status, 'outdated');
    const words = screen.queryAll(n => n.tag === 'text' || n.tag === 'span').map(n => n.text ?? '').join('|');
    assert.match(words, /Second/, op.op);
    assert.match(words, /Closing words/, op.op);
    assert.equal(words.split('Wholly rewritten').length - 1, screen.queryAll(n => n.text === 'Wholly rewritten paragraph.').length, `${op.op}: the new text is in the document only`);
    assert.ok(!hasText(screen, 'This suggestion no longer fits your text'));
  }
});

test('a suggestion made of text edits sits under its block', async () => {
  const source = createJinshuSource({ key: 'w3', defaultDoc: lessonDoc() });
  const { screen, settle } = await mountLive(source);
  await toolsOver({ w3: source }).edit({ key: 'w3', mode: 'suggest', ops: [{ op: 'edit', id: 'p2', find: 'Second', replace: 'Next' }, { op: 'edit', id: 'p3', find: 'Third', replace: 'Last' }] });
  await settle();
  assert.ok(hasText(screen, 'View'), 'its place is known');
});

test('writing that broke off says so, with what was kept or that nothing was', async () => {
  const source = createJinshuSource({ key: 'w3', defaultDoc: lessonDoc() });
  const { screen, settle } = await mountLive(source);
  const agent = agentAs(source, { kind: 'agent', id: 'codex', label: 'Codex' });
  agent.read();
  const cut = async (...pieces) => {
    const stream = agent.stream({ at: { end: 'doc' }, mode: 'direct' });
    for (const piece of pieces) stream.push(piece);
    stream.finish();
    await settle();
  };
  await cut('<p>Kept words.</p>', '<p>Hal');
  await stepTo(screen, settle, 'Codex stopped before it had finished');
  assert.ok(hasText(screen, 'What it had written is waiting as a suggestion.'));
  assert.ok(hasText(screen, 'Kept words.'));
  source.answerSuggestion(suggestionsOf(source)[0].id, 'reject');
  await settle();
  assert.ok(!hasText(screen, 'Codex stopped before it had finished'), 'answered');
  await cut('<p');
  assert.ok(hasText(screen, 'Codex stopped before it had finished'));
  assert.ok(hasText(screen, 'Nothing it wrote could be used.'));
  screen.press(byLabel(screen, 'Dismiss'));
  await settle();
  assert.ok(!hasText(screen, 'Codex stopped before it had finished'));
});

test('a document from a newer version opens to read, and says why it cannot be edited', async () => {
  const newer = { ...lessonDoc(), version: 9 };
  const source = createJinshuSource({ key: 'w3', defaultDoc: newer, save: async () => ({ status: 'saved', version: 'v2' }), saveAs: async () => ({ status: 'saved' }) });
  const live = await mountLive(source);
  const held = await renderPage(
    linked => `import { JinshuEditor } from ${JSON.stringify(`${linked}/src/JinshuEditor/JinshuEditor`)};
const doc = JSON.parse(${JSON.stringify(JSON.stringify(newer))});
export function render() {
  return <page><JinshuEditor doc={doc} onChange={() => {}} /></page>;
}
`,
    { env: desk },
  );
  for (const screen of [live.screen, held]) {
    assert.ok(hasText(screen, 'First paragraph.'));
    assert.ok(hasText(screen, 'This document was made with a newer version of the app'));
    assert.ok(!hasLabel(screen, 'Edit paragraph'));
    assert.ok(!hasText(screen, 'Save as…'), 'a copy would lose what this version does not know');
  }
});

test('the conflict says Undo brings yours back, and its comparison names yours and theirs', async () => {
  const rewritten = 'Nothing of what was here before remains in this one, not a single word.';
  const theirs = { ...lessonDoc(), title: 'A title of theirs', blocks: lessonDoc().blocks.map(b => (b.id === 'p1' ? paragraph(rewritten, { id: 'p1' }) : b)) };
  const source = createJinshuSource({ key: 'w3', defaultDoc: lessonDoc(), defaultVersion: 'v1', save: async () => ({ status: 'conflict', remoteDoc: theirs, remoteVersion: 'v2' }) });
  const page = await mountLive(source);
  const { screen, settle } = page;
  await typeIn(page, 'p3', 'Third, mine.');
  screen.key(paragraphField(screen), 'Escape');
  await settle();
  await saved(source, settle);
  await settle();
  assert.ok(hasText(screen, 'If you use the saved version, Undo brings yours back.'));
  pressText(screen, 'Compare');
  await settle();
  assert.ok(hasText(screen, 'Yours') && hasText(screen, 'Saved'));
  assert.ok(hasText(screen, 'Title') && hasText(screen, 'A title of theirs'), 'a changed title is among the changes');
  assert.ok(!hasText(screen, 'Before') && !hasText(screen, 'After'));
});

/** Cuts the selected blocks as the system does, then pastes what it took; returns the texts of the document. */
const cutAndPaste = async ({ source, screen, settle }) => {
  screen.cut(pickField(screen));
  await settle();
  screen.paste(gapField(screen) ?? only(screen), screen.clipboard.at(-1));
  await settle();
  return textsOf(source);
};

test('what the keyboard cuts is what the document says now: after an undo by key and by button, and after an agent\'s change', async () => {
  const threeLines = () => [paragraph('one', { id: 'a' }), paragraph('two', { id: 'b' }), paragraph('three', { id: 'c' })];
  const pickChanged = async () => {
    const page = await liveDoc(threeLines());
    const { screen, settle } = page;
    screen.press(openerOf(screen, 'b'));
    await settle();
    screen.type(only(screen), 'two WRONG');
    await settle();
    screen.key(only(screen), 'Escape');
    await settle();
      await settle();
    return page;
  };
  const byKey = await pickChanged();
  byKey.screen.key(pickField(byKey.screen), 'Mod+Shift+ArrowUp');
  await byKey.settle();
  byKey.screen.undo(pickField(byKey.screen));
  await byKey.settle();
  assert.deepEqual(textsOf(byKey.source), ['one', 'two WRONG', 'three'], 'the move is undone');
  byKey.screen.undo(pickField(byKey.screen));
  await byKey.settle();
  assert.deepEqual(textsOf(byKey.source), ['one', 'two', 'three'], 'then the words');
  assert.deepEqual(await cutAndPaste(byKey), ['one', 'two', 'three']);

  const byButton = await pickChanged();
  byButton.screen.press(byLabel(byButton.screen, 'Undo'));
  await byButton.settle();
  assert.equal(heldText(byButton.screen), 'two');
  byButton.screen.press(byLabel(byButton.screen, 'Redo'));
  await byButton.settle();
  assert.deepEqual(await cutAndPaste(byButton), ['one', 'two WRONG', 'three']);

  const byAgent = await liveDoc([...threeLines(), table(['Head'], [['old']], { id: 't' })]);
  const { source, screen, settle } = byAgent;
  screen.press(openerOf(screen, 'b'));
  await settle();
  screen.key(only(screen), 'Escape');
  await settle();
  await settle();
  agentApply(source, [{ op: 'edit', id: 'b', find: 'two', replace: 'AGENT' }]);
  await settle();
  assert.deepEqual((await cutAndPaste(byAgent)).slice(0, 3), ['one', 'AGENT', 'three']);
});

test('an object selected whole gives the keyboard what it holds now', async () => {
  const { source, screen, settle } = await liveDoc([paragraph('one', { id: 'a' }), table(['Head'], [['old']], { id: 't' }), paragraph('z', { id: 'z' })]);
  screen.press(openerOf(screen, 'z'));
  await settle();
  screen.key(only(screen), 'Backspace', { selection: { start: 0, end: 0 } });
  await settle();
  const held = () => screen.queryAll(n => n.tag === 'textarea' && labelOf(n) === 'Table: Head')[0];
  await settle();
  agentApply(source, [{ op: 'text', target: { blockId: 't', field: { cell: [findBlockById(source.getState().doc, 't').rows[1].id, 0] } }, from: 0, to: 3, insert: [run('new')] }]);
  await settle();
  screen.copy(held());
  assert.match(screen.clipboard.at(-1).text, /\| new \|/);
});

test('every way into a code block puts the caret in its text', async () => {
  const mount = env => liveDoc([paragraph('top', { id: 't' }), codeBlock('let a;', { id: 'k', language: 'ts' }), paragraph('after', { id: 'p' })], env);
  const code = screen => screen.queryAll(n => n.tag === 'textarea' && labelOf(n) === 'Code')[0];
  const caretIn = (screen, at, way) => {
    assert.ok(code(screen), `${way}: open`);
    assert.deepEqual(selected(code(screen)), [at, at], way);
    assert.equal(code(screen).props.focusRequest ?? code(screen).props.autoFocus, 1, `${way}: the keys are in it`);
  };
  const phoneScreen = { pointer: 'coarse', sizeClass: 'compact', viewport: { width: 390, height: 844 } };
  for (const env of [desk, phoneScreen]) {
    const { screen, settle } = await mount(env);
    screen.press(openerOf(screen, 'p'));
    await settle();
    screen.key(only(screen), 'Backspace', { selection: { start: 0, end: 0 } });
    await settle();
    caretIn(screen, 6, `Backspace after it, ${env.pointer}`);
  }
  const { source, screen, settle } = await mount(desk);
  screen.press(openerOf(screen, 'p'));
  await settle();
  screen.key(only(screen), 'Escape');
  await settle();
  screen.key(pickField(screen), 'ArrowUp');
  await settle();
  screen.key(pickField(screen), 'Enter');
  await settle();
  caretIn(screen, 6, 'Enter on it, selected');
  screen.key(code(screen), 'Escape');
  await settle();
  assert.ok(pickField(screen), 'Escape selects the block');
  screen.key(pickField(screen), 'Enter');
  await settle();
  caretIn(screen, 6, 'Escape, then Enter');

  // Its own words changed, then taken back from another block.
  screen.type(code(screen), 'let ab;');
  await settle();
  screen.press(openerOf(screen, 't'));
  await settle();
  screen.press(byLabel(screen, 'Undo'));
  await settle();
  assert.equal(findBlockById(source.getState().doc, 'k').code, 'let a;');
  caretIn(screen, 5, 'an undo of its words');
});

test('a deleted code block that Undo brings back has the caret, on a desktop and a phone', async () => {
  for (const env of [desk, { pointer: 'coarse', sizeClass: 'compact', viewport: { width: 390, height: 844 } }]) {
    const { source, screen, settle } = await liveDoc([paragraph('top', { id: 't' }), codeBlock('let a;', { id: 'k', language: 'ts' }), paragraph('after', { id: 'p' })], env);
    screen.press(openerOf(screen, 'p'));
    await settle();
    applyBatch(source, { batchId: 'own', origin: { kind: 'person', id: 'editor' }, base: source.getState().revision, ops: [{ op: 'delete', id: 'k' }] });
    await settle();
    screen.press(byLabel(screen, 'Undo'));
    await settle();
    const code = screen.queryAll(n => n.tag === 'textarea' && labelOf(n) === 'Code')[0];
    assert.ok(code, `open, ${env.pointer}`);
    assert.deepEqual(selected(code), [6, 6]);
  }
});

const revealsOf = screen => JSON.parse(screen.host.__lingxiaTakeReveals() || '[]').map(r => String(r.id ?? r));
const revealedBlocks = screen => revealsOf(screen).flatMap(id => /-r-(.+)$/.exec(id)?.[1] ?? []);
const longDoc = (...last) => [paragraph('top', { id: 'a' }), ...Array.from({ length: 30 }, (_, i) => paragraph(`line ${i}`, { id: `x${i}` })), ...last];

test('Undo and Redo bring what they changed on screen, with the caret in it', async () => {
  const page = await liveDoc(longDoc(paragraph('bottom', { id: 'z' })));
  const { source, screen, settle } = page;
  const press = async name => {
    revealsOf(screen);
    screen.press(byLabel(screen, name));
    await settle();
  };
  screen.press(openerOf(screen, 'z'));
  await settle();
  screen.type(only(screen), 'bottom, changed');
  await settle();
  screen.press(openerOf(screen, 'a'));
  await settle();
  await press('Undo');
  assert.equal(only(screen).props.inputValue, 'bottom');
  assert.deepEqual(selected(only(screen)), [6, 6]);
  assert.deepEqual(revealedBlocks(screen), ['z']);
  screen.key(only(screen), 'Escape');
  await settle();
  screen.key(pickField(screen), 'Escape');
  await settle();
  screen.blur(gapField(screen));
  await settle();
  assert.equal(openAreas(screen).length, 0);
  await press('Redo');
  assert.equal(only(screen).props.inputValue, 'bottom, changed', 'with nothing open too');
  assert.deepEqual(revealedBlocks(screen), ['z']);

  await press('Undo');
  assert.equal(only(screen).props.inputValue, 'bottom');
  assert.deepEqual(revealedBlocks(screen), [], 'with the caret in it, nothing moves');
  assert.equal(textOf(source, 'z'), 'bottom');
});

test('Undo of a block operation goes to the blocks it brought back or took away', async () => {
  const at = (screen, id) => screen.press(openerOf(screen, id));
  const grid = table(['one'], [['two']], { id: 't' });
  const cases = [
    ['deleted', [{ op: 'delete', id: 'z' }], ({ screen }) => assert.equal(only(screen).props.inputValue, 'bottom'), ['z']],
    ['turned into a heading', [{ op: 'replace', id: 'z', blocks: [heading(2, 'bottom', { id: 'z' })] }], ({ screen }) => assert.equal(labelOf(only(screen)), 'Edit paragraph'), ['z']],
    ['inserted', [{ op: 'insert', at: { after: 'z' }, blocks: [paragraph('new', { id: 'n' })] }], ({ screen }) => assert.equal(only(screen).props.inputValue, 'bottom'), ['z']],
    ['a table row deleted', [{ op: 'table-row', id: 't', action: 'delete', rowId: grid.rows[1].id }], ({ screen }) => assert.equal(only(screen).props.inputValue, 'two'), ['t']],
    ['a nested block deleted', [{ op: 'delete', id: 'q2' }], ({ screen }) => assert.equal(only(screen).props.inputValue, 'second'), ['q']],
    ['an item deleted', [{ op: 'delete', id: 'i2' }], ({ screen }) => assert.equal(only(screen).props.inputValue, 'item two'), ['l']],
  ];
  const last = () => [
    grid,
    quote([paragraph('first', { id: 'q1' }), paragraph('second', { id: 'q2' })], { id: 'q' }),
    list('bullet', [listItem('item one', { id: 'i1' }), listItem('item two', { id: 'i2' })], { id: 'l' }),
    paragraph('bottom', { id: 'z' }),
  ];
  for (const [what, ops, check, shown] of cases) {
    const page = await liveDoc(longDoc(...last()));
    const { source, screen, settle } = page;
    at(screen, 'a');
    await settle();
    const res = applyBatch(source, { batchId: 'own', origin: { kind: 'person', id: 'editor' }, base: source.getState().revision, ops });
    assert.deepEqual(res.problems.filter(p => p.severity === 'error'), [], what);
    await settle();
    revealsOf(screen);
    screen.press(byLabel(screen, 'Undo'));
    await settle();
    try {
      check(page);
    } catch (error) {
      error.message = `${what}: ${error.message}`;
      throw error;
    }
    // A row just put back is brought on screen once it is laid out.
    const [row] = shown.map(id => blockView(screen, id));
    if (row.props.onLayout) screen.layout(row, { width: 600, height: 40 });
    assert.deepEqual([...new Set(revealedBlocks(screen))], shown, what);
  }
});

test('Undo of blocks deleted by key has them selected again, so the next Undo by key goes on', async () => {
  const { source, screen, settle } = await liveDoc([paragraph('one', { id: 'a' }), paragraph('two', { id: 'b' }), paragraph('three', { id: 'c' }), paragraph('four', { id: 'd' })]);
  screen.press(openerOf(screen, 'b'));
  await settle();
  screen.key(only(screen), 'Escape');
  await settle();
  reach(screen, 1);
  await settle();
  await settle();
  removeHeld(screen);
  await settle();
  assert.deepEqual(textsOf(source), ['one', 'four']);
  screen.undo(gapField(screen));
  await settle();
  assert.deepEqual(textsOf(source), ['one', 'two', 'three', 'four']);
  assert.equal(heldText(screen), 'two\n\nthree');
});

test('on touch with no field open, Undo shows what it changed and leaves the keyboard down', async () => {
  const { source, screen, settle } = await liveDoc(longDoc(paragraph('bottom', { id: 'z' })), { pointer: 'coarse', sizeClass: 'compact', viewport: { width: 390, height: 844 } });
  applyBatch(source, { batchId: 'own', origin: { kind: 'person', id: 'editor' }, base: source.getState().revision, ops: [{ op: 'edit', id: 'z', find: 'bottom', replace: 'BOTTOM' }] });
  await settle();
  revealsOf(screen);
  screen.press(byLabel(screen, 'Undo'));
  await settle();
  assert.equal(openAreas(screen).length, 0);
  assert.deepEqual(revealedBlocks(screen), ['z']);
});

test('Undo while the title is open takes back the title, and leaving it does not write it again', async () => {
  const source = createJinshuSource({ key: 'w3', defaultDoc: lessonDoc() });
  const { screen, settle } = await mountLive(source);
  screen.press(byLabel(screen, 'Edit document title'));
  await settle();
  const title = () => screen.queryAll(n => labelOf(n) === 'Document title')[0];
  screen.type(title(), 'Week 4');
  await settle();
  screen.press(byLabel(screen, 'Undo'));
  await settle();
  assert.equal(source.getState().doc.title, 'Week 3');
  assert.equal(title().props.inputValue, 'Week 3');
  screen.press(openerOf(screen, 'p1'));
  await settle();
  assert.equal(source.getState().doc.title, 'Week 3');
});

test('Undo of a change that is on screen moves nothing, the caret going there all the same', async () => {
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
    { env: desk, channels: { syncDoc: (params, channel) => serveOn(source, params, channel) } },
  );
  await screen.settle();
  const rowId = id => screen.queryAll(n => String(n.props.elementId ?? n.props.id ?? '').endsWith(`-r-${id}`))[0].props.elementId;
  applyBatch(source, { batchId: 'own', origin: { kind: 'person', id: 'editor' }, base: source.getState().revision, ops: [{ op: 'edit', id: 'p2', find: 'Second', replace: 'Changed' }] });
  await screen.settle();
  for (const [shown, revealed] of [[['p1', 'p2'], []], [['h', 'p1'], ['p2']]]) {
    screen.visible(screen.getByTestId('scroll'), shown.map((id, at) => ({ id: rowId(id), ratio: 1, top: at * 60 })));
    screen.press(openerOf(screen, 'p1'));
    await screen.settle();
    revealsOf(screen);
    screen.press(byLabel(screen, revealed.length === 0 ? 'Undo' : 'Redo'));
    await screen.settle();
    assert.equal(only(screen).props.inputValue, revealed.length === 0 ? 'Second paragraph.' : 'Changed paragraph.');
    assert.deepEqual(revealedBlocks(screen), revealed);
  }
});

test('a document the page holds: the keyboard takes what the page made of the selected blocks', async () => {
  const screen = await renderPage(
    linked => `import { useLocal } from '@lingxia/view';
import { JinshuEditor } from ${JSON.stringify(`${linked}/src/JinshuEditor/JinshuEditor`)};
import { applyOps, createDocument, paragraph } from ${JSON.stringify(`${linked}/src/schema/index`)};
const doc = createDocument({ blocks: [paragraph('one', { id: 'a' }), paragraph('two', { id: 'b' })] });
export function render() {
  const held = useLocal(doc);
  const take = ops => held.set(applyOps(held.value, ops).doc);
  return <page>
    <button aria-label="Rewrite" onClick={() => take([{ op: 'edit', id: 'b', find: 'two', replace: 'PAGE' }])}><text>Rewrite</text></button>
    <JinshuEditor doc={held.value} onChange={next => held.set(next)} />
  </page>;
}
`,
    { env: desk },
  );
  await screen.settle();
  screen.press(openerOf(screen, 'b'));
  await screen.settle();
  screen.key(only(screen), 'Escape');
  await screen.settle();
  screen.press(byLabel(screen, 'Rewrite'));
  await screen.settle();
  assert.equal(heldText(screen), 'PAGE');
  screen.key(pickField(screen), 'Mod+D');
  await screen.settle();
  assert.equal(heldText(screen), 'PAGE');
});

/** ArrowDown with the caret at the end of the open field. */
const arrowDown = async ({ screen, settle }) => {
  const field = openAreas(screen).at(-1);
  const { length } = field.props.inputValue;
  if (labelOf(field) !== 'Image: A chart') screen.selectText(field, length, length, { line: 0, lineCount: 1 });
  await settle();
  screen.key(openAreas(screen).at(-1), 'ArrowDown', { selection: { start: length, end: length } });
  await settle();
};
const lastBlocks = () => [
  ['code', codeBlock('x', { id: 'k' }), 'Edit code'],
  ['table', table(['h'], [['a']], { id: 't' }), 'Edit row 1, column 1'],
  ['quote', quote([paragraph('q', { id: 'qq' })], { id: 'q' }), 'Edit paragraph: q'],
  ['callout', callout('tip', [paragraph('q', { id: 'qq' })], { id: 'q' }), 'Edit paragraph: q'],
  ['list', list('bullet', [listItem('q', { id: 'i' })], { id: 'l' }), 'Edit item 1'],
  ['math', mathBlock('x', { id: 'm' }), 'Edit equation'],
  ['details', details('s', [paragraph('q')], { id: 'd', defaultOpen: true }), 'Edit paragraph: q'],
  ['image', image('https://cdn.example/c.png', { alt: 'A chart', id: 'g' }), 'A chart'],
];

test('ArrowDown on the last line of a last block that is no text line starts a paragraph below; left empty, it was never there', async () => {
  for (const [kind, block, name] of lastBlocks()) {
    const page = await liveDoc([paragraph('top', { id: 'a' }), block]);
    const { source, screen, settle } = page;
    const { revision } = source.getState();
    screen.press(byLabel(screen, name));
    await settle();
    await arrowDown(page);
    assert.equal(labelOf(only(screen)), 'Edit paragraph', kind);
    assert.equal(only(screen).props.inputValue, '', kind);
    screen.selectText(only(screen), 0, 0, { line: 0, lineCount: 1 });
    screen.key(only(screen), kind === 'code' ? 'Backspace' : 'ArrowUp', { selection: { start: 0, end: 0 } });
    await settle();
    assert.equal(openAreas(screen).filter(n => labelOf(n) === 'Edit paragraph' && n.props.inputValue === '').length, 0, `${kind}: gone again`);
    assert.ok(openAreas(screen).length > 0, `${kind}: the keys are back in the block`);
    assert.deepEqual([source.getState().revision, source.getState().history.length, source.getState().doc.blocks.length], [revision, 0, 2], kind);
  }
  const text = await liveDoc([paragraph('top', { id: 'a' })]);
  text.screen.press(openerOf(text.screen, 'a'));
  await text.settle();
  await arrowDown(text);
  assert.equal(only(text.screen).props.inputValue, 'top', 'a text line goes on with Enter');
});

test('what is typed in the line below a last block goes in with it, as one step', async () => {
  const open = async () => {
    const page = await liveDoc([codeBlock('x', { id: 'k' })]);
    page.screen.press(byLabel(page.screen, 'Edit code'));
    await page.settle();
    await arrowDown(page);
    return page;
  };
  const typed = await open();
  await keyIn(typed, 'after');
  typed.screen.key(only(typed.screen), 'Escape');
  await typed.settle();
  assert.deepEqual(textsOf(typed.source), ['', 'after']);
  assert.equal(typed.source.getState().history.length, 1);
  typed.source.undo();
  assert.deepEqual(kinds(typed.source), ['code']);

  const made = await open();
  await keyIn(made, '- ');
  await keyIn(made, 'item');
  made.screen.press(byLabel(made.screen, 'Undo'));
  await made.settle();
  assert.deepEqual(kinds(made.source).slice(0, 1), ['code']);
  const listed = await open();
  await keyIn(listed, '- ');
  assert.equal(labelOf(only(listed.screen)), 'Edit item 1');
  await keyIn(listed, 'item');
  listed.screen.key(only(listed.screen), 'Escape');
  await listed.settle();
  assert.deepEqual(kinds(listed.source), ['code', 'list']);

  const split = await open();
  await keyIn(split, 'one');
  split.screen.key(only(split.screen), 'Enter', { selection: { start: 3, end: 3 } });
  await split.settle();
  assert.deepEqual(textsOf(split.source), ['', 'one', '']);
});

test('the line below a last block, in a document the page holds: nothing until something is typed, then one change', async () => {
  const told = [];
  const screen = await renderPage(
    linked => `import { useLocal, useView } from '@lingxia/view';
import { JinshuEditor } from ${JSON.stringify(`${linked}/src/JinshuEditor/JinshuEditor`)};
import { applyOps, createDocument, codeBlock } from ${JSON.stringify(`${linked}/src/schema/index`)};
const doc = createDocument({ blocks: [codeBlock('x', { id: 'k' })] });
export function render() {
  const { actions } = useView();
  const held = useLocal(doc);
  return <page><JinshuEditor doc={held.value} onOps={ops => void actions.told({ ops })} onChange={next => held.set(next)} /></page>;
}
`,
    { env: desk, actions: { told: async ({ ops }) => void told.push(ops.map(op => op.op)) } },
  );
  const page = { screen, settle: () => screen.settle() };
  await page.settle();
  screen.press(byLabel(screen, 'Edit code'));
  await page.settle();
  await arrowDown(page);
  assert.equal(labelOf(only(screen)), 'Edit paragraph');
  assert.deepEqual(told, []);
  await keyIn(page, 'after');
  screen.key(only(screen), 'Escape');
  await page.settle();
  assert.deepEqual(told, [['insert', 'text']]);
  assert.ok(hasText(screen, 'after'));
});

test('"Continue writing at the end" pressed and left empty adds nothing', async () => {
  const { source, screen, settle } = await liveDoc([paragraph('top', { id: 'a' })]);
  screen.press(byLabel(screen, 'Continue writing at the end'));
  await settle();
  assert.equal(only(screen).props.inputValue, '');
  screen.press(openerOf(screen, 'a'));
  await settle();
  assert.deepEqual([textsOf(source), source.getState().history.length], [['top'], 0]);
});

const caretOf = field => selected(field)[0];
/** The place in the text of the Markdown field whose caret was put somewhere: what is before it on its line. */
const beforeCaret = screen => {
  const field = sourceSections(screen).find(part => part.props.selectionRequest);
  assert.ok(field, 'the caret is in the text');
  return field.props.inputValue.slice(0, caretOf(field)).split('\n').pop();
};
const allKinds = () => [
  heading(2, 'Head', { id: 'h' }), paragraph('one line', { id: 'a' }), list('task', [listItem('first', { id: 'i1' }), listItem('second', { id: 'i2' })], { id: 'l' }),
  table(['Name', 'Size'], [['pen', 'small'], ['desk', 'large']], { id: 't' }), codeBlock('let a;\nlet b;', { id: 'k', language: 'ts' }), quote([paragraph('said', { id: 'q1' })], { id: 'q' }), paragraph('last', { id: 'z' }),
];

test('Markdown mode opens with the caret in the text of the block the person was in, and going back puts it in the block it was in', async () => {
  const markdown = () => createJinshuSource({ key: 'w3', format: 'markdown', defaultDoc: createDocument({ blocks: allKinds() }) });
  const cases = [
    ['Edit paragraph: one line', 3, 'one', 'Edit paragraph', 'one line'],
    ['Edit to-do 2, not done', 6, '- [ ] second', 'Edit to-do 2, not done', 'second'],
    ['Edit row 1, column 2', 2, '| pen | sm', 'Row 1, column 2', 'small'],
    ['Edit code', 10, 'let', 'Code', 'let a;\nlet b;'],
    ['Edit paragraph: said', 4, '> said', 'Edit paragraph', 'said'],
    ['Edit heading: Head', 0, '## ', 'Edit heading', 'Head'],
  ];
  for (const [name, caret, before, back, text] of cases) {
    const { screen, settle } = await mountLive(markdown());
    screen.press(byLabel(screen, name));
    await settle();
    const field = screen.queryAll(n => n.tag === 'textarea').at(-1);
    screen.selectText(field, caret, caret);
    await settle();
    screen.press(byLabel(screen, 'Edit as Markdown'));
    await settle();
    assert.equal(beforeCaret(screen), before, name);
    screen.press(byLabel(screen, 'Back to blocks'));
    await settle();
    const again = screen.queryAll(n => n.tag === 'textarea' && labelOf(n) === back)[0];
    assert.ok(again, `${name}: open again`);
    assert.deepEqual([again.props.inputValue, caretOf(again)], [text, caret], name);
  }

  const source = markdown();
  const { screen, settle } = await mountLive(source);
  screen.press(byLabel(screen, 'Edit as Markdown'));
  await settle();
  const [field] = sourceSections(screen);
  const next = `${field.props.inputValue.replace('one line', 'one long line').trimEnd()}\n\nnew at the end\n`;
  screen.type(field, next);
  screen.selectText(sourceSections(screen)[0], next.indexOf('at the end'), next.indexOf('at the end'));
  await settle();
  revealsOf(screen);
  screen.press(byLabel(screen, 'Back to blocks'));
  await settle();
  assert.equal(textsOf(source).at(-1), 'new at the end');
  assert.equal(only(screen).props.inputValue, 'new at the end', 'in a block that the text made');
  assert.equal(caretOf(only(screen)), 4);
  const row = blockView(screen, source.getState().doc.blocks.at(-1).id);
  screen.layout(row, { width: 600, height: 40 });
  assert.deepEqual(revealedBlocks(screen), [source.getState().doc.blocks.at(-1).id]);
});

test('Markdown mode of a long document opens at the part the person was in', async () => {
  const blocks = Array.from({ length: 160 }, (_, i) => paragraph(`Paragraph ${i}. ${'A limit describes where a function heads. '.repeat(20)}`.trim(), { id: `p${i}` }));
  const source = createJinshuSource({ key: 'w3', defaultDoc: createDocument({ blocks }) });
  const { screen, settle } = await mountLive(source, desk, SOURCE_TOOL);
  screen.press(openerOf(screen, 'p120'));
  await settle();
  screen.selectText(only(screen), 13, 13);
  await settle();
  screen.press(byLabel(screen, 'Edit as Markdown'));
  await settle();
  const marks = screen.queryAll(n => /-aim-/.test(String(n.props.elementId ?? '')));
  assert.equal(marks.length, 1, 'the list goes to that part');
  const at = Number(/-aim-([\d.]+)$/.exec(marks[0].props.elementId)[1]);
  assert.ok(at > 0.6 && at <= 0.75, `${at} of the way, for paragraph 120 of 160`);
});

test('Markdown mode of a document the page holds keeps the place too, and no place is made up where there was none', async () => {
  const screen = await renderPage(
    linked => `import { useLocal } from '@lingxia/view';
import { JinshuEditor } from ${JSON.stringify(`${linked}/src/JinshuEditor/JinshuEditor`)};
import { applyOps, createDocument, paragraph } from ${JSON.stringify(`${linked}/src/schema/index`)};
const doc = createDocument({ blocks: [paragraph('one', { id: 'a' }), paragraph('two', { id: 'b' })] });
export function render() {
  const held = useLocal(doc);
  return <page><JinshuEditor doc={held.value} format="markdown" onChange={next => held.set(next)} /></page>;
}
`,
    { env: desk },
  );
  await screen.settle();
  const press = async name => {
    screen.press(byLabel(screen, name));
    await screen.settle();
  };
  await press('Edit as Markdown');
  assert.equal(sourceSections(screen)[0].props.selectionRequest, undefined);
  await press('Back to blocks');
  assert.equal(openAreas(screen).length, 0);
  screen.press(openerOf(screen, 'b'));
  await screen.settle();
  screen.selectText(only(screen), 2, 2);
  await press('Edit as Markdown');
  assert.equal(beforeCaret(screen), 'tw');
  const [field] = sourceSections(screen);
  screen.type(field, field.props.inputValue.replace('one', 'one more'));
  screen.selectText(sourceSections(screen)[0], 8, 8);
  await screen.settle();
  await press('Back to blocks');
  assert.deepEqual([only(screen).props.inputValue, caretOf(only(screen))], ['one more', 8]);
});

test('Markdown mode of a document the page holds takes out no empty paragraph, and asks before it writes over what the page changed meanwhile', async () => {
  const screen = await renderPage(
    linked => `import { useLocal } from '@lingxia/view';
import { JinshuEditor } from ${JSON.stringify(`${linked}/src/JinshuEditor/JinshuEditor`)};
import { applyOps, createDocument, paragraph } from ${JSON.stringify(`${linked}/src/schema/index`)};
const doc = createDocument({ title: 'Plan', blocks: [paragraph('one', { id: 'a' }), paragraph('', { id: 'gap' }), paragraph('two', { id: 'b' }), paragraph('three', { id: 'c' })] });
const other = [{ op: 'edit', id: 'b', find: 'two', replace: 'from the page' }];
export function render() {
  const held = useLocal(doc);
  return <page>
    <text aria-label="held">{JSON.stringify(held.value.blocks.map(block => [block.id, block.runs.map(run => run.text).join('')]))}</text>
    <button aria-label="Change it" onClick={() => held.set(applyOps(held.value, other).doc)}><text>Change it</text></button>
    <JinshuEditor doc={held.value} tools={['markdown']} onChange={next => held.set(next)} />
  </page>;
}
`,
    { env: desk },
  );
  await screen.settle();
  const press = async name => {
    screen.press(byLabel(screen, name));
    await screen.settle();
  };
  const wordsOf = node => node.text ?? (node.children ?? []).map(wordsOf).join('');
  const held = () => JSON.parse(wordsOf(byLabel(screen, 'held')));
  const type = (was, now) => {
    const field = sourceSections(screen).find(({ props }) => props.inputValue.includes(was));
    screen.type(field, field.props.inputValue.replace(was, now));
  };
  await press('Edit as Markdown');
  type('one', 'one more');
  await press('Back to blocks');
  assert.deepEqual(held(), [['a', 'one more'], ['gap', ''], ['b', 'two'], ['c', 'three']]);
  await press('Edit as Markdown');
  type('two', 'mine');
  type('three', 'four');
  await press('Change it');
  await press('Back to blocks');
  assert.deepEqual(held().at(2), ['b', 'from the page'], 'nobody was asked');
  await press('Apply anyway');
  assert.deepEqual(held(), [['a', 'one more'], ['gap', ''], ['b', 'mine'], ['c', 'four']]);
});

const handset = { pointer: 'coarse', sizeClass: 'compact', viewport: { width: 390, height: 844 } };
const slate = { pointer: 'coarse', sizeClass: 'regular', viewport: { width: 1024, height: 1366 } };

test('touch: a code field has Done, and Indent and Outdent for the lines selected', async () => {
  for (const env of [handset, slate]) {
    const { source, screen, settle } = await liveDoc([codeBlock('a\nb', { id: 'k' }), paragraph('after', { id: 'z' })], env);
    const code = () => screen.queryAll(n => n.tag === 'textarea' && labelOf(n) === 'Code')[0];
    screen.press(byLabel(screen, 'Edit code'));
    await settle();
    screen.selectText(code(), 0, 3, { line: 0, lineCount: 2 });
    await settle();
    screen.press(byLabel(screen, 'Indent'));
    await settle();
    assert.equal(code().props.inputValue, '  a\n  b');
    screen.press(byLabel(screen, 'Outdent'));
    await settle();
    assert.equal(code().props.inputValue, 'a\nb');
    assert.ok(!hasLabel(screen, 'Bold'), 'no marks where code takes none');
    screen.press(byLabel(screen, 'Indent'));
    await settle();
    pressText(screen, 'Done');
    await settle();
    assert.equal(code(), undefined);
    assert.equal(source.getState().doc.blocks[0].code, '  a\n  b');
  }
  const desktop = await liveDoc([codeBlock('a', { id: 'k' })]);
  desktop.screen.press(byLabel(desktop.screen, 'Edit code'));
  await desktop.settle();
  assert.ok(!hasLabel(desktop.screen, 'Indent') && !hasText(desktop.screen, 'Done'), 'a keyboard has Tab and Escape');
});

test('touch: one tap above the keyboard indents a list item, another brings it out', async () => {
  const { source, screen, settle } = await liveDoc([list('bullet', [listItem('one', { id: 'i1' }), listItem('two', { id: 'i2' })], { id: 'l' })], handset);
  screen.press(byLabel(screen, 'Edit item 1'));
  await settle();
  assert.ok(isDisabled(byLabel(screen, 'Indent')) && isDisabled(byLabel(screen, 'Outdent')), 'the first item goes neither way');
  screen.press(byLabel(screen, 'Edit item 2'));
  await settle();
  screen.press(byLabel(screen, 'Indent'));
  await settle();
  assert.equal(source.getState().doc.blocks[0].items.length, 1);
  assert.equal(only(screen).props.inputValue, 'two', 'still open');
  screen.press(byLabel(screen, 'Outdent'));
  await settle();
  assert.equal(source.getState().doc.blocks[0].items.length, 2);
  assert.equal(only(screen).props.inputValue, 'two');
});

test('phone: Undo is there while a block is selected whole', async () => {
  const { source, screen, settle } = await liveDoc([paragraph('one', { id: 'a' }), { id: 'd', type: 'divider' }, paragraph('two', { id: 'b' })], handset);
  screen.press(byLabel(screen, 'Divider'));
  await settle();
  assert.ok(isDisabled(byLabel(screen, 'Undo')));
  applyBatch(source, { batchId: 'own', origin: { kind: 'person', id: 'editor' }, base: source.getState().revision, ops: [{ op: 'edit', id: 'a', find: 'one', replace: 'ONE' }] });
  await settle();
  assert.ok(selectionBar(screen));
  revealsOf(screen);
  screen.press(byLabel(screen, 'Undo'));
  await settle();
  assert.equal(textOf(source, 'a'), 'one');
  assert.deepEqual(revealedBlocks(screen), ['a']);
  assert.ok(selectionBar(screen), 'the selection stays');
});

const cellText = (source, id) => source.getState().doc.blocks.find(b => b.id === id).rows.map(row => row.cells.map(cell => plainText(cell.runs)).join('|')).join('\n');
const smallTable = () => table([['A'], ['B']].map(([text]) => [{ text }]), [[[{ text: 'one' }], [{ text: 'two' }]]], { id: 't' });

test('cells copied from a sheet and pasted into a cell fill the cells from there on, adding rows and columns, as one step', async () => {
  const html = '<table><tr><td>x</td><td><b>y</b></td></tr><tr><td>z</td><td></td></tr></table>';
  for (const event of [{ text: 'x\ty\nz\t', html }, { text: 'x\ty\nz\t' }]) {
    const { source, screen, settle } = await liveDoc([smallTable(), paragraph('after', { id: 'q' })]);
    const before = cellText(source, 't');
    screen.press(byLabel(screen, 'Edit row 1, column 2'));
    await settle();
    assert.equal(screen.paste(only(screen), event).prevented, true);
    await settle();
    assert.equal(cellText(source, 't'), 'A|B|\none|x|y\n|z|');
    if (event.html) assert.equal(source.getState().doc.blocks[0].rows[1].cells[2].runs[0].bold, true, 'marks stay');
    assert.equal(labelOf(only(screen)), 'Row 2, column 3', 'the caret is in the last cell filled');
    source.undo();
    await settle();
    assert.equal(cellText(source, 't'), before, 'one step');
  }
});

test('one cell, or text that is no range, still goes into the text of the cell; a range wider than a table may be stays out', async () => {
  const { source, screen, settle } = await liveDoc([smallTable()]);
  screen.press(byLabel(screen, 'Edit row 1, column 1'));
  await settle();
  screen.paste(only(screen), { text: 'a\nb', selection: { start: 3, end: 3 } });
  await settle();
  assert.equal(source.getState().doc.blocks[0].rows.length, 2);
  screen.paste(only(screen), { text: Array.from({ length: 101 }, (_, i) => `c${i}`).join('\t') });
  await settle();
  assert.ok(source.getState().doc.blocks[0].rows[0].cells.length <= 100);
});

test('pasted media whose address the app does not take is left out, and the rest goes in', async () => {
  const source = createJinshuSource({ key: 'w3', defaultDoc: createDocument({ blocks: [paragraph('', { id: 'p' })] }), allowedSrcSchemes: ['lx'] });
  const { screen, settle } = await mountLive(source);
  screen.press(openerOf(screen, 'p'));
  await settle();
  screen.paste(only(screen), { text: 'Kept\n\nToo', html: '<p>Kept</p><img src="https://example.com/a.png" alt="chart"><p>Too</p>' });
  await settle();
  const texts = JSON.stringify(source.getState().doc.blocks);
  assert.match(texts, /Kept.*Too/);
  assert.ok(!texts.includes('example.com'));
  assert.ok(!source.getState().doc.blocks.some(b => b.type === 'image'));
});

test('of two equal words, the one the person takes out goes: a suggestion for it goes with it, and one for the other stays there', async () => {
  const bold = { text: 'Yes', bold: true };
  const backspace = (screen, start, end = start) => screen.key(only(screen), 'Backspace', { selection: { start, end } });
  const select = to => screen => { screen.selectText(only(screen), 0, to); backspace(screen, 0, to); };
  const inText = runs => [paragraph(runs, { id: 'p' }), 'Edit paragraph', { blockId: 'p' }];
  for (const [what, [block, name, target], takeOut] of [
    ['selected', inText('Yes Yes'), select(4)],
    ['by Backspace', inText('Yes Yes'), screen => { screen.selectText(only(screen), 4); for (const at of [4, 3, 2, 1]) backspace(screen, at); }],
    ['by Delete', inText('Yes Yes'), screen => { screen.selectText(only(screen), 0); for (let i = 0; i < 4; i++) screen.type(only(screen), only(screen).props.inputValue.slice(1)); }],
    ['after more was typed', inText('Yes Yes'), screen => { keyIn({ screen, settle: () => {} }, '!'); select(4)(screen); }],
    ['bold', inText([bold, { text: ' ' }, bold]), select(8)],
    ['the line then broken', inText('Yes Yes'), screen => { select(4)(screen); screen.selectText(only(screen), 3); screen.key(only(screen), 'Enter', { selection: { start: 3, end: 3 } }); }],
    ['in an item', [list('bullet', [listItem('Yes Yes', { id: 'i' })], { id: 'l' }), 'Edit item 1', { blockId: 'i' }], select(4)],
    ['in a title', [callout('info', [paragraph('Text')], { id: 'c', title: 'Yes Yes' }), 'Callout title', { blockId: 'c', field: 'title' }], select(4)],
  ]) for (const [from, left] of [[0, 'Yes'], [4, 'No']]) {
    const { source, screen, settle } = await liveDoc([block]);
    applyBatch(source, { batchId: 'ask', origin: { kind: 'agent', id: 'a' }, base: source.getState().revision, mode: 'suggest', ops: [{ op: 'text', target, from, to: from + 3, insert: [{ text: 'No' }] }] });
    screen.press(byLabel(screen, name));
    await settle();
    takeOut(screen);
    await settle();
    screen.key(only(screen), 'Escape');
    await settle();
    source.answerAllSuggestions('accept');
    const [now] = source.getState().doc.blocks;
    assert.equal(plainText(now.title ?? now.items?.[0].runs ?? now.runs).replace('!', ''), left, `${what}, a suggestion at ${from}`);
  }
});

test('a suggestion that would remove words written since says that, not that the text changed', async () => {
  const source = createJinshuSource({ key: 'w3', defaultDoc: lessonDoc() });
  const { screen, settle } = await mountLive(source);
  await toolsOver({ w3: source }).edit({ key: 'w3', mode: 'suggest', ops: [{ op: 'delete', id: 'p2' }] });
  applyBatch(source, { batchId: 'mine', origin: you, base: source.getState().revision, ops: [{ op: 'text', target: { blockId: 'p2' }, from: 0, to: 0, insert: [{ text: 'More. ' }] }] });
  await settle();
  assert.equal(suggestionsOf(source)[0].reason, 'newer-words');
  assert.ok(hasText(screen, 'Would remove words added since, reject only'));
  assert.ok(!hasText(screen, 'Text changed, reject only'));
});

test('Mod+U underlines and Mod+E makes code of the words selected', async () => {
  for (const [chord, mark] of [['Mod+U', 'underline'], ['Mod+E', 'code']]) {
    const { source, screen, settle } = await liveDoc([paragraph('one two', { id: 'p' })]);
    screen.press(openerOf(screen, 'p'));
    await settle();
    screen.selectText(only(screen), 0, 3, { line: 0, lineCount: 1 });
    await settle();
    assert.equal(screen.key(only(screen), chord).prevented, true, chord);
    screen.key(only(screen), 'Escape');
    await settle();
    assert.equal(source.getState().doc.blocks[0].runs[0][mark], true, chord);
  }
});

test('a clipboard refusal keeps every selected block and is reported after the attempt', async () => {
  const long = 'x'.repeat(40_000);
  const blocks = ['a', 'b', 'c'].map(id => paragraph(long, { id }));
  const refused = 'The clipboard refused the copy. Nothing was removed.';
  for (const env of [desk, handset]) {
    const { source, screen, settle } = await liveDoc(blocks, env);
    if (env === desk) {
      screen.press(openerOf(screen, 'a'));
      await settle();
      screen.key(only(screen), 'Escape');
      await settle();
      reach(screen, 1);
      await settle();
    } else {
      screen.press(openerOf(screen, 'a'));
      await settle();
      screen.press(byLabel(screen, 'Block actions'));
      await settle();
      pressText(screen, 'Select blocks');
      await settle();
      screen.press(labeled(screen, 'Select up to this block')[1]);
      await settle();
    }
    assert.ok(env === desk ? hasText(screen, '2 blocks selected') : labelOf(pickBar(screen).children[0]) === '2 blocks selected');
    assert.ok(!hasText(screen, refused), 'not before');
    screen.host.__lingxiaCopy = () => {
      queueMicrotask(() => screen.host.__lingxiaCopied(7, false));
      return 7;
    };
    if (env === desk) screen.cut(pickField(screen));
    else screen.press(byLabel(screen, 'Cut'));
    await settle();
    assert.ok(hasText(screen, refused), 'on trying');
    assert.equal(source.getState().doc.blocks.length, 3);
  }
});

test('history steps tell themselves apart by a few of their words', async () => {
  const page = await liveDoc([paragraph('Buy ', { id: 'p' }), paragraph('Second', { id: 'q' })]);
  const { source, screen, settle } = page;
  screen.press(openerOf(screen, 'p'));
  await settle();
  await keyIn(page, 'oat milk');
  screen.key(only(screen), 'Escape');
  await settle();
  applyBatch(source, { batchId: 'x', origin: { kind: 'person', id: 'other' }, base: source.getState().revision, ops: [{ op: 'delete', id: 'q', noteWord: { key: '@jinshu.note.delete' } }] });
  await settle();
  screen.press(byLabel(screen, 'History'));
  await settle();
  assert.ok(hasText(screen, 'Wrote “oat milk”'));
  assert.ok(screen.queryAll(n => /: “Second”$/.test(n.text ?? '')).length > 0, 'beside the step’s own note');
  assert.ok(!hasText(screen, 'Changed 1 block'));
});

/** Every comparison asked for is answered twice, with one of the other kind first. */
const crossed = source => ({
  ...source,
  serve: (params, channel) => serveOn(source, params, { ...channel, send: msg => {
    if (msg.t === 'comparison') channel.send({ t: 'comparison', ...(msg.of ? {} : { of: 'source' }) });
    return channel.send(msg);
  } }),
});
const adriftSource = async (changes = [{ op: 'edit', id: 'p2', find: 'Second', replace: 'Their' }], through = source => source) => {
  const source = createJinshuSource({ key: 'w3', defaultDoc: lessonDoc() });
  const page = await mountLive(through(source), desk, SOURCE_TOOL);
  const { screen, settle } = page;
  screen.press(byLabel(screen, 'Edit as Markdown'));
  await settle();
  applyBatch(source, { batchId: 'x', origin: you, base: source.getState().revision, ops: changes });
  const [field] = sourceSections(screen);
  screen.type(field, field.props.inputValue.replace('Second paragraph.', 'Mine.'));
  await settle();
  screen.press(byLabel(screen, 'Back to blocks'));
  await settle();
  return { source, ...page };
};

test('stale Markdown text: See changes shows what Apply anyway would change, and changes nothing itself', async () => {
  const { source, screen, settle } = await adriftSource([{ op: 'edit', id: 'p2', find: 'Second', replace: 'Their' }, { op: 'edit', id: 'p1', find: 'First', replace: 'Opening' }]);
  assert.ok(hasText(screen, 'These blocks changed while you were editing. Your Markdown is still here; applying it may replace the newer edits.'));
  const { revision } = source.getState();
  pressText(screen, 'See changes');
  await settle();
  assert.ok(hasText(screen, 'If you apply your text'));
  const words = screen.queryAll(n => n.tag === 'text' || n.tag === 'span').map(n => n.text ?? '').join('|');
  assert.match(words, /Their/);
  assert.match(words, /Mine\./);
  assert.ok(hasText(screen, '1 change'), 'what only others changed stays, so it is not told');
  assert.equal(source.getState().revision, revision);
  screen.press(byLabel(screen, 'Close'));
  await settle();
  assert.ok(!hasText(screen, 'If you apply your text'));
  pressText(screen, 'Apply anyway');
  await settle();
  assert.equal(textOf(source, 'p2'), 'Mine.');
  assert.equal(textOf(source, 'p1'), 'Opening paragraph.');
});

test('stale Markdown text: See changes offers the same two answers, and a comparison of the saved version never fills it', async () => {
  const { source, screen, settle } = await adriftSource(undefined, crossed);
  pressText(screen, 'See changes');
  await settle();
  assert.ok(hasText(screen, '1 change'));
  assert.ok(!hasText(screen, 'Compare with the saved version'));
  const answers = screen.queryAll(n => n.text === 'Discard my Markdown edits');
  assert.equal(answers.length, 2, 'in the dialog and behind it');
  let button = answers[1];
  while (button.tag !== 'button') button = button.parent;
  screen.press(button);
  await settle();
  assert.ok(!hasText(screen, 'If you apply your text'), 'closes with the text');
  assert.equal(textOf(source, 'p2'), 'Their paragraph.');
  assert.equal(sourceSections(screen).length, 0);
});

test('a save conflict is not filled by a comparison of the Markdown text', async () => {
  const theirs = { ...lessonDoc(), blocks: [paragraph('Their opening.', { id: 'p1' })] };
  const source = createJinshuSource({ key: 'w3', defaultDoc: lessonDoc(), defaultVersion: 'v1', save: async () => ({ status: 'conflict', remoteDoc: theirs, remoteVersion: 'v2' }) });
  const page = await mountLive(crossed(source));
  await typeIn(page, 'p3', 'Third, mine.');
  page.screen.key(paragraphField(page.screen), 'Escape');
  await page.settle();
  await saved(source, page.settle);
  await page.settle();
  pressText(page.screen, 'Compare');
  await page.settle();
  assert.ok(!hasText(page.screen, "The saved version couldn't be read."));
  assert.ok(hasText(page.screen, 'Their opening.'));
});

test('Escape in the empty line below a last block goes back to that block', async () => {
  const { source, screen, settle } = await liveDoc([paragraph('one', { id: 'p' }), codeBlock('x', { id: 'k' })]);
  screen.press(byLabel(screen, 'Edit code'));
  await settle();
  const code = () => screen.queryAll(n => n.tag === 'textarea' && labelOf(n) === 'Code')[0];
  screen.selectText(code(), 1, 1, { line: 0, lineCount: 1 });
  screen.key(code(), 'ArrowDown');
  await settle();
  assert.equal(only(screen).props.inputValue, '');
  screen.key(only(screen), 'Escape');
  await settle();
  assert.ok(hasText(screen, '1 block selected'));
  screen.key(pickField(screen), 'Enter');
  await settle();
  assert.ok(code(), 'the code is what was selected');
  assert.equal(source.getState().history.length, 0);
});

/** A list with a list in its second item, and a paragraph after it. */
const nestedList = () => [
  list('bullet', [
    listItem('one', { id: 'one' }),
    listItem('two', { id: 'two', blocks: [list('bullet', ['in1', 'in2', 'in3'].map(id => listItem(id, { id })), { id: 'in' })] }),
    listItem('three', { id: 'three' }),
    listItem('four', { id: 'four' }),
  ], { id: 'l' }),
  paragraph('after', { id: 'z' }),
];
const markdownOf = source => documentToMarkdown(source.getState().doc).text.trim();
/** Opens the field that says `text`, unless it is open. */
const openText = async ({ screen, settle }, text) => {
  let node = screen.getByText(text);
  while (node && node.tag !== 'button') node = node.parent;
  if (node) screen.press(node);
  await settle();
};
/** What the keys are with: the selected text, or the open field's in brackets. */
const atKeys = screen => (pickField(screen) ? heldText(screen) : gapField(screen) ? 'gap' : `[${only(screen).props.inputValue}]`);

test('a list item is a unit: with the caret in it or selected, what is done to it takes what it holds along and leaves the rest of the list as it was, and Undo brings it back', async () => {
  const NESTED = '  - in1\n  - in2\n  - in3';
  const start = `- one\n- two\n${NESTED}\n- three\n- four\n\nafter`;
  const reachDown = 1;
  const cases = [
    // [what, item, keys, document, what the keys are with after]
    ['select first', 'one', ['Escape'], start, '- one'],
    ['select one with a list in it', 'two', ['Escape'], start, `- two\n${NESTED}`],
    ['select nested', 'in2', ['Escape'], start, '- in2'],
    ['step out to the item around, then the list', 'in2', ['Escape', 'Escape', 'Escape'], start, start.replace('\n\nafter', '')],
    ['reach over items', 'two', ['Escape', reachDown], start, `- two\n${NESTED}\n- three`],
    ['reach past the end of a nested list', 'in3', ['Escape', reachDown], start, `- two\n${NESTED}\n- three`],
    ['reach past the end of the list', 'four', ['Escape', reachDown], start, `- one\n- two\n${NESTED}\n- three\n- four\n\nafter`],
    ['duplicate, open', 'two', ['Mod+D'], start.replace('- three', `- two\n${NESTED}\n- three`), '[two]'],
    ['duplicate, selected', 'four', ['Escape', 'Mod+D'], start.replace('- four', '- four\n- four'), '- four'],
    ['duplicate two nested', 'in1', ['Escape', reachDown, 'Mod+D'], start.replace('  - in2', '  - in2\n  - in1\n  - in2'), '- in1\n- in2'],
    ['delete first', 'one', ['Escape', 'delete'], start.replace('- one\n', ''), 'gap'],
    ['delete two at the end', 'three', ['Escape', reachDown, 'delete'], start.replace('- three\n- four\n', ''), 'gap'],
    ['delete all of a nested list', 'in1', ['Escape', reachDown, reachDown, 'delete'], start.replace(`${NESTED}\n`, ''), 'gap'],
    ['move two down', 'one', ['Escape', reachDown, 'Mod+Shift+ArrowDown'], `- three\n- one\n- two\n${NESTED}\n- four\n\nafter`, `- one\n- two\n${NESTED}`],
    ['move last up', 'four', ['Escape', 'Mod+Shift+ArrowUp'], `- one\n- two\n${NESTED}\n- four\n- three\n\nafter`, '- four'],
    ['indent two', 'three', ['Escape', reachDown, 'Tab'], `- one\n- two\n${NESTED}\n  - three\n  - four\n\nafter`, '- three\n- four'],
    ['outdent two', 'in1', ['Escape', reachDown, 'Shift+Tab'], '- one\n- two\n- in1\n- in2\n  - in3\n- three\n- four\n\nafter', '- in1\n- in2\n  - in3'],
    ['first to heading', 'one', ['Mod+2'], `## one\n\n- two\n${NESTED}\n- three\n- four\n\nafter`, '[one]'],
    ['middle to text, what it holds staying below it', 'two', ['Mod+0'], '- one\n\ntwo\n\n- in1\n- in2\n- in3\n\n* three\n* four\n\nafter', '[two]'],
    ['last to heading, selected', 'four', ['Escape', 'Mod+3'], `- one\n- two\n${NESTED}\n- three\n\n### four\n\nafter`, '### four'],
    ['nested to text, in its item', 'in2', ['Mod+0'], '- one\n- two\n  - in1\n\n  in2\n\n  - in3\n- three\n- four\n\nafter', '[in2]'],
    ['nested to heading, which no item holds, out of the list', 'in2', ['Mod+2'], '- one\n- two\n  - in1\n\n## in2\n\n- in3\n- three\n- four\n\nafter', '[in2]'],
  ];
  const wrong = [];
  const page = await liveDoc(nestedList());
  const { source, screen, settle } = page;
  for (const [what, item, keys, expected, held] of cases) {
    await openText(page, item);
    for (const key of keys) {
      if (key === 'delete') removeHeld(screen);
      else if (typeof key === 'number') reach(screen, key);
      else if (pickField(screen) || !screen.command(key)) screen.key(pickField(screen) ?? only(screen), key);
      await settle();
    }
    const now = markdownOf(source);
    const at = atKeys(screen);
    if (now !== expected || at !== held) wrong.push(`${what}\n${now}\n=> ${at}`);
    if (now === start) continue;
    screen.press(byLabel(screen, 'Undo'));
    await settle();
    if (markdownOf(source) !== start || source.getState().canUndo) wrong.push(`${what}: one Undo\n${markdownOf(source)}`);
  }
  assert.deepEqual(wrong, []);
});

test('list items turn into what the menu and the keys offer, alone or together, with the blocks they hold; only what would lose a tick or bold words is refused, and says so', async () => {
  const items = () => [
    list('task', [
      listItem('plain', { id: 'a', checked: false }),
      listItem('holds code', { id: 'b', checked: false, blocks: [codeBlock('x', { id: 'k', language: 'js' })] }),
      listItem([run('with '), run('bold', { bold: true })], { id: 'c', checked: false }),
      listItem('done', { id: 'd', checked: true }),
    ], { id: 'l' }),
  ];
  const start = '- [ ] plain\n- [ ] holds code\n\n  ```js\n  x\n  ```\n- [ ] with **bold**\n- [x] done';
  const page = await liveDoc(items());
  const { source, screen, settle } = page;
  assert.equal(markdownOf(source), start);
  const LOSES = 'Not possible without losing content';
  const cases = [
    // [items, kind, document]; one item is turned with the caret in it, two selected
    [['plain'], 'Quote', '> plain\n\n- [ ] holds code\n\n  ```js\n  x\n  ```\n- [ ] with **bold**\n- [x] done'],
    [['holds code'], 'Heading 1', '- [ ] plain\n\n# holds code\n\n```js\nx\n```\n\n- [ ] with **bold**\n- [x] done'],
    [['plain', 'holds code'], 'Callout', '> [!NOTE]\n> plain\n>\n> holds code\n>\n> ```js\n> x\n> ```\n\n- [ ] with **bold**\n- [x] done'],
    [['plain', 'holds code'], 'Numbered list', '1. plain\n2. holds code\n\n   ```js\n   x\n   ```\n\n- [ ] with **bold**\n- [x] done'],
    [['with '], 'Heading 2', null],
    [['done'], 'Text', null],
    // With the caret alone it is the whole list, and one of its items is done.
    [['plain'], 'Bulleted list', null],
  ];
  const wrong = [];
  for (const [[item, to], kind, expected] of cases) {
    await openText(page, item);
    if (to) {
      screen.key(only(screen), 'Escape');
      await settle();
      reach(screen, 1);
      await settle();
    }
    const opener = () => (to ? byLabel(screen, 'More actions') : screen.getByTestId('w3-turn-into'));
    screen.press(opener());
    await settle();
    const choice = screen.queryAll(n => n.tag === 'button' && /^menuitem/.test(n.props.role ?? '') && (labelOf(n) ?? '').startsWith(kind))[0];
    assert.ok(choice, `${kind} is offered`);
    if (isDisabled(choice) !== (expected === null)) wrong.push(`${item} to ${kind} is ${isDisabled(choice) ? 'off' : 'on'}`);
    if (!isDisabled(choice)) screen.press(choice);
    await settle();
    if (markdownOf(source) !== (expected ?? start)) wrong.push(`${item} to ${kind}\n${markdownOf(source)}`);
    if (expected === null) {
      screen.press(opener());
      await settle();
      continue;
    }
    screen.press(byLabel(screen, 'Undo'));
    await settle();
    if (markdownOf(source) !== start) wrong.push(`${item} to ${kind}: Undo\n${markdownOf(source)}`);
  }
  assert.deepEqual(wrong, []);
  await openText(page, 'with ');
  screen.key(only(screen), 'Mod+2');
  await settle();
  assert.ok(hasText(screen, LOSES), 'a key that cannot says why');
  await openText(page, 'plain');
  screen.key(only(screen), 'Mod+2');
  await settle();
  assert.ok(!hasText(screen, LOSES));
  assert.match(markdownOf(source), /^## plain/);
});

test('phone: items of a list are selected from an item\'s menu, a tap reaches to another item or past the list, and the bar indents and copies them', async () => {
  const page = await liveDoc(nestedList(), handset);
  const { source, screen, settle } = page;
  await openText(page, 'two');
  screen.press(byLabel(screen, 'Block actions'));
  await settle();
  pressText(screen, 'Select items');
  await settle();
  assert.equal(labelOf(pickBar(screen).children[0]), '1 item selected');
  /** The cover over the item or block that says `text`. */
  const tap = async text => {
    let node = screen.getByText(text);
    const cover = at => at.children?.find(child => child.tag === 'button' && /^Select up to/.test(labelOf(child) ?? ''));
    while (node && !cover(node)) node = node.parent;
    screen.press(cover(node));
    await settle();
  };
  assert.equal(labeled(screen, 'History').length, 0, 'the bar has the dock to itself');
  await tap('four');
  assert.equal(labelOf(pickBar(screen).children[0]), '3 items selected');
  await tap('three');
  assert.equal(labelOf(pickBar(screen).children[0]), '2 items selected');
  screen.press(byLabel(screen, 'More actions'));
  await settle();
  pressText(screen, 'Indent');
  await settle();
  assert.equal(markdownOf(source), '- one\n  - two\n    - in1\n    - in2\n    - in3\n  - three\n- four\n\nafter');
  assert.equal(labelOf(pickBar(screen).children[0]), '2 items selected', 'still selected');
  // An item of another level: from the first item around both.
  await openText(page, 'four');
  assert.equal(labelOf(pickBar(screen).children[0]), '2 items selected', 'the item that holds those selected, and the one tapped');
  screen.press(byLabel(screen, 'Copy'));
  await settle();
  assert.equal(screen.clipboard.at(-1).text, '- one\n  - two\n    - in1\n    - in2\n    - in3\n  - three\n- four');
  await tap('after');
  assert.equal(labelOf(pickBar(screen).children[0]), '2 blocks selected', 'the list and the text after it');
  screen.press(byLabel(screen, 'Clear selection'));
  await settle();
  assert.equal(labeled(screen, 'History').length, 1);
});

test('list items cut and pasted: below an item they join its list, among other blocks they are a list, with their ids when they come back', async () => {
  const page = await liveDoc(nestedList());
  const { source, screen, settle } = page;
  const start = markdownOf(source);
  await openText(page, 'two');
  screen.key(only(screen), 'Escape');
  await settle();
  const text = heldText(screen);
  const cutThere = async () => {
    screen.cut(pickField(screen));
    await settle();
  };
  await cutThere();
  screen.paste(gapField(screen), screen.clipboard.at(-1));
  await settle();
  assert.equal(markdownOf(source), start, 'back where it was');
  assert.deepEqual(source.getState().doc.blocks[0].items.map(item => item.id), ['one', 'two', 'three', 'four']);
  assert.equal(heldText(screen), text, 'and selected');
  await cutThere();
  screen.press(openerOf(screen, 'z'));
  await settle();
  screen.key(only(screen), 'Escape');
  await settle();
  screen.paste(pickField(screen), screen.clipboard.at(-1));
  await settle();
  assert.equal(markdownOf(source), `- one\n- three\n- four\n\nafter\n\n${text}`);
});

test('Undo and Redo of a move select what was moved, by key and by drag, and never what only made room for it', async () => {
  const { source, screen, settle } = await liveDoc(['a', 'b', 'c', 'd', 'e'].map(id => paragraph(id, { id })));
  const order = () => textsOf(source).join('');
  const undoTo = async (action, texts, held) => {
    screen.press(byLabel(screen, action));
    await settle();
    assert.equal(order(), texts, action);
    assert.equal(heldText(screen), held, `${action} to ${texts}`);
  };
  screen.press(openerOf(screen, 'b'));
  await settle();
  screen.key(only(screen), 'Escape');
  await settle();
  reach(screen, 1);
  await settle();
  const two = 'b\n\nc';
  for (const [key, moved] of [['Mod+Shift+ArrowDown', 'adbce'], ['Mod+Shift+ArrowUp', 'bcade']]) {
    screen.key(pickField(screen), key);
    await settle();
    assert.equal(order(), moved);
    await undoTo('Undo', 'abcde', two);
    await undoTo('Redo', moved, two);
    await undoTo('Undo', 'abcde', two);
  }
  // One of the two is dragged.
  const drag = async (from, to) => {
    screen.reorder(screen.getByTestId('w3-blocks'), from, to);
    await settle();
  };
  await drag(2, 4);
  assert.equal(order(), 'adebc');
  assert.equal(heldText(screen), two);
  await undoTo('Undo', 'abcde', two);
  await drag(1, 2);
  assert.equal(order(), 'abcde', 'dropped among themselves they stay');
  await drag(4, 0);
  assert.equal(order(), 'eabcd', 'one not selected goes alone');

  // Typing elsewhere since, the caret goes to it.
  screen.press(openerOf(screen, 'c'));
  await settle();
  screen.press(byLabel(screen, 'Undo'));
  await settle();
  assert.equal(order(), 'abcde');
  assert.equal(only(screen).props.inputValue, 'e');
  screen.press(byLabel(screen, 'Redo'));
  await settle();

  // In another window nothing tells which of the two was moved: what is selected there stays.
  const other = await mountLive(source);
  other.screen.press(openerOf(other.screen, 'd'));
  await other.settle();
  other.screen.key(only(other.screen), 'Escape');
  await other.settle();
  other.screen.press(byLabel(other.screen, 'Undo'));
  await other.settle();
  assert.equal(heldText(other.screen), 'd');
});

test('what an agent writes stands where it would go, with View, and stays there once written', async () => {
  const LINES = ['HEAD', 'ONE', 'QUOTED', 'LAST'];
  for (const [at, order, env = desk] of [
    [{ start: 'doc' }, ['NEW', ...LINES]],
    [{ before: 'h' }, ['NEW', ...LINES]],
    [{ after: 'a' }, ['HEAD', 'ONE', 'NEW', 'QUOTED', 'LAST']],
    [{ start: 'q' }, ['HEAD', 'ONE', 'QUOTED', 'NEW', 'LAST']],
    [{ end: 'q' }, ['HEAD', 'ONE', 'QUOTED', 'NEW', 'LAST']],
    [{ end: 'doc' }, [...LINES, 'NEW']],
    [{ end: 'doc' }, [...LINES, 'NEW'], handset],
  ]) {
    const { source, screen, settle } = await liveDoc([heading(1, 'HEAD', { id: 'h' }), paragraph('ONE', { id: 'a' }), quote([paragraph('QUOTED', { id: 'q1' })], { id: 'q' }), paragraph('LAST', { id: 'z' })], env);
    const textIn = node => node.text ?? (node.children ?? []).map(textIn).join('');
    const shown = () => screen.queryAll(n => n.tag === 'text').map(textIn).filter(text => text === 'NEW' || LINES.includes(text));
    const writer = agentAs(source, { kind: 'agent', id: 'ada', label: 'Ada' });
    writer.read();
    const stream = writer.stream({ at });
    stream.push('<p>NEW</p><p>');
    await settle();
    await new Promise(resolve => setTimeout(resolve, 60));
    await settle();
    assert.deepEqual(shown(), order, `while written ${JSON.stringify(at)}`);
    stream.finish();
    await settle();
    assert.deepEqual(shown(), order, `written ${JSON.stringify(at)}`);
    assert.ok(byLabel(screen, 'View'));
  }
});

test('Mod+K on words goes to the address, so a pasted one leaves the words alone; Enter without an address says what is missing', async () => {
  const { source, screen, settle } = await liveDoc([paragraph('Read the docs today', { id: 'p' })]);
  screen.press(openerOf(screen, 'p'));
  await settle();
  screen.selectText(only(screen), 9, 13);
  screen.key(only(screen), 'Mod+K');
  await settle();
  const address = () => byLabel(screen, 'Link address');
  let panel = address().parent;
  while (panel.props.role !== 'dialog' || !panel.props.onLayout) panel = panel.parent;
  screen.layout(panel, { width: 340, height: 230 });
  await settle();
  assert.ok(address().props.focusRequest, 'the keys are in the address');
  assert.ok(!byLabel(screen, 'Link text').props.focusRequest);
  const MISSING = 'Type or paste the address of the link';
  assert.ok(!hasText(screen, MISSING), 'nothing is said before it is asked for');
  screen.key(address(), 'Enter');
  await settle();
  assert.ok(hasText(screen, MISSING));
  screen.type(address(), 'example.com');
  await settle();
  assert.ok(!hasText(screen, MISSING));
  screen.key(address(), 'Enter');
  await settle();
  assert.deepEqual(source.getState().doc.blocks[0].runs, [{ text: 'Read the ' }, { text: 'docs', link: 'https://example.com' }, { text: ' today' }]);
});

test('phone: what a tap selects whole is named by its kind and its own words', async () => {
  const { screen } = await liveDoc([
    table(['City', '', 'Rent'], [['Berlin', 'x', '900']], { id: 't1' }),
    table(['', ''], [['a', 'b']], { id: 't2' }),
    { id: 'd', type: 'divider' },
    columns([[table([`${'long '.repeat(20)}name`], [['1']], { id: 't3' })], [paragraph('b')]]),
    { id: 'x', type: 'x-acme-poll', attributes: { poll: 1 } },
  ], handset);
  const names = screen.queryAll(n => n.tag === 'button').map(labelOf).filter(name => /^(Table|Divider|Custom block|Select)/.test(name ?? ''));
  assert.deepEqual(names, ['Table: City, Rent', 'Table', 'Divider', `Table: ${'long '.repeat(11)}long…`, 'Custom block']);
});

test('a new empty document opens with the caret in it at a desk, and on touch waits for a tap; one with words waits everywhere', async () => {
  for (const [blocks, env, isOpen] of [
    [[], desk, true],
    [[paragraph('', { id: 'p' })], desk, true],
    [[paragraph('', { id: 'p' })], handset, false],
    [[paragraph('Words.', { id: 'p' })], desk, false],
  ]) {
    const { source, screen, settle } = await liveDoc(blocks, env);
    const end = byLabel(screen, 'Continue writing at the end');
    if (end.props.onLayout) screen.layout(end, { x: 0, y: 0, width: 600, height: 80 });
    await settle();
    assert.equal(openAreas(screen).length, isOpen ? 1 : 0, `${JSON.stringify(blocks)} ${env.pointer}`);
    if (!isOpen) continue;
    assert.equal(source.getState().history.length, 0, 'opening it writes nothing');
    screen.type(only(screen), 'Hello');
    screen.key(only(screen), 'Escape');
    await settle();
    assert.deepEqual(textsOf(source), ['Hello']);
  }
});

test('a block asked for in a list item goes in the item, or splits the list right there where an item cannot hold it; an empty item gives its place', async () => {
  const page = await liveDoc([
    list('bullet', [
      listItem('one', { id: 'one' }),
      listItem('two', { id: 'two', blocks: [list('bullet', [listItem('in', { id: 'in' }), listItem('', { id: 'blank' })], { id: 'n' })] }),
      listItem('three', { id: 'three' }),
    ], { id: 'l' }),
  ]);
  const { source, screen, settle } = page;
  const start = markdownOf(source);
  const lines = blocks => blocks.map(block => (block.type === 'list' ? `[${block.items.map(item => plainText(item.runs).trim() + (item.blocks ? `(${lines(item.blocks)})` : '')).join(' ')}]` : block.type)).join(' ');
  const wrong = [];
  for (const [item, kind, expected, field] of [
    ['one', 'table', '[one] table [two([in ]) three]', 'Header, column 1'],
    ['two', 'code', '[one two(code [in ]) three]', 'Code'],
    ['three', 'divider', '[one two([in ]) three] divider paragraph', 'Edit paragraph'],
    ['one', 'divider', '[one] divider paragraph [two([in ]) three]', 'Edit paragraph'],
    ['one', 'h2', '[one] heading [two([in ]) three]', 'Edit heading'],
    ['', 'quote', '[one two([in])] quote [three]', 'Edit paragraph'],
  ]) {
    if (item) await openText(page, item);
    else {
      screen.press(byLabel(screen, 'Edit item 4'));
      await settle();
    }
    await keyIn(page, `${item && ' '}/${kind}`);
    screen.key(only(screen), 'Enter');
    await settle();
    const now = lines(source.getState().doc.blocks);
    if (now !== expected) wrong.push(`${item}/${kind}: ${now}`);
    assert.equal(labelOf(only(screen)), field, `${item}/${kind}: the caret is in it`);
    while (source.getState().canUndo) {
      screen.press(byLabel(screen, 'Undo'));
      await settle();
    }
    assert.equal(markdownOf(source), start);
  }
  assert.deepEqual(wrong, []);
});

test('--- makes a divider with the caret below it; the Enter typed after it makes no second line, the next one does', async () => {
  const page = await liveDoc([paragraph('', { id: 'p' })]);
  const { source, screen, settle } = page;
  screen.press(openerOf(screen, 'p'));
  await settle();
  await keyIn(page, '---');
  for (const expected of [['divider', 'paragraph'], ['divider', 'paragraph', 'paragraph']]) {
    screen.key(only(screen), 'Enter');
    await settle();
    assert.deepEqual(kinds(source), expected);
  }
});

test('a command on the block being typed in puts the words in first, as a step before its own', async () => {
  const todo = [list('task', [listItem('approved', { id: 'i1', checked: false }), listItem('other', { id: 'i2', checked: false })], { id: 'l' })];
  const pair = [paragraph('one', { id: 'a' }), paragraph('two', { id: 'b' })];
  const menu = item => async ({ screen, settle }) => {
    screen.press(byLabel(screen, 'Block actions'));
    await settle();
    pressText(screen, item);
  };
  const stateOf = source => JSON.stringify(source.getState().doc.blocks);
  const cases = [
    ['its box by key', todo, 'Edit to-do 1, not done', ({ screen }) => screen.key(only(screen), 'Mod+Enter')],
    ['the box itself', todo, 'Edit to-do 1, not done', ({ screen }) => screen.toggle(screen.queryAll(n => n.tag === 'checkbox')[0], true)],
    ['a drag', pair, 'Edit paragraph', ({ screen }) => screen.reorder(screen.getByTestId('w3-blocks'), 0, 1)],
    ['a move by key', pair, 'Edit paragraph', ({ screen }) => screen.command('Mod+Shift+ArrowDown')],
    ['a copy', pair, 'Edit paragraph', menu('Duplicate block')],
    ['another type', pair, 'Edit paragraph', ({ screen }) => screen.key(only(screen), 'Mod+2')],
    ['how it opens', [details('one', [paragraph('Inside.', { id: 'in' })], { id: 'd' })], 'Summary', menu('Start open')],
    ['a new row', [table([[{ text: 'one' }]], [[[{ text: 'x' }]]], { id: 't' })], 'Edit header 1', ({ screen }) => pressText(screen, 'Add row')],
  ];
  for (const [what, blocks, opens, command] of cases) {
    const page = await liveDoc(blocks);
    const { source, screen, settle } = page;
    screen.press(byLabel(screen, opens));
    await settle();
    screen.type(only(screen), `NOT ${only(screen).props.inputValue}`);
    await command(page);
    await settle();
    const after = stateOf(source);
    assert.match(after, /"NOT (?:one|approved)"/, `${what}: the words are in`);
    source.undo();
    const typed = stateOf(source);
    assert.notEqual(typed, after, `${what}: it did something`);
    assert.match(typed, /"NOT (?:one|approved)"/, `${what}: undo leaves the words`);
    source.undo();
    assert.doesNotMatch(stateOf(source), /NOT/, `${what}: the words are the step before`);
  }
});

test('Undo and Redo of the page\'s own, through `nav`: letters still in the field, a step, and one of the Markdown text; without `hasUndo` no bar has them, and the keys go on', async () => {
  for (const [name, env] of [['a wide window', desk], ['a tablet', slate], ['a phone', phone]]) {
    const source = createJinshuSource({ key: 'w3', defaultDoc: lessonDoc() });
    const screen = await renderPage(linked => `import { useView } from '@lingxia/view';
import { JinshuEditor, useJinshuNav } from ${JSON.stringify(`${linked}/src/index`)};
function Editor() {
  const { actions } = useView();
  const nav = useJinshuNav();
  return <view><text data-testid="can">{(nav.state.canUndo ? 'undo ' : '') + (nav.state.canRedo ? 'redo' : '')}</text>
    <button data-testid="undo" onClick={() => nav.undo()}><text>Back</text></button><button data-testid="redo" onClick={() => nav.redo()}><text>On</text></button>
    {actions?.syncDoc && <JinshuEditor nav={nav} channel={actions.syncDoc} docKey="w3" confirmLeave={false} hasUndo={false} ${SOURCE_TOOL} />}</view>;
}
export function render() { return <page><Editor /></page>; }
`, { env, channels: { syncDoc: (params, channel) => serveOn(source, params, channel) } });
    const settle = () => screen.settle();
    await settle();
    const can = () => { const at = screen.getByTestId('can'); return (at.text ?? at.children.map(n => n.text).join('')).trim(); };
    const turn = async action => { screen.press(screen.getByTestId(action)); await settle(); };
    const said = () => textOf(source, 'p1');
    const isBare = () => assert.ok(!hasLabel(screen, 'Undo') && !hasLabel(screen, 'Redo'), `${name}: no such button`);
    isBare();
    assert.equal(can(), '', name);
    await typeIn({ screen, settle }, 'p1', 'First paragraph, typed.');
    isBare();
    assert.deepEqual([can(), said()], ['undo', 'First paragraph.'], `${name}: typed, not yet in the document`);
    await turn('undo');
    assert.deepEqual([can(), said()], ['redo', 'First paragraph.'], name);
    await turn('redo');
    assert.deepEqual([can(), said()], ['undo', 'First paragraph, typed.'], name);
    if (hasText(screen, 'Done')) {
      pressText(screen, 'Done');
      await settle();
    }
    screen.press(byLabel(screen, 'Edit as Markdown'));
    await settle();
    screen.type(sourceSections(screen)[0], sourceSections(screen)[0].props.inputValue.replace('typed', 'written'));
    await settle();
    isBare();
    await turn('undo');
    assert.ok(sourceSections(screen)[0].props.inputValue.includes('First paragraph, typed.'), `${name}: the step of the Markdown text`);
    assert.equal(can(), 'undo redo', name);
    await turn('undo');
    assert.deepEqual([said(), sourceSections(screen)[0].props.inputValue.includes('First paragraph.')], ['First paragraph.', true], `${name}: then the document's`);
    screen.press(byLabel(screen, 'Back to blocks'));
    await settle();
    if (env !== desk) continue;
    screen.press(openerOf(screen, 'p1'));
    await settle();
    screen.key(paragraphField(screen), 'Escape');
    await settle();
    screen.redo(pickField(screen));
    await settle();
    assert.equal(said(), 'First paragraph, typed.', `${name}: the key`);
  }
});

test('a cut takes away what it copied: a block changed while the clipboard was slow stays, and the page says so', async () => {
  for (const isChanged of [false, true]) {
    const { source, screen, settle } = await liveDoc([paragraph('approved', { id: 'a' }), paragraph('next', { id: 'b' })]);
    screen.press(openerOf(screen, 'a'));
    await settle();
    screen.key(only(screen), 'Escape');
    await settle();
    screen.press(byLabel(screen, 'Cut'));
    if (isChanged) peerApply(source, [{ op: 'edit', id: 'a', find: 'approved', replace: 'NOT approved' }]);
    await settle();
    assert.equal(screen.clipboard.at(-1).text, 'approved');
    assert.deepEqual(textsOf(source), isChanged ? ['NOT approved', 'next'] : ['next']);
    assert.equal(hasText(screen, 'This changed while it was being cut, so it was only copied.'), isChanged);
  }
});

test('cells pasted from text keep an empty last one, also when their words were copied here before', async () => {
  for (const wasCopied of [false, true]) {
    const { source, screen, settle } = await liveDoc([paragraph('Katy', { id: 'a' }), table(['Dept', 'Name'], [['Ann', 'Ada']], { id: 't' })]);
    if (wasCopied) {
      screen.press(openerOf(screen, 'a'));
      await settle();
      screen.command('Mod+Shift+C');
      await settle();
      assert.equal(screen.clipboard.at(-1).text, 'Katy');
    }
    pressText(screen, 'Ann');
    await settle();
    screen.paste(only(screen), { text: 'Katy\t', selection: { start: 0, end: 3 } });
    await settle();
    assert.deepEqual(findBlockById(source.getState().doc, 't').rows[1].cells.map(cell => plainText(cell.runs)), ['Katy', '']);
  }
});

test('Markdown text made longer by pastes before and after a restart keeps every part once', async () => {
  const { storage } = deviceStore();
  let file = 'Begin\n\nEnd\n';
  const open = () => createJinshuSource({ key: 'w3', format: 'markdown', storage, defaultText: file, save: async ({ text }) => { file = text; return { status: 'saved', version: '2' }; } });
  const chunks = (count, title) => Array.from({ length: count }, (_, i) => `${title}${i} ${'x'.repeat(990)}\n\n`).join('');
  const write = async (source, change) => {
    const page = await mountLive(source, desk, SOURCE_TOOL);
    if (sourceSections(page.screen).length === 0) page.screen.press(byLabel(page.screen, 'Edit as Markdown'));
    await page.settle();
    const [first] = sourceSections(page.screen);
    page.screen.type(first, change(first.props.inputValue));
    await page.settle();
    return page;
  };
  const [winter, summer] = [chunks(61, 'winter'), chunks(52, 'summer')];
  const before = await write(open(), text => text + winter);
  assert.ok(sourceSections(before.screen).length > 1, 'in parts');
  before.screen.advance(600);
  await before.settle();
  await flush();
  const source = open();
  const { screen, settle } = await write(source, text => summer + text);
  screen.press(byLabel(screen, 'Back to blocks'));
  await settle();
  const saving = source.save();
  await settle();
  assert.equal((await saving).status, 'saved');
  const words = text => text.match(/(?:winter|summer)\d+|Begin|End/g);
  assert.deepEqual(words(file), words(`${summer}Begin\n\nEnd\n\n${winter}`));
});

test('field copies restore the original runs after the clipboard rewrites HTML', async () => {
  const atom = { id: 'm', inline: 'x-app-tag', version: 1, attributes: { of: 'private' }, fallback: 'Mention' };
  const runs = [run('Color', { highlight: 'warning' }), { math: 'x+2' }, run('Inside', { link: '#h' }), atom, run('Web', { link: 'https://example.org' })];
  const { screen, source, settle } = await liveDoc([paragraph(runs, { id: 'a' }), paragraph('To ', { id: 'b' }), heading(2, 'There', { id: 'h' })]);
  screen.press(openerOf(screen, 'a'));
  await settle();
  screen.selectAll(only(screen));
  screen.copy(only(screen));
  const { text, html } = screen.clipboard.at(-1);
  assert.match(html, /\$x\+2\$/);
  assert.match(html, /<mark data-tone="warning">Color<\/mark>/);
  assert.match(html, /<a href="https:\/\/example.org">Web<\/a>/);
  assert.doesNotMatch(html, /#h|private/);
  const rewritten = html.replace(/data-jinshu-copy="([^"]+)"/, 'DATA-JINSHU-COPY = $1');
  screen.press(openerOf(screen, 'b'));
  await settle();
  screen.paste(only(screen), { text, html: '<html><body><!--StartFragment-->' + rewritten + '</body></html>', selection: { start: 3, end: 3 } });
  await settle();
  const pasted = source.getState().doc.blocks[1].runs;
  assert.notEqual(pasted[4]?.id, atom.id);
  assert.deepEqual(pasted, [{ text: 'To ' }, ...runs.map(r => r === atom ? { ...r, id: pasted[4]?.id } : r)]);
  assert.ok(screen.undo(only(screen)).prevented);
  await settle();
  assert.equal(textOf(source, 'b'), 'To ');
  assert.ok(screen.redo(only(screen)).prevented);
  await settle();
  assert.deepEqual(source.getState().doc.blocks[1].runs, pasted);
});

test('only an exact text-only return or an isolated reference restores a field copy', async () => {
  const { screen, source, settle } = await liveDoc([paragraph([run('same', { highlight: 'danger' })], { id: 'a' }), paragraph('To ', { id: 'b' })]);
  screen.press(openerOf(screen, 'a'));
  await settle();
  const from = only(screen).props.inputValue.indexOf('same');
  screen.copy(only(screen), { selection: { start: from, end: from + 4 } });
  const clip = screen.clipboard.at(-1);
  assert.equal(clip.text, 'same');
  screen.press(openerOf(screen, 'b'));
  await settle();
  for (const copy of [{ text: 'same' }, { ...clip, plain: true }, { text: '', html: clip.html.replace(/ data-(?:jinshu-copy|tone)="[^"]+"/g, '') }, clip]) {
    const end = only(screen).props.inputValue.length;
    screen.paste(only(screen), { ...copy, selection: { start: end, end } });
    await settle();
  }
  assert.deepEqual(source.getState().doc.blocks[1].runs, [run('To '), run('same', { highlight: 'danger' }), run('same'), run('same', { highlight: 'accent' }), run('same', { highlight: 'danger' })]);
});

test('a reference beside other HTML never hides the other words', async () => {
  const { screen, source, settle } = await liveDoc([paragraph('first', { id: 'a' }), paragraph('To ', { id: 'b' })]);
  screen.press(openerOf(screen, 'a'));
  await settle();
  screen.copy(only(screen), { selection: { start: 0, end: 5 } });
  const { html } = screen.clipboard.at(-1);
  screen.press(openerOf(screen, 'b'));
  await settle();
  screen.paste(only(screen), { html: '<i>before</i>' + html + '<b>after</b>', text: '' });
  await settle();
  assert.equal(textOf(source, 'b'), 'To beforefirstafter');
});

test('composition across a pause saves the word in one step and waits to apply shortcuts', async () => {
  for (const marker of ['# ', '- ', '/']) {
    const { screen, source, settle } = await liveDoc([paragraph(marker.slice(0, -1), { id: 'a' })]);
    if (!openAreas(screen).length) screen.press(openerOf(screen, 'a'));
    await settle();
    const original = only(screen).props.inputValue;
    screen.type(only(screen), marker, { composing: true });
    await screen.advance(1100);
    assert.deepEqual(kinds(source), ['paragraph']);
    assert.equal(slashOptions(screen).length > 0, marker === '/');
    assert.equal(only(screen).props.inputValue, marker);
    screen.type(only(screen), 'pinyin', { composing: true });
    await screen.advance(1000);
    await settle();
    assert.equal(textOf(source, 'a'), 'pinyin');
    screen.type(only(screen), '拼音', { composing: false });
    await settle();
    assert.equal(only(screen).props.canUndo, 1);
    screen.undo(only(screen));
    await settle();
    assert.equal(textOf(source, 'a'), original);
    assert.equal(only(screen).props.canRedo, 1);
    screen.redo(only(screen));
    await settle();
    assert.equal(textOf(source, 'a'), '拼音');
  }
});

for (const place of ['a paragraph', 'a cell', 'a caption', 'the title', 'code', 'the Markdown']) {
  test('field Cut, Paste and Undo keep the words in ' + place, async () => {
    const { blocks, open, steps = [], field, typed } = wordFields[place];
    const source = createJinshuSource({ key: 'w3', defaultDoc: createDocument({ title: 'Some words', blocks }) });
    const { screen, settle } = await mountLive(source, desk, SOURCE_TOOL);
    screen.press(open === 'x' ? openerOf(screen, 'x') : screen.queryAll(n => labelOf(n)?.startsWith(open))[0]);
    await settle();
    for (const step of steps) {
      pressText(screen, step);
      await settle();
    }
    const input = () => field ? screen.queryAll(n => (n.tag === 'input' || n.tag === 'textarea') && labelOf(n) === field)[0] : only(screen);
    const value = () => input().props.inputValue;
    const initial = value();
    screen.type(input(), initial + 'pinyin', { composing: true });
    await screen.advance(900);
    assert.equal(value(), initial + 'pinyin');
    await settle();
    assert.notEqual(source.getState().unsaved, 'none');
    const before = typed ?? initial;
    screen.type(input(), before + 'pin', { composing: false });
    assert.ok(screen.undo(input()).prevented);
    await settle();
    assert.equal(value(), initial);
    assert.ok(screen.redo(input()).prevented);
    await settle();
    assert.equal(value(), before + 'pin');
    screen.type(input(), before, { composing: false });
    await settle();
    const start = before.indexOf('words');
    assert.ok(start >= 0);
    const selection = { start, end: start + 5 };
    screen.cut(input(), { selection });
    await settle();
    const clip = screen.clipboard.at(-1);
    assert.equal(clip.text, 'words');
    assert.equal(value(), before.replace('words', ''));
    screen.paste(input(), { ...clip, selection: { start, end: start } });
    await settle();
    assert.equal(value(), before);
    assert.ok(screen.undo(input()).prevented);
    await settle();
    assert.equal(value(), before.replace('words', ''));
    assert.ok(screen.undo(input()).prevented);
    await settle();
    assert.equal(value(), before);
  });
}

test('a field Cut refused by the clipboard keeps the selection and tells the person', async () => {
  const { screen, source, settle } = await liveDoc([paragraph('All my words', { id: 'a' })], desk);
  screen.press(openerOf(screen, 'a'));
  await settle();
  screen.host.__lingxiaCopy = () => {
    screen.host.__lingxiaCopyRefused();
    queueMicrotask(() => screen.host.__lingxiaCopied(7, false));
    return 7;
  };
  screen.cut(only(screen), { selection: { start: 4, end: 6 } });
  await settle();
  assert.equal(only(screen).props.inputValue, 'All my words');
  assert.equal(source.getState().unsaved, 'none');
  assert.ok(hasText(screen, 'The clipboard refused the copy. Nothing was removed.'));
});

test('a late clipboard reply cannot cut a changed block selection', async () => {
  const blocks = ['a', 'b', 'c'].map(id => paragraph(id, { id }));
  const { screen, source, settle } = await liveDoc(blocks, desk);
  screen.press(openerOf(screen, 'a'));
  await settle();
  screen.key(only(screen), 'Escape');
  await settle();
  reach(screen, 1);
  await settle();
  let copied;
  screen.host.__lingxiaCopy = text => { copied = text; return 7; };
  screen.cut(pickField(screen));
  assert.equal(copied, 'a\n\nb');
  reach(screen, 1);
  await settle();
  assert.ok(hasText(screen, '3 blocks selected'));
  screen.host.__lingxiaCopied(7, true);
  await settle();
  assert.deepEqual(source.getState().doc.blocks, blocks);
});

test('an edit during composition leaves all committed words available to Undo', async () => {
  for (const action of ['cut', 'paste']) {
    const { screen, source, settle } = await liveDoc([paragraph('All my words', { id: 'a' })], desk);
    screen.press(openerOf(screen, 'a'));
    await settle();
    screen.type(only(screen), 'All my words today');
    await settle();
    screen.type(only(screen), 'All my words today pin', { composing: true });
    await screen.advance(900);
    await settle();
    assert.equal(only(screen).props.inputValue, 'All my words today pin');
    const selection = { start: 4, end: 6 };
    if (action === 'cut') screen.cut(only(screen), { selection });
    else screen.paste(only(screen), { text: 'our', selection });
    await settle();
    assert.equal(only(screen).props.inputValue, 'All ' + (action === 'cut' ? '' : 'our') + ' words today pin');
    screen.undo(only(screen));
    await settle();
    assert.equal(textOf(source, 'a'), 'All my words today pin');
  }
});

test('a paste larger than a field preserves the selected title and splits in Markdown', async () => {
  const text = '英文'.repeat(12000);
  for (const place of ['the title', 'the Markdown']) {
    const { blocks, open, steps = [], field } = wordFields[place];
    const source = createJinshuSource({ key: 'w3', defaultDoc: createDocument({ title: 'Some words', blocks }) });
    const { screen, settle } = await mountLive(source, desk, SOURCE_TOOL);
    screen.press(screen.queryAll(n => labelOf(n)?.startsWith(open))[0]);
    await settle();
    for (const step of steps) {
      pressText(screen, step);
      await settle();
    }
    const input = field ? byLabel(screen, field) : only(screen);
    const before = input.props.inputValue;
    screen.paste(input, { text, selection: { start: 0, end: 4 } });
    await settle();
    if (place === 'the title') {
      assert.equal(byLabel(screen, field).props.inputValue, before);
      assert.ok(hasText(screen, 'This text is too long to edit in one field'));
    } else {
      const parts = sourceSections(screen);
      assert.ok(parts.length > 1);
      assert.equal(parts.map(part => part.props.inputValue).join(''), text + before.slice(4));
    }
  }
});

test('a document locked during a Cut keeps the selected blocks', async () => {
  let readOnly = false;
  const blocks = ['a', 'b'].map(id => paragraph(id, { id }));
  const source = createJinshuSource({
    key: 'w3', defaultDoc: createDocument({ blocks }),
    getVersion: async () => ({ version: 'v1', readOnly }),
  });
  await source.refresh();
  const { screen, settle } = await mountLive(source);
  screen.press(openerOf(screen, 'a'));
  await settle();
  screen.key(only(screen), 'Escape');
  await settle();
  screen.host.__lingxiaCopy = () => 7;
  screen.cut(pickField(screen));
  readOnly = true;
  await source.refresh();
  await settle();
  assert.equal(labeled(screen, 'Document toolbar').length, 0);
  screen.host.__lingxiaCopied(7, true);
  await settle();
  assert.deepEqual(source.getState().doc.blocks, blocks);
  assert.equal(screen.command('Mod+Z'), false);
  assert.equal(openAreas(screen).length, 0);
});

test('HTML alone brings back every space in selected code', async () => {
  const code = '  first\n    second  ';
  const { screen, settle } = await liveDoc([codeBlock(code, { id: 'c' })]);
  screen.press(screen.queryAll(n => labelOf(n)?.startsWith('Edit code'))[0]);
  await settle();
  const input = () => byLabel(screen, 'Code');
  screen.copy(input(), { selection: { start: 0, end: code.length } });
  const { html } = screen.clipboard.at(-1);
  screen.paste(input(), { text: '', html, selection: { start: code.length, end: code.length } });
  await settle();
  assert.equal(input().props.inputValue, code + code);
  screen.undo(input());
  await settle();
  assert.equal(input().props.inputValue, code);
});

test('an incoming code edit waits across a pause and joins the completed word', async () => {
  const { screen, source, settle } = await liveDoc([codeBlock('let name', { id: 'c' })]);
  screen.press(byLabel(screen, 'Edit code'));
  await settle();
  const field = () => byLabel(screen, 'Code');
  screen.type(field(), 'let name = An', { composing: true });
  await screen.advance(700);
  await settle();
  assert.equal(source.getState().doc.blocks[0].code, 'let name = An');
  source.apply([{ op: 'update', id: 'c', attributes: { code: 'const name = An' } }], { by: 'person' });
  await settle();
  assert.equal(field().props.inputValue, 'let name = An');
  screen.type(field(), 'let name = Ann', { composing: true });
  await settle();
  assert.equal(field().props.inputValue, 'let name = Ann');
  screen.type(field(), 'let name = Ann', { composing: false });
  await settle();
  assert.equal(field().props.inputValue, 'const name = Ann');
  screen.blur(field());
  await settle();
  assert.equal(source.getState().doc.blocks[0].code, 'const name = Ann');
});

test('an exact copy with only text restores rich runs, while unrelated HTML wins', async () => {
  const { screen, source, settle } = await liveDoc([paragraph([run('Exact', { highlight: 'danger' })], { id: 'a' }), paragraph('To ', { id: 'b' })]);
  screen.press(openerOf(screen, 'a'));
  await settle();
  const start = only(screen).props.inputValue.indexOf('Exact');
  screen.copy(only(screen), { selection: { start, end: start + 5 } });
  screen.press(openerOf(screen, 'b'));
  await settle();
  for (const value of [{ text: 'Exact ' }, { text: 'Exact', html: '<b>Exact</b>' }, { text: 'Exact' }]) {
    screen.paste(only(screen), value);
    await settle();
  }
  assert.deepEqual(source.getState().doc.blocks[1].runs, [run('To Exact '), run('Exact', { bold: true }), run('Exact', { highlight: 'danger' })]);
});
