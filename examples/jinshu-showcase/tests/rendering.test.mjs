// What the editor and reader send to the renderer: runs, styles and budgets no role or name shows,
// so these read the wire through the unstable `@lingxia/view/testing/wire`.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { dirname, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { render } from '@lingxia/view/testing/wire';
import { codeBlock, createDocument, heading, list, listItem, paragraph } from '@liulidesign/jinshu/schema';

const root = resolve(dirname(fileURLToPath(import.meta.url)), '..');
const desk = { sizeClass: 'regular', pointer: 'fine', language: 'zh-CN', viewport: { width: 1280, height: 900 } };
const touch = { sizeClass: 'compact', pointer: 'coarse', language: 'zh-CN', viewport: { width: 393, height: 852 } };

const editor = (doc, env = desk) =>
  render(resolve(root, 'tests/editor-harness.page.tsx'), { env, data: { doc }, actions: { ops() {} } }, { root });
const reader = doc => render(resolve(root, 'tests/reader-harness.page.tsx'), { env: desk, data: { doc } }, { root });
const labelled = (screen, label) => screen.queryAll(n => n.props.ariaLabel === label)[0];

test('paragraph: the editor grows with its lines', async () => {
  const screen = await editor(createDocument({ blocks: [paragraph('Limits describe behaviour near a point', { id: 'p' })] }), touch);
  screen.press(labelled(screen, '编辑块 p'));
  assert.equal(labelled(screen, '编辑 paragraph').props.maxRows, 24, 'textarea auto-grows instead of collapsing to one row');
});

test('list: items keep inline formatting outside edit mode', async () => {
  const screen = await editor(createDocument({ blocks: [list('bullet', [listItem([{ text: '重点', bold: true }, { text: ' 内容' }], { id: 'i1' })], { id: 'l' })] }));
  assert.ok(screen.queryAll(n => n.tag === 'span' && n.text === '重点').length > 0, 'bold run rendered as its own span');
});

test('bottom toolbar: docked sticky at the bottom', async () => {
  const screen = await editor(createDocument({ blocks: [heading(2, '第一章', { id: 'h1' }), paragraph('正文', { id: 'p1' })] }));
  const footer = labelled(screen, '文档编辑工具栏').parent.parent;
  assert.equal(footer.props.position, 'sticky', 'bottom dock is sticky');
  assert.equal(footer.props.insetBottom ?? footer.props.bottom, 0, 'pinned at the bottom');
});

test('reader: code is syntax-highlighted in one selectable text', async () => {
  const screen = await reader(createDocument({ blocks: [codeBlock('const n = 42; // answer', { language: 'ts', id: 'code' })] }));
  const spans = screen.queryAll(n => n.tag === 'span' && (n.text === 'const' || n.text === '42' || n.text === '// answer'));
  assert.equal(spans.length, 3, 'keyword, number and comment are coloured runs');
});

test('reader: selection survives long documents (budgeted, not switched off)', async () => {
  const blocks = Array.from({ length: 120 }, (_, i) => paragraph(`第 ${i + 1} 段`, { id: `p${i}` }));
  const screen = await reader(createDocument({ blocks }));
  const selectable = screen.queryAll(n => n.tag === 'text' && n.props.userSelect === 'text');
  assert.ok(selectable.length > 0, 'a 120-block document still has selectable text');
  assert.ok(selectable.length <= 56, `stays within the page budget (${selectable.length})`);
});
