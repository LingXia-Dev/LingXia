import { test } from 'node:test';
import { ownBlock, ownInline } from './testing/own.mjs';
import assert from 'node:assert/strict';
import { engineLists } from './testing/engineLists.mjs';
import { openerOf, renderExample, renderPage } from './testing/harness.mjs';
import { callout, codeBlock, columns, createDocument, createRegistry, defineBlock, extractOutline, heading, inlineMath, list, listItem, mathBlock, paragraph, plainText, run, table, toBlockMarkup } from './schema/internal.ts';
import { shallowMemoObject, topLevelBlockId } from './internal/topOwners.ts';
import { revealTargetId } from './nav.ts';
import { tokenizeCodeLine } from './internal/codeTokens.ts';
import { applyBatch, createJinshuSource, serveOn, suggestionsOf } from './testing/source.mjs';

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

test('WeakMap & LRU caches: extractOutline, topLevelBlockId, revealTargetId, and tokenizeCodeLine', () => {
  const doc = createDocument({
    title: 'Perf',
    blocks: [
      heading(1, 'Intro', { id: 'h1' }),
      list('bullet', [listItem([run('Item '), ownInline('x-app-tag', { k: 1 }, '#1', { id: 'at-list' })], { id: 'li1' })], { id: 'l1' }),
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
      ownBlock('x-perf-probe', { label: 'probe-1' }, 'Probe 1', { id: 'x1' }),
      mathBlock('E = mc^2', { id: 'm1' }),
      paragraph('Trailing paragraph', { id: 'p2' }),
    ],
  });
  const probe = defineBlock({ type: 'x-perf-probe', version: 1, content: 'none', aiDescription: 'A probe', attributesSchema: { type: 'object' }, fallbackText: ({ label }) => String(label) });
  const source = createJinshuSource({ key: 'perf', defaultDoc: doc, registry: createRegistry({ blocks: [probe] }) });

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
      channels: { syncDoc: (params, channel) => serveOn(source, params, channel) },
    },
  );
  await screen.settle();
  assert.ok(screen.host.__jinshuProbeCount >= 1);
  assert.ok(screen.getByText('E = mc²'));

  // Tap p1 on Android coarse pointer and type multiple keystrokes: untouched coarse object blocks (table + x-perf-probe) stay recalled.
  const editP1 = openerOf(screen, 'p1');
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
  let expandBtn = diffScreen.getByText('Show 10 unchanged blocks');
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

test('800-block Android document: JinshuView/JinshuEditor scrollable virtualize rows and JinshuEditor in the page\'s scroll recalls the idle rows of the 600 it builds', async () => {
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
  windowed(viewScreen);
  viewScreen.rerender();
  await viewScreen.settle();
  assert.ok(
    viewScreen.nodes.length > 60 && viewScreen.nodes.length < 220,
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
      channels: { syncDoc: (params, channel) => serveOn(virtualSource, params, channel) },
    },
  );
  await virtualEditorScreen.settle();
  windowed(virtualEditorScreen);
  virtualEditorScreen.rerender();
  await virtualEditorScreen.settle();
  const editorList = virtualEditorScreen.getByTestId('ved800-blocks');
  assert.equal(editorList.tag, 'list');
  assert.equal(editorList.props.listCount, 802);
  assert.ok(
    virtualEditorScreen.nodes.length > 60 && virtualEditorScreen.nodes.length < 290,
    `scrollable JinshuEditor virtualizes 800-block document on Android (${virtualEditorScreen.nodes.length} live nodes)`,
  );

  // 3. In the page's scroll 600 blocks fit and are all built.
  const source = createJinshuSource({ key: 'big600', defaultDoc: createDocument({ blocks: blocks.slice(0, 600) }) });
  const editorScreen = await renderPage(
    linked => `import { useView } from '@lingxia/view';
import { JinshuEditor } from ${JSON.stringify(`${linked}/src/JinshuEditor/JinshuEditor`)};
export function render() {
  const { actions } = useView();
  if (!actions?.syncDoc) return <view />;
  return (
    <page>
      <JinshuEditor channel={actions.syncDoc} docKey="big600" confirmLeave={false} data-testid="ed600" />
    </page>
  );
}
`,
    {
      env: mate60,
      channels: { syncDoc: (params, channel) => serveOn(source, params, channel) },
    },
  );
  await editorScreen.settle();
  assert.equal(editorScreen.queryAll(n => /-r-b-\d+$/.test(String(n.props.elementId ?? ''))).length, 600);
  assert.ok(
    editorScreen.nodes.length < 3800,
    `compact idle EditorBlockRow keeps the editor of 600 blocks well below 4096-node limit (${editorScreen.nodes.length})`,
  );

  // Focus b-1 and type: 599 idle EditorBlockRow subtrees stay recalled.
  const hitB1 = openerOf(editorScreen, 'b-1');
  editorScreen.press(hitB1);
  await editorScreen.settle();

  const field = () => editorScreen.queryAll(n => (n.props.ariaLabel ?? n.props['aria-label']) === 'Edit paragraph')[0];
  editorScreen.type(field(), 'Updated paragraph 1 on Maleoon GPU');
  const typingRender = editorScreen.lastRender();
  assert.ok(
    typingRender.components <= 16,
    `typing in 1 block of 600 re-renders O(1) components instead of O(600) (got ${typingRender.components})`,
  );

  // Move focus to b-2, committing b-1 and bumping liveState.revision: baseBlockCb stays stable so 598 untouched blocks still recall!
  const commitRender = windowed(editorScreen);
  const hitB2 = openerOf(editorScreen, 'b-2');
  editorScreen.press(hitB2);
  await editorScreen.settle();
  assert.ok(
    commitRender.components > 0 && commitRender.components <= 20,
    `committing revision bump across 600 blocks recalls 598 untouched EditorBlockRows (got ${commitRender.components})`,
  );
});

// ---------------------------------------------------------------------------------------------
// With the rows a real window keeps: what one step runs and sends, whatever the document's size.

/**
 * Gives each virtual list `most` rows, as the native list keeps three screens of them; a row of a code
 * block is 60 lines, so five of those fill a window 1,440 px high. Lists in the rows of another share its screens.
 */
function windowed(screen, most = 30) {
  const { host } = screen;
  const at = { start: 0, components: 0 };
  const isInner = node => { for (let up = node.parent; up; up = up.parent) if (up.tag === 'list') return true; return false; };
  const windows = () => Object.fromEntries(screen.nodes.filter(n => n.tag === 'list').map((node, _, lists) => {
    const { props: { listId, listCount: count } } = node;
    const shared = isInner(node) ? Math.max(2, Math.ceil((2 * most) / lists.filter(isInner).length)) : most;
    const rows = listId.includes('CodeFrame') ? 5 : Math.min(most, shared);
    const start = Math.max(0, Math.min(at.start, count - rows));
    const end = Math.min(count, start + rows);
    return [listId, { start, end, leading: start * 60, trailing: (count - end) * 60 }];
  }));
  host.__lingxiaDescribe = (render, view) => {
    host.__lingxiaWireAck(0);
    const wire = host.__lingxiaPrepare(render, view, windows());
    host.__lingxiaCommit();
    at.components = Math.max(at.components, host.__lingxiaLastRenderComponents());
    return wire;
  };
  return at;
}

const desk = { sizeClass: 'regular', pointer: 'fine', viewport: { width: 1100, height: 760 } };
/** The reader or the editor over `source`, scrolling by itself. */
const openIn = (kind, key, source, env = desk) => renderPage(
  linked => `import { useView } from '@lingxia/view';
import { ${kind} } from ${JSON.stringify(`${linked}/src/${kind}/${kind}`)};
export function render() {
  const { actions } = useView();
  if (!actions?.syncDoc) return <view />;
  return <page><${kind} channel={actions.syncDoc} docKey="${key}" scrollable ${kind === 'JinshuEditor' ? 'confirmLeave={false}' : ''} data-testid="d" /></page>;
}
`,
  { env, channels: { syncDoc: (params, channel) => serveOn(source, params, channel) } },
);
async function editorOver(blocks, env, options = {}) {
  const source = createJinshuSource({ key: 'typing', defaultDoc: createDocument({ title: 'Typing', blocks }), ...options });
  const screen = await renderPage(
    linked => `import { useView } from '@lingxia/view';
import { JinshuEditor } from ${JSON.stringify(`${linked}/src/JinshuEditor/JinshuEditor`)};
export function render() {
  const { actions } = useView();
  if (!actions?.syncDoc) return <view />;
  return <page><JinshuEditor channel={actions.syncDoc} docKey="typing" scrollable confirmLeave={false} data-testid="ed" /></page>;
}
`,
    { env, channels: { syncDoc: (params, channel) => serveOn(source, params, channel) } },
  );
  await screen.settle();
  const at = windowed(screen);
  // The first window builds the outer rows. The second measures their lists.
  screen.rerender();
  screen.rerender();
  await screen.settle();
  return { source, screen, at };
}
const mixedBlocks = count => Array.from({ length: Math.ceil(count / 5) }, (_, i) => [
  heading(2, `Section ${i}`, { id: `h${i}` }),
  paragraph([run(`Words ${i} `), run('and more', { bold: true })], { id: `p${i}` }),
  list('bullet', [listItem('One', { id: `a${i}` }), listItem('Two', { id: `b${i}` })], { id: `l${i}` }),
  table(['A', 'B'], [['1', '2']], { id: `t${i}` }),
  codeBlock(`const a${i} = 1;\nconst b = 2;`, { language: 'ts', id: `c${i}` }),
]).flat();
/** The components each of three keystrokes runs, after the first, which also turns the save state. */
async function keystrokes({ screen, at }) {
  const field = () => screen.queryAll(n => n.tag === 'textarea')[0];
  screen.type(field(), `${field().props.inputValue}a`);
  await screen.settle();
  const runs = [];
  for (const c of 'bcd') {
    at.components = 0;
    screen.type(field(), `${field().props.inputValue}${c}`);
    runs.push(at.components);
  }
  return runs;
}

test('a keystroke runs the open field and what is around it, the same in 30, 800 and 3,000 blocks, on a desktop and a phone', async () => {
  for (const env of [desk, phone]) {
    for (const count of [30, 800, 3000]) {
      const page = await editorOver(mixedBlocks(count), env);
      page.screen.press(openerOf(page.screen, 'p1'));
      await page.screen.settle();
      const runs = await keystrokes(page);
      assert.ok(Math.max(...runs) > 0 && Math.max(...runs) <= 8, `${count} blocks, ${env.sizeClass}: ${runs} components`);
    }
  }
});

test('typing beside fifty suggestions keeps the other rows and review controls', async () => {
  const page = await editorOver(Array.from({ length: 60 }, (_, i) => paragraph('Words', { id: `p${i}` })), phone);
  const { source, screen } = page;
  const agent = source.agent({ id: 'helper' });
  for (let i = 1; i <= 50; i++) {
    const answer = agent.apply([{ op: 'text', target: { blockId: `p${i}` }, from: 0, to: 0, insert: [{ text: 'More ' }] }], { base: source.getState().revision });
    assert.equal(answer.status, 'suggested');
  }
  await screen.settle();
  screen.press(openerOf(screen, 'p0'));
  await screen.settle();
  const runs = await keystrokes(page);
  assert.ok(Math.max(...runs) <= 12, `${runs} components`);
});

test('typing in one cell of a long table, or one item of a long list, runs that row only', async () => {
  const rows = Array.from({ length: 200 }, (_, i) => [`Cell ${i}`, `${i}`]);
  const long = await editorOver([paragraph('Intro', { id: 'p' }), table(['Name', 'Value'], rows, { id: 't' })], desk);
  long.screen.press(long.screen.queryAll(n => n.tag === 'button' && n.props.ariaLabel?.startsWith('Edit row 2, column 1: '))[0]);
  await long.screen.settle();
  const inTable = await keystrokes(long);
  assert.ok(Math.max(...inTable) > 0 && Math.max(...inTable) <= 12, `table: ${inTable} components`);

  const items = Array.from({ length: 300 }, (_, i) => listItem(`Item ${i}`, { id: `i${i}` }));
  const listed = await editorOver([list('bullet', items, { id: 'l' })], phone);
  listed.screen.press(listed.screen.queryAll(n => n.tag === 'button' && n.props.ariaLabel?.startsWith('Edit item 3: '))[0]);
  await listed.screen.settle();
  const inList = await keystrokes(listed);
  assert.ok(Math.max(...inList) > 0 && Math.max(...inList) <= 12, `list: ${inList} components`);
});

test('a match, a link and a jump land on their row deep in a long list, table, code block or quote, in reader and editor', async () => {
  const doc = createDocument({
    title: 'Deep',
    blocks: [
      list('bullet', Array.from({ length: 400 }, (_, i) => listItem(`Item ${i}`, { id: `i${i}` })), { id: 'l' }),
      table(['A'], Array.from({ length: 400 }, (_, i) => [`Cell ${i}.`]), { id: 't' }),
      codeBlock(Array.from({ length: 900 }, (_, i) => `line${i}();`).join('\n'), { language: 'ts', id: 'c' }),
      callout('info', Array.from({ length: 300 }, (_, i) => paragraph(`Note ${i}.`, { id: `n${i}` })), { id: 'k' }),
    ],
  });
  const source = createJinshuSource({ key: 'deep', defaultDoc: doc });
  for (const name of ['JinshuView', 'JinshuEditor']) {
    const screen = await renderPage(
      linked => `import { useView } from '@lingxia/view';
import { ${name} } from ${JSON.stringify(`${linked}/src/${name}/${name}`)};
import { useJinshuNav } from ${JSON.stringify(`${linked}/src/nav`)};
export function render() {
  const { actions } = useView();
  const nav = useJinshuNav();
  if (!actions?.syncDoc) return <view />;
  return <page><button aria-label="Jump" onClick={() => nav.scrollTo('n280')} /><${name} channel={actions.syncDoc} docKey="deep" scrollable nav={nav} ${name === 'JinshuEditor' ? 'confirmLeave={false}' : ''} data-testid="d" /></page>;
}
`,
      { env: desk, channels: { syncDoc: (params, channel) => serveOn(source, params, channel) } },
    );
    await screen.settle();
    const at = windowed(screen, 20);
    screen.rerender();
    await screen.settle();
    const revealed = () => JSON.parse(screen.host.__lingxiaTakeReveals()).map(r => r.id ?? r);
    const marks = () => screen.queryAll(n => /-aim-/.test(String(n.props.elementId ?? '')));
    /** Plays the device: lays the mark out, and builds the rows around the place it is asked to show. */
    const follow = async (count, place, what) => {
      assert.equal(marks().length, 1, `${name}: ${what}`);
      const [mark] = marks();
      assert.equal(Number(/-aim-([\d.]+)$/.exec(mark.props.elementId)[1]), place / count, `${name}: ${what}`);
      screen.layout(mark, { width: 1, height: 1 });
      assert.deepEqual(revealed(), [mark.props.elementId], `${name}: first the place of ${what}`);
      at.start = Math.max(0, place - 2);
      screen.rerender();
      screen.advance(60);
      const [target] = revealed();
      assert.ok(screen.queryAll(n => n.props.elementId === target).length === 1, `${name}: ${what} is built and shown: ${target}`);
      assert.equal(marks().length, 0);
      return target;
    };
    assert.deepEqual(marks(), []);
    assert.equal(screen.command('Mod+F'), true);
    const field = () => screen.queryAll(n => n.props.ariaLabel === 'Find text')[0];
    for (const [query, place, count, id] of [['Item 300', 300, 400, 'i300'], ['Cell 200.', 200, 400, null], ['line600()', 10, 15, 'c#p10']]) {
      at.start = 0;
      screen.type(field(), query);
      await screen.settle();
      screen.advance(100);
      revealed();
      const target = await follow(count, place, query);
      if (id) assert.ok(target.endsWith(`-b-${id}`), target);
    }
    at.start = 0;
    screen.press(screen.queryAll(n => n.props.ariaLabel === 'Jump')[0]);
    screen.advance(100);
    revealed();
    assert.ok((await follow(300, 280, 'the jump')).endsWith('-b-n280'));
    // One already built is shown at once, with no detour by its place.
    screen.type(field(), 'Item 300');
    at.start = 295;
    screen.advance(100);
    revealed();
    screen.layout(marks()[0], { width: 1, height: 1 });
    assert.ok(revealed()[0].endsWith('-b-i300'));
  }
});

test('any block the schema takes draws, in the reader and the editor', async () => {
  const words = '极限描述函数在自变量趋近某个值时的走向。';
  const blocks = {
    'code of 4,500 lines': codeBlock('a = 1; //\n'.repeat(4500), { language: 'ts', id: 'k' }),
    'code of 48,000 Chinese characters': codeBlock('注释说明极限的意义\n'.repeat(4800), { language: 'ts', id: 'k' }),
    'a paragraph of 48,000 Chinese characters': paragraph(words.repeat(2400), { id: 'k' }),
    'a table of 1,000 rows': table(['a', 'b', 'c'], Array.from({ length: 1000 }, (_, i) => [`${i}`, 'x', 'y']), { id: 'k' }),
    'a list of 1,500 items': list('bullet', Array.from({ length: 1500 }, (_, i) => listItem(`item ${i}`, { id: `i${i}` })), { id: 'k' }),
    'a callout of 4,500 paragraphs': callout('info', Array.from({ length: 4500 }, (_, i) => paragraph(`line ${i}`, { id: `i${i}` })), { id: 'k' }),
  };
  for (const [name, block] of Object.entries(blocks)) {
    for (const kind of ['JinshuView', 'JinshuEditor']) {
      const source = createJinshuSource({ key: 'any', defaultDoc: createDocument({ blocks: [paragraph('Before.', { id: 'a' }), block] }) });
      const screen = await renderPage(
        linked => `import { useView } from '@lingxia/view';
import { ${kind} } from ${JSON.stringify(`${linked}/src/${kind}/${kind}`)};
export function render() {
  const { actions } = useView();
  if (!actions?.syncDoc) return <view />;
  return <page><${kind} channel={actions.syncDoc} docKey="any" scrollable ${kind === 'JinshuEditor' ? 'confirmLeave={false}' : ''} /></page>;
}
`,
        { env: desk, channels: { syncDoc: (params, channel) => serveOn(source, params, channel) } },
      );
      windowed(screen);
      await screen.settle();
      screen.rerender();
      assert.ok(screen.queryAll(n => n.text === 'Before.').length === 1, `${kind}: ${name}`);
      assert.ok(screen.nodes.length > 12 && screen.nodes.length < 2000, `${kind}: ${name}: ${screen.nodes.length} nodes`);
    }
  }
});

test('a reader row costs one component per block, whatever items, rows or lines it holds, so scrolling builds it cheaply', async () => {
  const open = async blocks => {
    const doc = createDocument({ blocks });
    const screen = await renderPage(
      linked => `import { JinshuView } from ${JSON.stringify(`${linked}/src/JinshuView/JinshuView`)};
const doc = ${JSON.stringify(doc)};
export function render() { return <page><JinshuView doc={doc} scrollable /></page>; }
`,
      { env: desk },
    );
    const at = windowed(screen);
    screen.rerender({ env: { viewport: { width: 1000, height: 760 } } });
    return at.components;
  };
  const sized = size => [
    list('bullet', Array.from({ length: size }, (_, i) => listItem(`Item ${i}`, { id: `i${i}` })), { id: 'l' }),
    table(['A'], Array.from({ length: size }, (_, i) => [`${i}`]), { id: 't' }),
    codeBlock(Array.from({ length: size }, (_, i) => `a${i}();`).join('\n'), { language: 'ts', id: 'c' }),
  ];
  assert.equal(await open(sized(40)), await open(sized(2)));
});

test('a code block of any length opens with all its lines, each beside its number', async () => {
  for (const count of [1, 24, 25, 500]) {
    const code = Array.from({ length: count }, (_, i) => `line${i}();`).join('\n');
    const { screen, source } = await editorOver([paragraph('Before.', { id: 'a' }), codeBlock(code, { language: 'ts', id: 'k' })], desk);
    screen.press(screen.queryAll(n => n.tag === 'button' && n.props.ariaLabel?.startsWith('Edit code'))[0]);
    await screen.settle();
    const field = () => screen.queryAll(n => n.tag === 'textarea')[0];
    assert.equal(field().props.inputValue, code);
    assert.equal(field().props.maxRows, undefined, 'it grows with its text, so no line scrolls away from its number');
    screen.type(field(), `${code}\nlast();`);
    screen.blur(field());
    await screen.settle();
    assert.equal(source.getState().doc.blocks[1].code, `${code}\nlast();`);
  }
});

test('a wide table, a sheet pasted, nested lists and a long formula draw in part, in the reader and the editor', async () => {
  const sheet = (rows, columns) => table(Array.from({ length: columns }, (_, c) => `h${c}`), Array.from({ length: rows }, (_, r) => Array.from({ length: columns }, (_, c) => `r${r}c${c}`)), { id: 'k' });
  const nested = (count, each) => list('bullet', Array.from({ length: count }, (_, i) => listItem(`Item ${i}`, { id: `i${i}`, blocks: [list('bullet', Array.from({ length: each }, (_, j) => listItem(`Part ${i}.${j}`, { id: `n${i}-${j}` })), { id: `nl${i}` })] })), { id: 'k' });
  const { quote } = await import('./schema/index.ts');
  const blocks = {
    'table 59 by 20': [sheet(59, 20)],
    'table 59 by 50': [sheet(59, 50)],
    'table 5 by 300': [sheet(5, 300)],
    'forty tables of 12 by 6': Array.from({ length: 40 }, (_, i) => ({ ...sheet(12, 6), id: `t${i}`, rows: sheet(12, 6).rows.map((row, at) => ({ ...row, id: `t${i}-${at}` })) })),
    'a list of 59 with 20 nested each': [nested(59, 20)],
    'a quote of 40 quotes of 40': [quote(Array.from({ length: 40 }, (_, i) => quote(Array.from({ length: 40 }, (_, j) => paragraph(`Line ${i}.${j}`, { id: `q${i}-${j}` })), { id: `qq${i}` })), { id: 'k' })],
    'a formula of 400 terms': [mathBlock(Array.from({ length: 400 }, (_, i) => `\\frac{x_{${i}}^2}{\\sqrt{y_{${i}}}}`).join('+'), { id: 'k' })],
  };
  for (const [name, held] of Object.entries(blocks)) {
    for (const kind of ['JinshuView', 'JinshuEditor']) {
      const source = createJinshuSource({ key: 'wide', defaultDoc: createDocument({ blocks: [paragraph('Before.', { id: 'a' }), ...held] }) });
      const screen = await openIn(kind, 'wide', source);
      windowed(screen);
      await screen.settle();
      screen.rerender();
      assert.equal(screen.queryAll(n => n.text === 'Before.').length, 1, `${kind}: ${name}`);
      assert.ok(screen.nodes.length > 12 && screen.nodes.length < 3500, `${kind}: ${name}: ${screen.nodes.length} nodes`);
    }
  }
});

test('a wide table draws the columns near the screen, and keeps the one typed in and the one a match is in', async () => {
  const cells = Array.from({ length: 30 }, (_, r) => Array.from({ length: 60 }, (_, c) => `r${r}c${c}.`));
  const source = createJinshuSource({ key: 'cols', defaultDoc: createDocument({ blocks: [table(cells[0], cells.slice(1), { id: 't' })] }) });
  for (const kind of ['JinshuView', 'JinshuEditor']) {
    const screen = await openIn(kind, 'cols', source);
    await screen.settle();
    windowed(screen);
    screen.rerender();
    screen.rerender();
    const has = text => screen.queryAll(n => n.text === text).length === 1;
    /** Plays the device: marks `from` to before `to`, four columns each, are on screen. */
    const shows = (from, to) => {
      const marks = screen.queryAll(n => /-\d+$/.test(String(n.props.elementId ?? '')) && n.parent.children.length === 15);
      screen.visible(marks[0].parent.parent.parent, marks.slice(from, to).map((mark, i) => ({ id: mark.props.elementId, ratio: 1, top: i * 200 })));
    };
    assert.ok(has('r3c0.') && has('r3c23.') && !has('r3c24.'), kind);
    const nodes = screen.nodes.length;
    shows(5, 7);
    assert.ok(!has('r3c0.') && !has('r3c15.') && has('r3c16.') && has('r3c31.') && !has('r3c32.'), kind);
    assert.ok(Math.abs(screen.nodes.length - nodes) < nodes / 2, `${kind}: as many cells as before`);
    if (kind === 'JinshuEditor') {
      screen.press(screen.queryAll(n => n.tag === 'button' && /^Edit row 3, column 21\b/.test(n.props.ariaLabel ?? ''))[0]);
      await screen.settle();
      shows(12, 14);
      const field = () => screen.queryAll(n => n.tag === 'textarea')[0];
      assert.equal(field().props.inputValue, 'r3c20.', 'the open cell stays');
      screen.type(field(), 'typed');
      screen.blur(field());
      await screen.settle();
      assert.equal(source.getState().doc.blocks[0].rows[3].cells[20].runs[0].text, 'typed');
    }
    assert.equal(screen.command('Mod+F'), true);
    screen.type(screen.queryAll(n => n.props.ariaLabel === 'Find text')[0], 'r2c40.');
    await screen.settle();
    screen.advance(100);
    assert.equal(screen.queryAll(n => /#c40$/.test(String(n.props.elementId ?? ''))).length, 1, `${kind}: the cell found is drawn`);
    // Where the page is rows itself, a mark stands where its row is, and shows the cell once it is laid out.
    for (const mark of screen.queryAll(n => /-aim-/.test(String(n.props.elementId ?? '')))) screen.layout(mark, { width: 1, height: 1 });
    assert.ok(JSON.parse(screen.host.__lingxiaTakeReveals()).some(r => /#c40$/.test(r.id ?? r)), `${kind}: and shown`);
  }
});

test('fifty rows of thirty cells pasted from a sheet become a table', async () => {
  const { screen, source } = await editorOver([paragraph('Text', { id: 'p' }), paragraph('After', { id: 'q' })], desk);
  screen.press(openerOf(screen, 'p'));
  await screen.settle();
  const text = Array.from({ length: 50 }, (_, r) => Array.from({ length: 30 }, (_, c) => `r${r}c${c}`).join('\t')).join('\n');
  screen.paste(screen.queryAll(n => n.tag === 'textarea')[0], { text, selection: { start: 4, end: 4 } });
  await screen.settle();
  const [made] = source.getState().doc.blocks.filter(block => block.type === 'table');
  assert.deepEqual([made.rows.length, made.rows[0].cells.length], [50, 30]);
  assert.ok(screen.queryAll(n => n.text === 'r0c0').length === 1 && screen.nodes.length < 3500, `${screen.nodes.length} nodes`);
});

test('a suggestion works out its changes from the blocks it touches, and once: an edit elsewhere leaves them', async () => {
  const { applyOps, diffDocuments } = await import('./schema/index.ts');
  const { shownChange } = await import('./JinshuEditor/suggestionChanges.ts');
  const { changesIn } = await import('./source/together.ts');
  const { doc } = applyOps(createDocument({ title: 'Doc', blocks: mixedBlocks(100) }), [{ op: 'set-meta', lang: 'en' }]);
  const ops = [
    { op: 'edit', id: 'p3', find: 'Words 3', replace: 'Text' },
    { op: 'move', id: 'h2', to: { after: 'c17' } },
    { op: 'move', id: 'c18', to: { before: 'p4' } },
    { op: 'delete', id: 't5' },
    { op: 'insert', at: { end: 'doc' }, blocks: [paragraph('Last', { id: 'z' })] },
    { op: 'insert', at: { start: 'doc' }, blocks: [paragraph('First', { id: 'y' })] },
    { op: 'edit', id: 'z', find: 'Last', replace: 'Very last' },
    { op: 'update', id: 'a9', attributes: { runs: [run('One, changed')] } },
    { op: 'set-meta', title: 'New title' },
  ];
  const groups = changesIn(ops, doc).map((ops, i) => ({ id: `c${i}`, ops }));
  assert.deepEqual(groups.map(group => group.ops.map(op => ops.indexOf(op))), [[0], [1], [2], [3], [4, 6], [5], [7], [8]]);
  const changes = groups.map(group => shownChange(group, doc, 'json'));
  groups.forEach((group, i) => {
    const applied = applyOps(doc, group.ops);
    const shown = entry => ({ ...entry, toIndex: entry.kind === 'added' ? 0 : entry.toIndex, fromIndex: entry.kind === 'removed' ? 0 : entry.fromIndex });
    assert.deepEqual(changes[i].entries.map(shown), diffDocuments(doc, applied.doc).entries.filter(entry => entry.kind !== 'unchanged').map(shown), `change ${i}`);
  });
  assert.deepEqual(changes[7].title, { before: 'Doc', after: 'New title' });
  const edited = applyOps(doc, [{ op: 'edit', id: 'p12', find: 'Words', replace: 'Other words' }]).doc;
  groups.forEach((group, i) => assert.equal(shownChange(group, edited, 'json'), changes[i], `change ${i} is the same object`));
  const under = applyOps(doc, [{ op: 'edit', id: 'p3', find: 'and more', replace: 'and less' }]).doc;
  assert.notEqual(shownChange(groups[0], under, 'json'), changes[0]);
  const many = Array.from({ length: 20_000 }, (_, i) => ({ op: 'delete', id: `x${i}` }));
  assert.equal(changesIn(many, doc).length, 20_000);
});

test('a suggestion of any size opens in part, shows all of itself on a press, and is answered', async () => {
  const agent = { kind: 'agent', id: 'a', label: 'Agent' };
  const tables = Array.from({ length: 12 }, (_, i) => table(['a', 'b', 'c', 'd'], Array.from({ length: 60 }, (_, r) => ['1', '2', '3', `${i}.${r}`]), { id: `x${i}` }));
  const suggested = {
    'an insert of 200 blocks': [{ op: 'insert', at: { after: 'p3' }, markup: Array.from({ length: 200 }, (_, i) => `<p>New ${i}</p>`).join('') }],
    'an insert of a table of 400 rows': [{ op: 'insert', at: { after: 'p3' }, blocks: [table(['a', 'b'], Array.from({ length: 400 }, (_, r) => [`r${r}`, 'x']), { id: 'big' })] }],
    'twelve tables rewritten': tables.map(t => ({ op: 'replace', id: t.id, blocks: [{ ...t, rows: t.rows.map(row => ({ ...row, cells: row.cells.map(() => ({ runs: [{ text: 'new' }] })) })) }] })),
    'the whole document rewritten': [{ op: 'rewrite', markup: Array.from({ length: 150 }, (_, i) => `<p>Rewritten ${i}</p>`).join('') }],
  };
  for (const [name, ops] of Object.entries(suggested)) {
    const { screen, source } = await editorOver([...tables.slice(0, 2), ...mixedBlocks(30), ...tables.slice(2)], desk);
    const { problems } = applyBatch(source, { batchId: 's', origin: agent, base: source.getState().revision, mode: 'suggest', ops });
    assert.deepEqual(problems, [], name);
    await screen.settle();
    assert.equal(suggestionsOf(source).length, 1, name);
    const { blocks } = source.getState().doc;
    const lists = engineLists(screen, { height: 760, width: 1100 });
    await lists.scrollTo(name.startsWith('an insert') ? 1 + blocks.findIndex(block => block.id === 'p3') : 1);
    const all = () => screen.queryAll(n => n.tag === 'button' && /^Show (all|less)/.test(n.children[0]?.text ?? ''));
    // The card stands below its block, which can be higher than the screen.
    for (let i = 0; i < 8 && all().length === 0; i++) await lists.scrollBy(400);
    assert.ok(screen.nodes.length < 3500, `${name}: ${screen.nodes.length} nodes`);
    assert.ok(all().length > 0, `${name}: shown in part`);
    screen.press(all()[0]);
    await screen.settle();
    assert.ok(all().some(button => button.children[0].text === 'Show less') && screen.nodes.length < 3700, `${name}, all of it: ${screen.nodes.length} nodes`);
    screen.press(screen.queryAll(n => n.tag === 'button' && /^Accept( all)?$/.test(n.props.ariaLabel ?? n.children[0]?.text ?? ''))[0]);
    await screen.settle();
    assert.equal(suggestionsOf(source).length, 0, `${name} is taken`);
  }
});

test('Enter runs what it changes, the same with a suggestion of 59 changes on screen, in 100 blocks and in 800', async () => {
  const agent = { kind: 'agent', id: 'a', label: 'Agent' };
  const ran = [];
  for (const [count, isSuggested] of [[100, false], [100, true], [800, true]]) {
    const page = await editorOver([...Array.from({ length: 59 }, (_, i) => paragraph(`Early words ${i}`, { id: `e${i}` })), ...mixedBlocks(count)], desk);
    const { screen, source, at } = page;
    if (isSuggested) applyBatch(source, { batchId: 's', origin: agent, base: source.getState().revision, mode: 'suggest', ops: Array.from({ length: 59 }, (_, i) => ({ op: 'edit', id: `e${i}`, find: 'Early', replace: 'New' })) });
    await screen.settle();
    screen.press(openerOf(screen, 'e4'));
    await screen.settle();
    const enter = async () => {
      at.components = 0;
      screen.key(screen.queryAll(n => n.tag === 'textarea')[0], 'Enter', { selection: { start: 5, end: 5 } });
      await screen.settle();
      return at.components;
    };
    await enter();
    ran.push(await enter());
  }
  const [bare, small, large] = ran;
  assert.ok(small <= bare + 30 && large <= small + 5 && bare <= 60, `${ran} components`);
});

test('copying blocks writes each one as Markdown once, and none past what the clipboard takes', async () => {
  const { clipText } = await import('./JinshuEditor/blockClipboard.ts');
  const { documentToMarkdown } = await import('./schema/index.ts');
  const markdown = blocks => documentToMarkdown(createDocument({ blocks })).text.replace(/\n$/, '');
  // A frozen block says when it is read: its text is, once, and nothing else of the document.
  let reads = 0;
  const watched = (id, text) => ({ id, type: 'paragraph', get runs() { reads++; return [{ text }]; } });
  const blocks = Array.from({ length: 4000 }, (_, i) => watched(`w${i}`, `Paragraph ${i} of a long document, with some words.${'x'.repeat(1600)}`));
  assert.ok(clipText(blocks.slice(0, 40)).startsWith('Paragraph 0'));
  const once = reads;
  clipText(blocks.slice(0, 41));
  assert.ok(reads - once <= once / 40 + 1, `one block more reads that block: ${reads - once} after ${once} for 40`);
  reads = 0;
  assert.equal(clipText(blocks), null);
  assert.ok(reads < 1400, `select all stops at the limit: ${reads} of 4,000 blocks read`);

  const { quote, divider } = await import('./schema/index.ts');
  const mixed = [paragraph('One'), divider({ id: 'd' }), list('bullet', [listItem('a')]), list('bullet', [listItem('b')]), paragraph(''), list('bullet', [listItem('c')]), quote([paragraph('q')]), list('ordered', [listItem('1')]), table(['A'], [['1']])];
  assert.equal(clipText(mixed).replace('***', '---'), markdown(mixed));
});

test('Shift with an arrow runs one step, and Select all the blocks on screen, in 100 blocks and in 2,000', async () => {
  const ran = [];
  for (const count of [100, 2000]) {
    const page = await editorOver(mixedBlocks(count), desk);
    const { screen, at } = page;
    screen.press(openerOf(screen, 'p1'));
    await screen.settle();
    screen.key(screen.queryAll(n => n.tag === 'textarea')[0], 'Escape');
    await screen.settle();
    const field = () => screen.queryAll(n => n.tag === 'textarea' && /selected$/.test(n.props.ariaLabel ?? ''))[0];
    const reach = async all => {
      at.components = 0;
      if (all) screen.selectAll(field());
      else screen.key(field(), 'Shift+ArrowDown');
      await screen.settle();
      return at.components;
    };
    const step = await reach(false);
    const all = await reach(true);
    assert.equal(field().props.ariaLabel, `${page.source.getState().doc.blocks.length.toLocaleString('en')} blocks selected`);
    ran.push([step, all]);
  }
  assert.ok(ran.every(([step, all]) => step <= 45 && all <= 150), `${JSON.stringify(ran)} components`);
  assert.ok(ran[1][1] <= ran[0][1] + 5, `${JSON.stringify(ran)} components`);
});

test('a history of 200 steps builds those the panel shows, and one step more runs one row', async () => {
  const { screen, source, at } = await editorOver(mixedBlocks(20), desk);
  for (let i = 0; i < 200; i++) applyBatch(source, { batchId: `b${i}`, origin: { kind: 'person', id: 'me' }, base: source.getState().revision, mode: 'direct', ops: [{ op: 'edit', id: 'p1', find: i === 0 ? 'Words 1' : `Text ${i - 1}.`, replace: `Text ${i}.` }] });
  await screen.settle();
  const closed = screen.nodes.length;
  screen.press(screen.queryAll(n => n.tag === 'button' && n.props.ariaLabel === 'History')[0]);
  await screen.settle();
  screen.rerender();
  const steps = () => screen.queryAll(n => n.tag === 'button' && /show in the document$/.test(n.props.ariaLabel ?? '')).length;
  assert.ok(steps() > 5 && steps() < 90 && screen.nodes.length - closed < 1100, `${steps()} steps, ${screen.nodes.length - closed} nodes`);
  at.components = 0;
  applyBatch(source, { batchId: 'last', origin: { kind: 'person', id: 'me' }, base: source.getState().revision, mode: 'direct', ops: [{ op: 'edit', id: 'p1', find: 'Text 199.', replace: 'Last.' }] });
  await screen.settle();
  assert.ok(at.components <= 60, `${at.components} components`);
});

test('a comparison of forty changed tables draws, each in part with the rest a press away', async () => {
  const screen = await renderPage(linked => `import { JinshuDiff } from ${JSON.stringify(`${linked}/src/JinshuDiff/JinshuDiff`)};
import { createDocument, table } from ${JSON.stringify(`${linked}/src/schema/index`)};
const tables = (word: string) => createDocument({ blocks: Array.from({ length: 40 }, (_, i) => table(['a', 'b', 'c', 'd'], Array.from({ length: 200 }, (_, r) => [word, word, String(r), String(i)]), { id: 't' + i })) });
const [before, after] = [tables('old'), tables('new')];
export function render() { return <page><scroll className="h-full"><JinshuDiff before={before} after={after} /></scroll></page>; }`, { env: desk });
  windowed(screen);
  await screen.settle();
  assert.ok(screen.nodes.length < 3500, `${screen.nodes.length} nodes`);
  const all = screen.queryAll(n => n.tag === 'button' && /^Show all 200 rows/.test(n.children[0]?.text ?? ''));
  assert.ok(all.length > 0);
  screen.press(all[0]);
  await screen.settle();
  assert.ok(screen.nodes.length < 3700, `${screen.nodes.length} nodes with one whole`);
});

test('finding a block reads no text of the document; an atom is looked for in all of it once, then only in what changed', async () => {
  const { followIndex, indexOf } = await import('./schema/holdings.ts');
  let reads = 0;
  const counted = (holder, runs) => Object.defineProperty(holder, 'runs', { enumerable: true, get: () => (reads++, runs) });
  const words = i => [run('Words '), ownInline('x-app-due', { on: i }, 'due', { id: `atom-${i}` })];
  const part = i => i % 2 === 0
    ? counted({ id: `p${i}`, type: 'paragraph' }, words(i))
    : { id: `l${i}`, type: 'list', style: 'bullet', items: [counted({ id: `i${i}` }, words(i)), counted({ id: `j${i}` }, [run('More')])] };
  const doc = { ...createDocument({ title: 'Doc', blocks: [] }), blocks: Array.from({ length: 200 }, (_, i) => part(i)) };
  for (let i = 0; i < 200; i++) assert.equal(indexOf(doc).blockOf(i % 2 === 0 ? `p${i}` : `i${i}`), doc.blocks[i]);
  assert.equal(indexOf(doc).atomOf('i7'), undefined);
  assert.equal(reads, 0, 'no text read for a block');
  assert.equal(indexOf(doc).blockOf('atom-7'), doc.blocks[7]);
  assert.equal(indexOf(doc).atomOf('atom-8').attributes.on, 8);
  assert.equal(indexOf(doc).blockOf('nothing'), undefined);
  assert.equal(reads, 300, 'each text once');

  reads = 0;
  const edited = blocks => { const next = { ...doc, blocks }; followIndex(doc, next); return next; };
  const next = edited(doc.blocks.with(8, part(208)).with(9, counted({ id: 'q', type: 'paragraph' }, [run('Plain')])));
  assert.equal(indexOf(next).blockOf('atom-208'), next.blocks[8]);
  assert.equal(indexOf(next).blockOf('atom-8'), undefined);
  assert.equal(indexOf(next).blockOf('i9'), undefined);
  assert.equal(indexOf(next).hasRepeats, false);
  assert.ok(reads <= 3, `${reads} texts read`);
  // A block named as an atom elsewhere is, and the other way round.
  assert.equal(indexOf(edited(doc.blocks.with(9, paragraph('Clash', { id: 'atom-20' })))).hasRepeats, true);
  assert.equal(indexOf(edited(doc.blocks.with(9, paragraph([ownInline('x-app-due', {}, 'due', { id: 'p20' })], { id: 'q' })))).hasRepeats, true);
  assert.equal(indexOf({ ...doc, blocks: [...doc.blocks, paragraph('Clash', { id: 'atom-20' })] }).hasRepeats, true);
});

test('opening a paragraph of a long document and leaving it with Escape names nothing else in it; an edit names all of it once', async () => {
  const blocks = Array.from({ length: 300 }, (_, i) => paragraph([run(`Words ${i} `), ownInline('x-app-due', { on: i }, 'due', { id: `atom-${i}` })], { id: `p${i}` }));
  const { screen } = await editorOver(blocks, desk);
  const page = screen.host.__lingxiaPrepare.constructor('return globalThis')();
  const { set } = page.Map.prototype;
  const named = new Set();
  // A block's id, or an atom's, kept with the block that holds it.
  page.Map.prototype.set = function (key, value) {
    if (/^(atom-|p)\d/.test(key) && value?.runs) named.add(key);
    return set.call(this, key, value);
  };
  try {
    screen.press(openerOf(screen, 'p20'));
    await screen.settle();
    const field = () => screen.queryAll(n => n.tag === 'textarea')[0];
    screen.key(field(), 'Escape');
    await screen.settle();
    assert.deepEqual([...named], ['p20']);
    screen.press(openerOf(screen, 'p20'));
    await screen.settle();
    for (const [at, most] of [[2, 600], [1, 4], [1, 4]]) {
      named.clear();
      screen.key(field(), 'Enter', { selection: { start: at, end: at } });
      await screen.settle();
      assert.ok(named.size <= most, `Enter names ${named.size} of ${most}: ${[...named].slice(0, 8)}`);
    }
  } finally {
    page.Map.prototype.set = set;
  }
});

// What one step copies: a View cell copies and freezes all it is set to.

const agent = { kind: 'agent', id: 'a', label: 'Agent' };
/** While `step` runs: the objects the page freezes, and the ops, or places among them, it works out a change for (it keeps each by that array). */
async function workIn(screen, step) {
  const page = screen.host.__lingxiaPrepare.constructor('return globalThis')();
  const { freeze } = page.Object;
  const { set } = page.WeakMap.prototype;
  const seen = { copied: 0, workedOut: 0 };
  page.Object.freeze = value => (seen.copied++, freeze(value));
  page.WeakMap.prototype.set = function (key, value) {
    if (Array.isArray(key) && (typeof key[0] === 'number' || typeof key[0]?.op === 'string')) seen.workedOut++;
    return set.call(this, key, value);
  };
  try {
    await step();
    await screen.settle();
  } finally {
    page.Object.freeze = freeze;
    page.WeakMap.prototype.set = set;
  }
  return seen;
}

test('typing and Enter beside a pending rewrite, a long history and a conflict copy none of them, and work out no change again', async () => {
  const counts = {};
  for (const size of [100, 1000]) {
    const save = async () => ({ status: 'conflict', remoteDoc: createDocument({ title: 'Theirs', blocks: mixedBlocks(size) }), remoteVersion: 'v2' });
    const { source, screen } = await editorOver(mixedBlocks(size), desk, { save });
    const apply = batch => assert.deepEqual(applyBatch(source, { origin: agent, base: source.getState().revision, ...batch }).problems, []);
    for (let i = 0; i < size / 10; i++) apply({ batchId: `h${i}`, ops: [{ op: 'edit', id: `h${i}`, find: 'Section', replace: 'Part' }] });
    const markup = source.getState().doc.blocks.map(b => toBlockMarkup(b)).join('\n').replaceAll('and more', 'and much more');
    apply({ batchId: 'w', mode: 'suggest', ops: [{ op: 'rewrite', markup }] });
    apply({ batchId: 'e', mode: 'suggest', ops: [{ op: 'edit', id: 'p3', find: 'and more', replace: 'and less' }] });
    // The page hands in what it holds before the save goes on.
    const saving = source.save();
    await screen.settle();
    await saving;
    await screen.settle();
    assert.equal(suggestionsOf(source).length, 2);
    screen.press(openerOf(screen, 'p1'));
    await screen.settle();
    const field = () => screen.queryAll(n => n.tag === 'textarea')[0];
    const enter = () => screen.key(field(), 'Enter', { selection: { start: 3, end: 3 } });
    // The first outdates the rewrite, which is shown against the document it was made for from then on.
    enter();
    await screen.settle();
    counts[size] = { typed: await workIn(screen, () => screen.type(field(), 'abc')), entered: await workIn(screen, enter) };
  }
  for (const what of ['typed', 'entered']) {
    const [few, many] = [counts[100][what], counts[1000][what]];
    assert.ok(many.copied <= few.copied + 10, `${what}: ${JSON.stringify(counts)}`);
    assert.equal(many.workedOut, 0, `${what}: ${JSON.stringify(counts)}`);
  }
});

test('a document nested as deep as one may be is drawn, read and edited, on a desktop and a phone', async () => {
  let deepest = paragraph('The deepest words', { id: 'deep' });
  for (let i = 0; i < 6; i++) deepest = list('bullet', [listItem(`Item ${i}`, { id: `i${i}`, blocks: [deepest] })], { id: `l${i}` });
  for (let i = 0; i < 9; i++) deepest = callout('info', [deepest], { title: 'Note', id: `n${i}` });
  const blocks = [paragraph('Top', { id: 'top' }), columns([[deepest], [paragraph('Beside', { id: 'beside' })]], { id: 'c' })];
  for (const env of [desk, phone]) {
    for (const kind of ['JinshuView', 'JinshuEditor']) {
      const source = createJinshuSource({ key: 'deep', defaultDoc: createDocument({ title: 'Deep', blocks }) });
      const screen = await openIn(kind, 'deep', source, env);
      await screen.settle();
      windowed(screen);
      screen.rerender();
      await screen.settle();
      assert.ok(JSON.stringify(screen.nodes.map(n => [n.text, n.props.ariaLabel])).includes('The deepest words'), `${kind}, ${env.sizeClass}`);
    }
  }
});

test('more paragraphs pasted than a document holds keep all their words, the last ones in fewer paragraphs, and it says why', async () => {
  const lines = Array.from({ length: 5_100 }, (_, i) => `line ${i}`);
  for (const [name, event] of [['text', { text: lines.join('\n\n') }], ['HTML', { text: lines.join('\n'), html: lines.map(line => `<p>${line}</p>`).join('') }]]) {
    const { source, screen } = await editorOver([paragraph('Before. ', { id: 'a' }), paragraph('After.', { id: 'z' })], desk);
    screen.press(openerOf(screen, 'a'));
    await screen.settle();
    const res = screen.paste(screen.queryAll(n => n.tag === 'textarea')[0], { ...event, selection: { start: 8, end: 8 } });
    await screen.settle();
    const { blocks } = source.getState().doc;
    assert.ok(res.prevented && blocks.length > 4_900 && blocks.length <= 5_000, `${name}: ${blocks.length}`);
    assert.deepEqual(blocks.map(b => plainText(b.runs)).join('\n').match(/line \d+/g), lines, name);
    assert.deepEqual([plainText(blocks[1].runs), plainText(blocks.at(-1).runs)], ['line 1', 'After.'], name);
    assert.ok(screen.getByText('The document is full: it holds at most 5,000 blocks.'), name);
  }
});
