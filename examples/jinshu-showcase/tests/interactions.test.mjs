import { test } from 'node:test';
import assert from 'node:assert/strict';
import { dirname, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { render } from '@lingxia/view/testing';
import {
  applyOps,
  callout,
  codeBlock,
  createDocument,
  createRegistry,
  details,
  heading,
  list,
  listItem,
  mathBlock,
  paragraph,
  plainText,
  table,
} from '@liulidesign/jinshu/schema';

const root = resolve(dirname(fileURLToPath(import.meta.url)), '..');
const registry = createRegistry([]);
const desk = { sizeClass: 'regular', pointer: 'fine', language: 'zh-CN', viewport: { width: 1280, height: 900 } };
// A bare caret's formats live in the touch keyboard bar; a fine pointer formats a selection.
const touch = { sizeClass: 'compact', pointer: 'coarse', language: 'zh-CN', viewport: { width: 393, height: 852 } };

/** Mounts the controlled editor; the page gives back each document it is told, and the ops make the same one. */
async function mountEditor(doc, env = desk) {
  const state = { doc, batches: [] };
  const screen = await render(
    resolve(root, 'tests/editor-harness.page.tsx'),
    {
      env,
      data: { doc },
      actions: {
        ops(ops) {
          state.batches.push(ops);
          const res = applyOps(state.doc, ops, { registry });
          const errors = res.problems.filter(p => p.severity === 'error');
          assert.deepEqual(errors, [], `ops applied cleanly: ${JSON.stringify(ops)}`);
          state.applied = JSON.parse(JSON.stringify(res.doc));
        },
        change(next) {
          assert.deepEqual(next, state.applied, 'the ops and the document say the same');
          state.doc = next;
          queueMicrotask(() => screen.rerender({ data: { doc: state.doc } }));
        },
      },
    },
    { root },
  );
  return { screen, state };
}

const flush = () => new Promise(r => setTimeout(r, 0));
const button = (screen, name) => screen.getByRole('button', { name });
const field = (screen, name) => screen.getByRole('textbox', { name });
/** Table header cells (rows[0] when headerRow) and body rows. */
const headerCells = t => (t.headerRow ? t.rows[0].cells : []);
const bodyRows = t => (t.headerRow ? t.rows.slice(1) : t.rows);

test('table: pressing a column bar selects it and its toolbar deletes the column', async () => {
  const doc = createDocument({ blocks: [table(['题号', '错因', '知识点'], [['1', '审题', '极限'], ['2', '计算', '导数']], { id: 't' })] });
  const { screen, state } = await mountEditor(doc);
  screen.click(button(screen, '选中第 2 列'));
  assert.ok(screen.getByText('第 2 列'), 'selection toolbar names the column');
  screen.click(button(screen, '删除列'));
  await flush();
  assert.deepEqual(headerCells(state.doc.blocks[0]).map(c => plainText(c.runs)), ['题号', '知识点']);
  assert.deepEqual(bodyRows(state.doc.blocks[0])[1].cells.map(c => plainText(c.runs)), ['2', '导数']);
});

test('table: row bar moves a row down and inserts below', async () => {
  const doc = createDocument({ blocks: [table(['A'], [['r1'], ['r2']], { id: 't' })] });
  const { screen, state } = await mountEditor(doc);
  screen.click(button(screen, '选中第 1 行'));
  screen.click(button(screen, '下移'));
  await flush();
  assert.deepEqual(bodyRows(state.doc.blocks[0]).map(r => plainText(r.cells[0].runs)), ['r2', 'r1']);
  screen.click(button(screen, '在下方插入'));
  await flush();
  assert.equal(bodyRows(state.doc.blocks[0]).length, 3);
});

test('table: cells edit in place, Enter moves down and appends a row at the end', async () => {
  const doc = createDocument({ blocks: [table(['A', 'B'], [['起点', '']], { id: 't' })] });
  const { screen, state } = await mountEditor(doc);
  screen.click(screen.getByText('起点'));
  screen.fill(field(screen, '第 1 行第 1 列'), '**极限**');
  screen.press(field(screen, '第 1 行第 1 列'), 'Enter');
  await flush();
  assert.equal(plainText(bodyRows(state.doc.blocks[0])[0].cells[0].runs), '极限');
  assert.equal(bodyRows(state.doc.blocks[0])[0].cells[0].runs[0].bold, true, 'inline formatting kept');
  assert.equal(bodyRows(state.doc.blocks[0]).length, 2, 'Enter on the last row appended one');
  assert.ok(field(screen, '第 2 行第 1 列'), 'caret moved to the new row');
});

test('paragraph: Bold at a caret wraps only the last word', async () => {
  const doc = createDocument({ blocks: [paragraph('Limits describe behaviour near a point', { id: 'p' })] });
  const { screen, state } = await mountEditor(doc, touch);
  screen.click(button(screen, '编辑正文：Limits describe behaviour near a point'));
  screen.click(button(screen, '粗体'));
  await flush();
  const runs = state.doc.blocks[0].runs;
  assert.equal(plainText(runs), 'Limits describe behaviour near a point');
  assert.deepEqual(runs.filter(r => r.bold).map(r => r.text), ['point']);
});

test('paragraph: opening and leaving an unchanged paragraph emits no ops; edits keep atoms and tones', async () => {
  const atom = { id: 'at_1', inline: 'x-demo-term', version: 1, attributes: { key: 'GPU' }, fallback: 'GPU' };
  const runs = [{ text: '2*3*4 ' }, atom, { text: ' warm', highlight: 'warning' }];
  const doc = createDocument({ blocks: [paragraph(runs, { id: 'p1' }), paragraph('next', { id: 'p2' })] });
  const { screen, state } = await mountEditor(doc);
  screen.click(button(screen, '编辑正文：2*3*4 GPU warm'));
  screen.click(button(screen, '编辑正文：next'));
  await flush();
  assert.deepEqual(state.batches, [], 'no ops for an unchanged paragraph');

  screen.click(button(screen, '编辑正文：2*3*4 GPU warm'));
  // The draft is the exact shorthand: escaped literals, an atom token, a toned highlight.
  screen.fill(field(screen, '编辑正文'), '2\\*3\\*4 ⟦GPU#at_1⟧=={warning} warm!==');
  screen.click(button(screen, '编辑正文：next'));
  await flush();
  // The page runs in its own realm: compare as data.
  assert.deepEqual(JSON.parse(JSON.stringify(state.doc.blocks[0].runs)), [{ text: '2*3*4 ' }, atom, { text: ' warm!', highlight: 'warning' }]);
});

test('list: Enter on an empty item leaves the list for a new paragraph', async () => {
  const doc = createDocument({ blocks: [list('bullet', [listItem('第一项', { id: 'i1' }), listItem('', { id: 'i2' })], { id: 'l' })] });
  const { screen, state } = await mountEditor(doc);
  screen.click(button(screen, '编辑列表项 2'));
  screen.press(field(screen, '编辑列表项 2'), 'Enter');
  await flush();
  assert.equal(state.doc.blocks[0].items.length, 1);
  assert.equal(state.doc.blocks[1].type, 'paragraph');
});

test('callout: each paragraph is edited in place; Enter makes a new one inside', async () => {
  const doc = createDocument({ blocks: [callout('tip', [paragraph('第一段', { id: 'c1' }), paragraph('第二段', { id: 'c2' })], { id: 'c', title: '易错点' })] });
  const { screen, state } = await mountEditor(doc);
  screen.click(button(screen, '编辑正文：第二段'));
  screen.fill(field(screen, '编辑正文'), '第二段改');
  screen.press(field(screen, '编辑正文'), 'Enter');
  await flush();
  screen.fill(field(screen, '编辑正文'), '第三段');
  screen.click(button(screen, '编辑正文：第一段'));
  await flush();
  const kids = state.doc.blocks[0].blocks;
  assert.deepEqual([...kids.map(b => plainText(b.runs))], ['第一段', '第二段改', '第三段']);
  assert.deepEqual([...kids.slice(0, 2).map(b => b.id)], ['c1', 'c2'], 'existing paragraph ids kept');
});

test('heading and paragraph markdown shortcuts convert in place', async () => {
  const doc = createDocument({ blocks: [paragraph('', { id: 'p' })] });
  const { screen, state } = await mountEditor(doc);
  screen.click(button(screen, '编辑空白正文'));
  screen.fill(field(screen, '编辑正文'), '##');
  await flush();
  screen.fill(field(screen, '编辑正文'), '## ');
  await flush();
  assert.equal(state.doc.blocks[0].type, 'heading');
  assert.equal(state.doc.blocks[0].level, 2);
});

/** Mounts the reader. */
async function mountReader(data) {
  const screen = await render(resolve(root, 'tests/reader-harness.page.tsx'), { env: desk, data }, { root });
  return { screen };
}

test('reader: a code block copies its code by default; hasCodeCopyButton={false} takes the button away', async () => {
  const doc = createDocument({ blocks: [codeBlock('const x = 1;\nconsole.log(x);', { language: 'ts', id: 'code' })] });
  const { screen } = await mountReader({ doc });
  screen.click(button(screen, '复制'));
  await screen.settle();
  assert.deepEqual(screen.clipboard, [{ text: 'const x = 1;\nconsole.log(x);' }]);
  assert.ok(screen.getByText('已复制'), 'the bubble says it is copied');
  const quiet = await mountReader({ doc, noCopy: true });
  assert.equal(quiet.screen.queryByText('复制'), null);
});

test('reader: resume offers to continue at the last position', async () => {
  const doc = createDocument({ blocks: [heading(2, '第一节', { id: 'h1' }), paragraph('…', { id: 'p1' }), heading(2, '第二节：极限', { id: 'h2' })] });
  const { screen } = await mountReader({ doc, progress: { position: { blockId: 'h2', offset: 0 }, blocks: {}, media: {} } });
  assert.ok(screen.getByText('上次读到“第二节：极限”'));
  screen.click(screen.getByTestId('reader-resume'));
  assert.equal(screen.queryByTestId('reader-resume'), null, 'bar dismissed after jumping');
});

test('reader: a closed details block holds its body until opened', async () => {
  const doc = createDocument({ blocks: [details('查看解析', [paragraph('因为分母趋于 0', { id: 'd1' })], { id: 'd' })] });
  const { screen } = await mountReader({ doc });
  assert.equal(screen.queryByText('因为分母趋于 0'), null, 'a closed body is not drawn');
  screen.click(screen.getByText('查看解析'));
  assert.ok(screen.getByText('因为分母趋于 0'), 'it opens on press');
});

test('bottom toolbar: inserts a 3x4 table from the visual grid picker', async () => {
  const doc = createDocument({ blocks: [heading(2, '第一章', { id: 'h1' }), paragraph('正文', { id: 'p1' })] });
  const { screen, state } = await mountEditor(doc);
  screen.click(screen.getByTestId('editor-toolbar-add'));
  screen.click(button(screen, '插入 3 行 4 列表格'));
  await flush();
  const tbl = state.doc.blocks[2];
  assert.equal(tbl.type, 'table');
  assert.equal(tbl.rows.length, 3, 'the grid counts the header row');
  assert.ok(tbl.rows.every(row => row.cells.length === 4));
});

test('math block: editing keeps live rendered preview above LaTeX source', async () => {
  const doc = createDocument({ blocks: [mathBlock('\\frac{1}{2}', { id: 'm1' })] });
  const { screen, state } = await mountEditor(doc);
  screen.click(button(screen, '编辑公式：2 分之 1'));
  assert.ok(screen.getByText('上方为实时预览 · 按 Esc 完成'), 'live preview hint is shown');
  screen.fill(field(screen, '编辑公式'), '\\frac{3}{4}');
  screen.click(button(screen, '完成'));
  await flush();
  assert.equal(state.doc.blocks[0].latex, '\\frac{3}{4}');
});
