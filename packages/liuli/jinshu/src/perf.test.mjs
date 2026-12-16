import { test } from 'node:test';
import assert from 'node:assert/strict';
import { renderExample, renderPage } from './testing/harness.mjs';
import {
  callout,
  codeBlock,
  columns,
  createDocument,
  customBlock,
  extractOutline,
  heading,
  inlineAtom,
  inlineMath,
  list,
  listItem,
  mathBlock,
  paragraph,
  run,
  table,
} from './schema/index.ts';
import { createJinshuSource } from './source/index.ts';
import { selectCost } from './internal/select.ts';
import { shallowMemoObject, topLevelBlockId } from './internal/topOwners.ts';
import { revealTargetId } from './nav.ts';
import { tokenizeCodeLine } from './internal/codeTokens.ts';

const phone = { pointer: 'coarse', sizeClass: 'compact', viewport: { width: 390, height: 844 } };

test('compiler VIEW_PERF gate: JinshuView, JinshuEditor, and JinshuDiff emit zero VIEW_PERF warnings and stay within mobile node budget', async () => {
  const prevCache = process.env.LINGXIA_VIEW_TEST_CACHE;
  const captured = [];
  const origWarn = console.warn;
  process.env.LINGXIA_VIEW_TEST_CACHE = 'off';
  console.warn = (...args) => {
    captured.push(args.map(String).join(' '));
  };
  try {
    const viewScreen = await renderExample('JinshuView/JinshuView', 'Lesson', { env: phone });
    assert.ok(viewScreen.nodes.length > 0 && viewScreen.nodes.length < 1000, 'JinshuView node count within mobile budget');

    const editorScreen = await renderExample('JinshuEditor/JinshuEditor', 'Draft', { env: phone });
    assert.ok(editorScreen.nodes.length > 0 && editorScreen.nodes.length < 1000, 'JinshuEditor node count within mobile budget');

    const diffScreen = await renderExample('JinshuDiff/JinshuDiff', 'Revision', { env: phone });
    assert.ok(diffScreen.nodes.length > 0 && diffScreen.nodes.length < 1000, 'JinshuDiff node count within mobile budget');
  } finally {
    console.warn = origWarn;
    if (prevCache === undefined) delete process.env.LINGXIA_VIEW_TEST_CACHE;
    else process.env.LINGXIA_VIEW_TEST_CACHE = prevCache;
  }

  const perfWarnings = captured.filter(w => w.includes('VIEW_PERF'));
  assert.deepEqual(perfWarnings, [], `unexpected VIEW_PERF warnings:\n${perfWarnings.join('\n')}`);
});

test('WeakMap & LRU caches: extractOutline, selectCost, topLevelBlockId, revealTargetId, and tokenizeCodeLine', () => {
  const doc = createDocument({
    title: 'Perf',
    blocks: [
      heading(1, 'Intro', { id: 'h1' }),
      list('bullet', [listItem([run('Item '), inlineAtom('x-app-tag', { k: 1 }, '#1', { id: 'at-list' })], { id: 'li1' })], { id: 'l1' }),
      columns(
        [
          { id: 'col1', blocks: [heading(2, 'Nested Heading', { id: 'h2' }), paragraph('Inside column', { id: 'cp1' })] },
          { id: 'col2', blocks: [codeBlock('const x: MyType = 42; // comment', { language: 'ts', id: 'code1' })] },
        ],
        { id: 'cols1' },
      ),
      callout('info', [paragraph('Note', { id: 'cal-p' })], { id: 'cal1' }),
      mathBlock('\\int_0^\\infty e^{-x^2}\\,dx = \\frac{\\sqrt{\\pi}}{2}', { id: 'm1' }),
    ],
  });

  // extractOutline returns identical cached reference for unchanged document object.
  const out1 = extractOutline(doc);
  const out2 = extractOutline(doc);
  assert.equal(out1, out2);
  assert.deepEqual(
    out1.map(i => i.id),
    ['h1', 'h2'],
  );

  // selectCost WeakMap cache matches structural count across nested containers.
  assert.equal(selectCost(doc.blocks[2]), 3);
  assert.equal(selectCost(doc.blocks[2]), 3);

  // topLevelBlockId & revealTargetId resolve nested blocks, list items, columns, and inline atoms in O(1).
  assert.equal(topLevelBlockId(doc, 'h1'), 'h1');
  assert.equal(topLevelBlockId(doc, 'li1'), 'l1');
  assert.equal(topLevelBlockId(doc, 'at-list'), 'l1');
  assert.equal(topLevelBlockId(doc, 'cp1'), 'cols1');
  assert.equal(topLevelBlockId(doc, 'missing'), null);

  assert.equal(revealTargetId(doc, 'at-list'), 'li1');
  assert.equal(revealTargetId(doc, 'cp1'), 'cp1');
  assert.equal(revealTargetId(doc, 'missing'), undefined);

  // shallowMemoObject keeps object identity when fields are Object.is-equal.
  const slot = { current: null };
  const fn = () => {};
  const first = shallowMemoObject(slot, { a: 1, b: 'view', fn });
  const second = shallowMemoObject(slot, { a: 1, b: 'view', fn });
  assert.equal(first, second);
  const third = shallowMemoObject(slot, { a: 2, b: 'view', fn });
  assert.notEqual(third, first);

  // tokenizeCodeLine LRU cache returns stable result for repeated lines.
  const t1 = tokenizeCodeLine('const answer: Result = 42; // ok', 'ts');
  const t2 = tokenizeCodeLine('const answer: Result = 42; // ok', 'ts');
  assert.equal(t1, t2);
});

test('Android coarse touch typing, inline/display LaTeX cache, & JinshuDiff stepping keep untouched BlockBody subtrees memoized', async () => {
  const doc = createDocument({
    title: 'Android Perf',
    blocks: [
      paragraph([run('First paragraph '), inlineMath('E = mc^2')], { id: 'p1' }),
      table(['Metric', 'Before', 'After'], [['Frame', '28ms', '7ms']], { id: 't1' }),
      customBlock('x-perf-probe', { label: 'probe-1' }, 'Probe 1', { id: 'x1' }),
      mathBlock('E = mc^2', { id: 'm1' }),
      paragraph('Trailing paragraph', { id: 'p2' }),
    ],
  });
  const source = createJinshuSource({ key: 'perf', defaultDoc: doc });

  const screen = await renderPage(
    linked => `import { useView } from '@lingxia/view';
import { JinshuEditor } from ${JSON.stringify(`${linked}/src/JinshuEditor/JinshuEditor`)};
const customBlocks = {
  'x-perf-probe': ({ block }) => {
    globalThis.__jinshuProbeCount = (globalThis.__jinshuProbeCount ?? 0) + 1;
    return <text>{String(block.attributes.label)}</text>;
  },
};
export function render() {
  const { actions } = useView();
  if (!actions?.syncDoc) return <view />;
  return (
    <page>
      <JinshuEditor channel={actions.syncDoc} docKey="perf" customBlocks={customBlocks} confirmLeave={false} data-testid="ed" />
    </page>
  );
}
`,
    {
      env: phone,
      channels: { syncDoc: (params, channel) => source.serve(params, channel) },
    },
  );
  await screen.settle();
  assert.ok(screen.host.__jinshuProbeCount >= 1);
  assert.ok(screen.getByText('E = mc²'));

  // Tap p1 on Android coarse pointer and type multiple keystrokes: untouched coarse object blocks (table + x-perf-probe) stay recalled.
  const editP1 = screen.queryAll(n => (n.props.ariaLabel ?? n.props['aria-label']) === 'Edit block p1')[0];
  screen.press(editP1);
  await screen.settle();
  const countAfterFocus = screen.host.__jinshuProbeCount;

  const field = () => screen.queryAll(n => (n.props.ariaLabel ?? n.props['aria-label']) === 'Edit paragraph')[0];
  screen.type(field(), 'First paragraph $E = mc^2$!');
  await screen.settle();
  screen.type(field(), 'First paragraph $E = mc^2$!!');
  await screen.settle();
  screen.type(field(), 'First paragraph $E = mc^2$!!!');
  await screen.settle();

  assert.equal(
    screen.host.__jinshuProbeCount,
    countAfterFocus,
    'typing in an open paragraph on Android coarse touch does not re-render untouched object BlockBody subtrees',
  );

  // JinshuDiff: stepping Next / Previous reuses cached diff + groupEntries and recalls memoized BlockBody subtrees.
  const unchangedBlocks = Array.from({ length: 12 }, (_, idx) =>
    codeBlock(`const row${idx}: number = ${idx};`, { language: 'ts', id: `u-${idx}` }),
  );
  const beforeDoc = createDocument({
    blocks: [
      paragraph('Alpha old', { id: 'd1' }),
      ...unchangedBlocks,
      paragraph('Omega old', { id: 'd2' }),
    ],
  });
  const afterDoc = createDocument({
    blocks: [
      paragraph('Alpha new', { id: 'd1' }),
      ...unchangedBlocks,
      paragraph('Omega new', { id: 'd2' }),
      table(['Col A', 'Col B'], [['1', '2'], ['3', '4']], { id: 'dx2' }),
    ],
  });
  const diffScreen = await renderPage(
    linked => `import { JinshuDiff } from ${JSON.stringify(`${linked}/src/JinshuDiff/JinshuDiff`)};
const before = ${JSON.stringify(beforeDoc)};
const after = ${JSON.stringify(afterDoc)};
export function render() {
  return <page><JinshuDiff before={before} after={after} data-testid="diff" /></page>;
}
`,
    { env: phone },
  );
  await diffScreen.settle();
  assert.ok(diffScreen.getByText('1 / 3'));

  // Expand the 12 unchanged code blocks so they mount as BlockBody subtrees.
  let expandBtn = diffScreen.getByText('Show 12 unchanged blocks');
  while (expandBtn && expandBtn.tag !== 'button') expandBtn = expandBtn.parent;
  diffScreen.press(expandBtn);
  const componentsOnExpand = diffScreen.lastRender().components;

  let nextBtn = diffScreen.getByText('Next');
  while (nextBtn && nextBtn.tag !== 'button') nextBtn = nextBtn.parent;
  diffScreen.press(nextBtn);
  const componentsOnStep = diffScreen.lastRender().components;
  assert.ok(diffScreen.getByText('2 / 3'));
  assert.ok(
    componentsOnStep < componentsOnExpand - 12,
    `stepping changes recalls all 12 unchanged BlockBody subtrees + added table BlockBody (${componentsOnStep} vs ${componentsOnExpand})`,
  );
});

test('800-block Android document: JinshuView/JinshuEditor scrollable virtualize rows and non-scrollable JinshuEditor recalls 798+ idle EditorBlockRows', async () => {
  const { quote } = await import('./schema/index.ts');
  // Exact 800-block distribution of jinshu-showcase's longDoc() ("摄影手册（800 块）"): 40 sections × 20 blocks.
  const blocks = [];
  for (let s = 0; s < 40; s++) {
    blocks.push(heading(2, `${s + 1}. Section ${s + 1}`, { id: `b-${s * 20}` }));
    for (let b = 1; b <= 19; b++) {
      const idx = s * 20 + b;
      const id = `b-${idx}`;
      if (b === 6) {
        blocks.push(list('bullet', [listItem('Alpha', { id: `${id}-a` }), listItem('Beta', { id: `${id}-b` })], { id }));
      } else if (b === 12) {
        blocks.push(callout('tip', [paragraph(`Tip ${idx}`, { id: `${id}-p` })], { id }));
      } else if (b === 17) {
        blocks.push(quote([paragraph(`Summary ${idx}`, { id: `${id}-p` })], { id }));
      } else {
        blocks.push(paragraph(`Paragraph content for block ${idx} on Mate 60 Pro.`, { id }));
      }
    }
  }
  assert.equal(blocks.length, 800);
  const bigDoc = createDocument({ title: '摄影手册（800 块）', blocks });
  const mate60 = { pointer: 'coarse', sizeClass: 'compact', viewport: { width: 420, height: 907 } };

  // 1. Scrollable JinshuView virtualizes 800 blocks into a <List>.
  const viewScreen = await renderPage(
    linked => `import { JinshuView } from ${JSON.stringify(`${linked}/src/JinshuView/JinshuView`)};
const doc = ${JSON.stringify(bigDoc)};
export function render() {
  return <page><JinshuView doc={doc} scrollable data-testid="reader" /></page>;
}
`,
    { env: mate60 },
  );
  await viewScreen.settle();
  assert.ok(
    viewScreen.nodes.length < 450,
    `scrollable JinshuView virtualizes 800-block document on Android (${viewScreen.nodes.length} live nodes)`,
  );

  // 2. Scrollable JinshuEditor virtualizes 800 blocks (#head + 800 blocks + #tail = 802 rows) into a <List>.
  const virtualSource = createJinshuSource({ key: 'vbig800', defaultDoc: bigDoc });
  const virtualEditorScreen = await renderPage(
    linked => `import { useView } from '@lingxia/view';
import { JinshuEditor } from ${JSON.stringify(`${linked}/src/JinshuEditor/JinshuEditor`)};
export function render() {
  const { actions } = useView();
  if (!actions?.syncDoc) return <view />;
  return (
    <page>
      <JinshuEditor channel={actions.syncDoc} docKey="vbig800" scrollable confirmLeave={false} data-testid="ved800" />
    </page>
  );
}
`,
    {
      env: mate60,
      channels: { syncDoc: (params, channel) => virtualSource.serve(params, channel) },
    },
  );
  await virtualEditorScreen.settle();
  const editorList = virtualEditorScreen.getByTestId('ved800-blocks');
  assert.equal(editorList.tag, 'list');
  assert.equal(editorList.props.listCount, 802);
  assert.ok(
    virtualEditorScreen.nodes.length < 450,
    `scrollable JinshuEditor virtualizes 800-block document on Android (${virtualEditorScreen.nodes.length} live nodes)`,
  );

  // 3. Non-scrollable JinshuEditor fits all 800 blocks of longDoc() within the 4096-node page budget and recalls 798+ idle rows in O(1).
  const source = createJinshuSource({ key: 'big800', defaultDoc: bigDoc });
  const editorScreen = await renderPage(
    linked => `import { useView } from '@lingxia/view';
import { JinshuEditor } from ${JSON.stringify(`${linked}/src/JinshuEditor/JinshuEditor`)};
export function render() {
  const { actions } = useView();
  if (!actions?.syncDoc) return <view />;
  return (
    <page>
      <JinshuEditor channel={actions.syncDoc} docKey="big800" confirmLeave={false} data-testid="ed800" />
    </page>
  );
}
`,
    {
      env: mate60,
      channels: { syncDoc: (params, channel) => source.serve(params, channel) },
    },
  );
  await editorScreen.settle();
  assert.ok(
    editorScreen.nodes.length < 3800,
    `compact idle EditorBlockRow keeps 800-block non-scrollable editor well below 4096-node limit (${editorScreen.nodes.length})`,
  );

  // Focus b-1 and type: 799 idle EditorBlockRow subtrees stay recalled.
  const hitB1 = editorScreen.queryAll(n => (n.props.ariaLabel ?? n.props['aria-label']) === 'Edit block b-1')[0];
  editorScreen.press(hitB1);
  await editorScreen.settle();

  const field = () => editorScreen.queryAll(n => (n.props.ariaLabel ?? n.props['aria-label']) === 'Edit paragraph')[0];
  editorScreen.type(field(), 'Updated paragraph 1 on Maleoon GPU');
  const typingRender = editorScreen.lastRender();
  assert.ok(
    typingRender.components < 80,
    `typing in 1 block of 800 re-renders O(1) components instead of O(800) (got ${typingRender.components})`,
  );

  // Move focus to b-2, committing b-1 and bumping liveState.revision: baseBlockCb stays stable so 798 untouched blocks still recall!
  const hitB2 = editorScreen.queryAll(n => (n.props.ariaLabel ?? n.props['aria-label']) === 'Edit block b-2')[0];
  editorScreen.press(hitB2);
  await editorScreen.settle();
  const commitRender = editorScreen.lastRender();
  assert.ok(
    commitRender.components < 100,
    `committing revision bump across 800 blocks recalls 798 untouched EditorBlockRows (got ${commitRender.components})`,
  );
});
