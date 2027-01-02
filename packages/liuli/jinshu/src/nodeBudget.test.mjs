// What a page builds of a document larger than one page can hold, with lists that keep rows as the engine does.
// What follows from the plan alone is asked of the plan; pages are drawn for the worst of it, in turns over the hosts and
// screens. With JINSHU_ALL_SCREENS set every document is drawn in every host on every screen, which takes a quarter of an hour.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { renderPage } from './testing/harness.mjs';
import { engineLists } from './testing/engineLists.mjs';
import { callout, codeBlock, createDocument, details, heading, image, inlineMath, list, listItem, mathBlock, paragraph, quote, run, table } from './schema/index.ts';
import { denseDocuments, envOf, FORMULAS, SCREENS, seq, terms, underCallouts } from './testing/denseDocuments.mjs';
import { codeParts, coloredRuns } from './internal/codeParts.ts';
import { CHANGE_FRAME, MOST_SHOWN, READER_FRAME, ROOM, screenOf, shapeOf, tallestTable } from './internal/cost.ts';
import { mathWeight, MOST_MATH } from './internal/mathParse.ts';
import { planRows } from './internal/plan.ts';
import { agentAs, applyBatch, createJinshuSource, serveOn, suggestionsOf } from './testing/source.mjs';

const isFull = Boolean(process.env.JINSHU_ALL_SCREENS);

const desk = { sizeClass: 'regular', pointer: 'fine', viewport: { width: 1100, height: 760 } };
const agent = { kind: 'agent', id: 'a', label: 'Agent' };
const reader = (doc, props = '', env = desk) => renderPage(linked => `import { useView } from '@lingxia/view';
import { JinshuView } from ${JSON.stringify(`${linked}/src/index`)};
import { createRegistry, defineBlock } from ${JSON.stringify(`${linked}/src/schema/index`)};
const registry = createRegistry({ blocks: [defineBlock({ type: 'x-school-quiz', version: 1, content: 'none', aiDescription: 'A quiz', attributesSchema: { type: 'object' }, fallbackText: () => '' })] });
export function render() { return <page><JinshuView doc={useView().data.doc} registry={registry} userSelect="none" ${props} /></page>; }`, { env, data: { doc } });
async function editor(doc, act, props = 'scrollable', env = desk) {
  const source = createJinshuSource({ key: 'd', defaultDoc: doc });
  act?.(source);
  const page = await renderPage(linked => `import { useView } from '@lingxia/view';
import { JinshuEditor } from ${JSON.stringify(`${linked}/src/JinshuEditor/JinshuEditor`)};
export function render() {
  const { actions } = useView();
  return actions?.syncDoc ? <page><JinshuEditor channel={actions.syncDoc} docKey="d" confirmLeave={false} ${props} /></page> : <view />;
}`, { env, channels: { syncDoc: (params, channel) => serveOn(source, params, channel) } });
  await page.settle();
  return Object.assign(page, { source });
}
const comparison = (before, after, env = desk) => renderPage(linked => `import { useView } from '@lingxia/view';
import { JinshuDiff } from ${JSON.stringify(`${linked}/src/JinshuDiff/JinshuDiff`)};
export function render() { const { before, after } = useView().data; return <page><JinshuDiff before={before} after={after} /></page>; }`, { env, data: { before, after } });
const textOf = node => (node.text ?? '') + (node.children ?? []).map(textOf).join('');
const words = (id, runs = 'Some words') => paragraph(runs, { id });
const EMPTY = createDocument({ blocks: [] });
/** Each host of a document, drawn on a screen. */
const HOSTS = {
  reader: (doc, env) => reader(doc, '', env),
  'scrolling reader': (doc, env) => reader(doc, 'scrollable', env),
  editor: (doc, env) => editor(doc, undefined, 'scrollable', env),
  comparison: (doc, env) => comparison(EMPTY, doc, env),
  'editor in a scroll': (doc, env) => editor(doc, undefined, '', env),
  'typewriter editor': (doc, env) => editor(doc, undefined, 'scrollable typewriterMode', env),
};
/** The most nodes one page takes. */
const MOST = 4_096;
const fieldOf = page => page.queryAll(n => n.tag === 'textarea')[0];
/** Opens a field on screen, a formula's if there is one; with one open, types in it. Tells whether it typed. */
async function write(page) {
  const field = fieldOf(page);
  if (field) page.type(field, `${field.props.inputValue}x`);
  else {
    const openers = page.queryAll(n => n.tag === 'button' && /^Edit /.test(n.props.ariaLabel ?? ''));
    const opener = openers.find(n => n.props.ariaLabel.startsWith('Edit equation')) ?? openers.at(-1);
    if (opener) page.press(opener);
  }
  await page.settle();
  return field !== undefined;
}
/** Scrolls down through the page, writing in it on the way; every stop has to fit, rest, and have no empty box within `near` screens. Gives the most nodes. */
async function scrollThrough(page, [width, height], at, { stretch, isWriting = false, near = 1 / 3 } = {}) {
  const lists = engineLists(page, { width, height, stretch });
  let stop = await lists.scrollTo(0);
  let [most, typed] = [0, 0];
  for (let i = 0; ; i++) {
    const where = `${at}, stop ${i}, row ${stop.row}`;
    const check = ({ nodes, settled, nearest }, what) => {
      most = Math.max(most, nodes);
      assert.ok(nodes < MOST, `${what}: ${nodes} nodes`);
      assert.ok(settled, `${what}: never rests`);
      // Half a screen, less what heights not yet measured can be off.
      assert.ok(nearest > near, `${what}: a row left empty ${nearest} screens away`);
    };
    check(stop, where);
    if (stop.isEnd || i === (isFull ? 13 : 4)) {
      if (isWriting) assert.ok(typed > 0, `${at}: nothing to type in`);
      return most;
    }
    if (isWriting) {
      for (let k = 0; k < 2; k++) {
        if (await write(page)) typed++;
        check(await lists.scrollBy(0), `${where}, a field open`);
      }
    }
    stop = await lists.scrollBy(height * [0.45, 0.9, 1.7, 3][i % 4]);
  }
}

const nodesIn = node => 1 + (node.children ?? []).reduce((total, child) => total + nodesIn(child), 0);
const formulas = page => page.queryAll(n => n.tag === 'scroll' && n.children[0]?.children?.length === 1 && n.parent.children[0] === n && n.parent.props.ariaLabel !== undefined).map(nodesIn);
const written = page => page.queryAll(n => n.tag === 'text' && /\\(frac|begin|int)/.test(n.text ?? '')).length;

test('a formula draws as one whatever is around it, and as written only when one page could not hold it', async () => {
  for (const [latex, many] of [[FORMULAS.derivation, 10], [FORMULAS.matrix, 2], [terms(100), 1]]) {
    const page = await reader(createDocument({ blocks: Array.from({ length: many }, (_, i) => mathBlock(latex, { id: `m${i}` })) }));
    assert.equal(written(page), 0);
    const [drawn] = formulas(page);
    assert.ok(Math.abs(drawn - mathWeight(latex).nodes) <= 2, `${drawn} nodes, ${mathWeight(latex).nodes} counted`);
  }
  const { nodes } = mathWeight(terms(100));
  assert.ok(nodes > 2_000 && nodes < MOST_MATH, `${nodes}`);
  assert.equal(written(await reader(createDocument({ blocks: [mathBlock(terms(400), { id: 'm' })] }))), 1);
});

/** What is built together of `shape` from `y` down, its `small` parts as such: `{ from, to, nodes }` for the whole and for each row of a list. */
function piecesOf(shape, y, small, pieces, piece) {
  const at = small?.has(shape.id) ? shape.small : shape.whole;
  piece.nodes += at.nodes;
  let [height, tallest] = [at.px, 0];
  for (const row of shape.rows ?? []) {
    const own = shape.isList ? { nodes: 0 } : piece;
    const px = piecesOf(row, y + height, small, pieces, own);
    if (shape.isList) pieces.push(Object.assign(own, { from: y + height, to: y + height + px }));
    if (shape.isBeside) tallest = Math.max(tallest, px);
    else height += px;
  }
  return height + tallest;
}

test('no two screens of a document of any density are planned for more than a page draws, nor the three a list may ask for', () => {
  for (const [name, doc] of denseDocuments()) {
    for (const size of SCREENS) {
      const screen = screenOf(envOf(size));
      const shapes = doc.blocks.map(block => shapeOf(block, screen));
      // A list that scrolls by itself builds two screens; one in a row, or in the page's scroll, up to three.
      for (const [host, most, isTold] of [['reader', MOST_SHOWN, false], ['editor', 1.06 * ROOM, true]]) {
        const plan = planRows(shapes, screen, { most, isTold });
        const pieces = [];
        let y = 0;
        shapes.forEach((shape, i) => {
          const piece = { from: y, nodes: 0, isTop: true };
          pieces.push(piece);
          y += piecesOf(shape, y, plan.smallIn(i), pieces, piece);
          piece.to = y;
        });
        const height = size[1];
        for (let top = -height; top < y; top += height / 8) {
          const within = (from, to, which) => pieces.reduce((sum, piece) => (which(piece) && piece.from < to && piece.to > from ? sum + piece.nodes : sum), 0);
          const at = `${name}, ${host}, ${size.join(' x ')}, from ${top}`;
          const two = within(top, top + 2 * height, () => true);
          assert.ok(two <= ROOM, `${at}, two screens: ${two} nodes`);
          const three = isTold ? within(top - height / 2, top + 2.5 * height, piece => !piece.isTop) + within(top, top + 2 * height, piece => piece.isTop) : within(top, top + 3 * height, () => true);
          assert.ok(three <= most, `${at}, three screens: ${three} nodes`);
        }
      }
    }
  }
});

// The ones that come closest to the limit, or build by lists in lists, in columns, sideways or with players.
const WORST = /^(3 columns of 5|12 times|3 columns of 50|60 code|a table|40 lines|20 open|10 quotes|40 recordings)/;
Object.keys(HOSTS).forEach((host, turn) => {
  test(`a document of any density draws at every place of a scroll: ${host}`, async t => {
    const documents = isFull ? denseDocuments() : denseDocuments().filter(([name]) => WORST.test(name)).filter((_, i) => i % 2 === turn % 2);
    for (const [i, [name, doc]] of documents.entries()) {
      for (const screen of isFull ? SCREENS : [SCREENS[(i + turn) % SCREENS.length]]) {
        const at = `${name}, ${host}, ${screen.join(' x ')}`;
        for (const isWriting of !host.includes('editor') ? [false] : isFull ? [false, true] : [true]) {
          const most = await scrollThrough(await HOSTS[host](doc, envOf(screen)), screen, at, { isWriting });
          t.diagnostic(`${most} ${at}${isWriting ? ', writing' : ''}`);
        }
      }
    }
  });
});

const denseNamed = start => denseDocuments().find(([name]) => name.startsWith(start))[1];

test('rows of other heights than they were thought to have draw at every place, however far off that was', async () => {
  const cases = [['12 times', 'scrolling reader', 1, 0.75], ['20 open', 'editor', 0, 0.35], ['30 callouts', 'reader', 0, 0.35], ['60 code', 'reader', 3, 0.5], ['40 lines', 'comparison', 1, 0.5], ['a table of 200', 'editor', 2, 1.5]];
  for (const [name, host, at, stretch] of cases) {
    for (const screen of isFull ? SCREENS : [SCREENS[at]]) {
      // Far off, less than that is built around the screen, but all on it is.
      const at = `${name}, ${host}, ${screen.join(' x ')}, ${stretch} times as high`;
      const most = await scrollThrough(await HOSTS[host](denseNamed(name), envOf(screen)), screen, at, { stretch, near: stretch < 0.7 ? 0 : 1 / 3 });
      // The count holds them, not luck: what it leaves out is a few boxes around the lists.
      assert.ok(most < MOST_SHOWN + 100, `${at}: ${most} nodes`);
    }
  }
});

test('a block being dragged stays drawn wherever the page scrolls with it', async () => {
  for (const [name, at, stretch] of [['12 times', 0, 1], ['20 open', 2, 1], ['200 paragraphs', 3, 1], ['12 times', 1, 0.5]]) {
    for (const screen of isFull ? SCREENS : [SCREENS[at]]) {
      const page = await editor(denseNamed(name), undefined, 'scrollable', envOf(screen));
      const lists = engineLists(page, { width: screen[0], height: screen[1], stretch });
      for (const [row, way] of [[2, 1], [9, -1]]) {
        const check = ({ nodes, settled, blank }, what) => {
          const where = `${name}, ${screen.join(' x ')}, row ${row}, ${what}`;
          assert.ok(nodes < MOST, `${where}: ${nodes} nodes`);
          assert.ok(settled, `${where}: never rests`);
          assert.deepEqual(blank, [], where);
        };
        check(await lists.scrollTo(row), 'before');
        const drawn = nodesIn(lists.rowAt(row));
        check(await lists.lift(row), 'lifted');
        for (let i = 0; i < 5; i++) {
          const stop = await lists.scrollBy(way * screen[1] * 0.7);
          check(stop, `held, step ${i}`);
          // Less of it only where the page has no room for all of it beside what it is dragged past.
          const now = nodesIn(lists.rowAt(row));
          assert.ok(now === drawn || stop.nodes - now + drawn > ROOM, `${name}, ${screen.join(' x ')}, row ${row}, step ${i}: ${now} of ${drawn} nodes, ${stop.nodes} on the page`);
        }
        check(await lists.lift(), 'let go');
        check(await lists.scrollBy(-way * screen[1] * 2), 'after');
      }
    }
  }
});

test('typing in a list of formulas among formulas keeps what is typed wherever the page goes', async () => {
  for (const [i, [items, fractions]] of [[12, 9], [24, 4], [16, 6]].entries()) {
    for (const screen of isFull ? SCREENS : [SCREENS[i]]) {
      const page = await editor(underCallouts(items, fractions), undefined, 'scrollable', envOf(screen));
      const lists = engineLists(page, { width: screen[0], height: screen[1] });
      const check = ({ nodes, settled, blank }, what) => {
        const at = `${items} items of ${fractions}, ${screen.join(' x ')}, ${what}`;
        assert.ok(nodes < MOST, `${at}: ${nodes} nodes`);
        assert.ok(settled, `${at}: never rests`);
        assert.deepEqual(blank, [], at);
      };
      check(await lists.scrollTo(7), 'opened');
      const opener = () => page.queryAll(n => n.tag === 'button' && /write here/.test(n.props.ariaLabel ?? ''))[0];
      for (let i = 0; i < 24 && !opener(); i++) check(await lists.scrollBy(screen[1] * 0.4), `on the way ${i}`);
      page.press(opener());
      await page.settle();
      const field = () => fieldOf(page);
      check(await lists.scrollBy(0), 'a field open');
      for (let i = 1; i <= 3; i++) {
        page.type(field(), `write here ${'x'.repeat(i)}`);
        await page.settle();
        check(await lists.scrollBy(0), `typed ${i}`);
      }
      for (const row of [6, 5, 4, 7]) check(await lists.scrollTo(row), `scrolled to row ${row}`);
      // The list itself drops a row more than a screen away; the words are there when it is back.
      for (let i = 0; i < 24 && !field(); i++) check(await lists.scrollBy(screen[1] * 0.4), `back ${i}`);
      assert.equal(field().props.inputValue, 'write here xxx');
    }
  }
});

test('a window dragged wider or narrower weighs a block again only now and then', () => {
  for (const [at, isFullWidth, most] of [['a column of text', false, 4], ['the full width', true, 14]]) {
    let reads = 0;
    const block = { ...words('p'), get runs() { reads++; return [run('Some words in '), run('bold', { bold: true })]; } };
    for (let width = 1200; width > 600; width -= 4) for (const height of [760, 740]) shapeOf(block, screenOf(envOf([width, height]), isFullWidth));
    assert.ok(reads <= most, `${at}: read ${reads} times`);
  }
});

test('opening a document colors no code but what is drawn', t => {
  const block = codeBlock(seq(300, i => `const total${i} = sum(${i}, "part") // step ${i}`).join('\n'), { id: 'c', language: 'ts' });
  // Coloring reads letter by letter.
  let letters = 0;
  const { test: tests } = RegExp.prototype;
  t.mock.method(RegExp.prototype, 'test', function (text) { if (text?.length === 1) letters++; return tests.call(this, text); });
  shapeOf(block, screenOf(desk));
  assert.equal(letters, 0);
  coloredRuns(codeParts(block).parts[0], 'ts');
  assert.ok(letters > 0);
});

test('reading far through an ordinary document renders the page no more, and leaves no row empty', async () => {
  const doc = createDocument({ blocks: seq(80, i => [
    heading(2, `Part ${i}`, { id: `h${i}` }),
    paragraph([run('What a '), run('limit', { bold: true }), run(` says of a function near a point, for the ${i}th time. `.repeat(4)), run('More', { link: 'https://example.com' })], { id: `a${i}` }),
    list('bullet', seq(3, k => listItem([run('A '), run('case', { italic: true }), run(` of it, number ${k}`)], { id: `l${i}-${k}` })), { id: `l${i}` }),
    codeBlock(seq(8, k => `const value${k} = compute(${i}, "${k}"); // step ${k}`).join('\n'), { id: `c${i}`, language: 'ts' }),
    paragraph('The words go on for some lines more. '.repeat(6), { id: `b${i}` }),
  ]).flat() });
  for (const host of ['scrolling reader', 'editor']) {
    const lists = engineLists(await HOSTS[host](doc, envOf(SCREENS[0])), { width: 390, height: 844 });
    await lists.scrollTo(0);
    for (let i = 0; i < 50; i++) {
      const { renders, nearest } = await lists.scrollBy(844 * 0.8);
      assert.equal(renders, 0, `${host}, step ${i}: renders`);
      assert.equal(nearest, Infinity, `${host}, step ${i}: a row left empty ${nearest} screens away`);
    }
  }
});

/** Notes as a lecture gives them: words, a list, a formula every few paragraphs, some code. */
const lecture = createDocument({ title: 'Fields', blocks: seq(24, i => [
  paragraph(`Part ${i}: the field at a point is what a small charge there would feel, whatever made it.`, { id: `a${i}` }),
  paragraph([run('Gauss', { bold: true }), run(' counts the lines that leave a closed surface, and finds '), inlineMath('Q/\\varepsilon_0'), run('.')], { id: `b${i}` }),
  mathBlock(Object.values(FORMULAS)[i % 3], { id: `m${i}` }),
  list('bullet', ['Charge', 'Current', 'Flux'].map((word, k) => listItem(word, { id: `l${i}-${k}` })), { id: `l${i}` }),
  codeBlock('for step in range(100):\n    field[step] = solve(step)', { id: `c${i}`, language: 'python' }),
]).flat() });

test('formulas in a row and in lecture notes are drawn as such, wherever they stand', async () => {
  const each = (latex, count, prefix = 'm') => seq(count, i => mathBlock(latex, { id: `${prefix}${i}` }));
  const documents = { 'lecture notes': lecture };
  for (const [name, latex] of Object.entries(FORMULAS)) {
    documents[`10 of ${name}`] = createDocument({ blocks: each(latex, 10) });
    documents[`200 of ${name}`] = createDocument({ blocks: each(latex, 200) });
    documents[`${name} in 30 items of a list`] = createDocument({ blocks: [list('bullet', seq(30, i => listItem('An item', { id: `i${i}`, blocks: each(latex, 1, `m${i}-`) })), { id: 'l' })] });
    documents[`${name} in callouts of three`] = createDocument({ blocks: seq(20, i => callout('info', each(latex, 3, `m${i}-`), { id: `c${i}` })) });
  }
  for (const [name, doc] of Object.entries(documents)) {
    for (const size of SCREENS) {
      const screen = screenOf(envOf(size));
      // A tall window holds more of the longest ones back to back than a page draws.
      if (size === SCREENS[3] && name !== 'lecture notes') continue;
      for (const options of [{ most: MOST_SHOWN }, { isTold: true }]) {
        const plan = planRows(doc.blocks.map(block => shapeOf(block, screen)), screen, options);
        assert.ok(doc.blocks.every((_, i) => !plan.smallIn(i)), `${name}, ${size.join(' x ')}: some planned as LaTeX`);
      }
    }
  }
  const drawn = [['lecture notes', 'editor', 2], ['200 of derivation', 'scrolling reader', 0], ['200 of matrix', 'editor', 2], ['matrix in callouts of three', 'reader', 2], ['derivation in 30 items of a list', 'editor', 0]];
  for (const [name, host, at] of isFull ? Object.keys(documents).flatMap(name => [[name, 'reader', 2], [name, 'editor', 2], [name, 'scrolling reader', 0]]) : drawn) {
    const screen = SCREENS[at];
    const page = await HOSTS[host](documents[name], envOf(screen));
    const lists = engineLists(page, { width: screen[0], height: screen[1] });
    for (let i = 0; i < 5; i++) {
      const { nodes, blank, settled, isEnd } = i === 0 ? await lists.scrollTo(0) : await lists.scrollBy(screen[1] * 1.7);
      const where = `${name}, ${host}, ${screen.join(' x ')}, stop ${i}`;
      assert.ok(nodes < MOST && settled && blank.length === 0, `${where}: ${nodes} nodes`);
      assert.equal(written(page), 0, `${where}: as LaTeX`);
      if (isEnd) break;
      assert.ok(formulas(page).some(count => count > 60), `${where}: none drawn`);
    }
  }
});

test('a table that fits does not scroll by itself, however long it is', async () => {
  for (const [rows, columns] of [[60, 4], [400, 6], [200, 12]]) {
    const doc = createDocument({ blocks: [paragraph('Alpha', { id: 'a' }), table(seq(columns, c => `h${c}`), seq(rows, r => seq(columns, c => `${r}.${c}`)), { id: 't' })] });
    for (const screen of SCREENS) {
      assert.equal(tallestTable(doc.blocks[1], screenOf(envOf(screen))), undefined, `${rows} x ${columns}, ${screen.join(' x ')}`);
      for (const host of isFull ? ['reader', 'editor'] : rows === 200 && screen === SCREENS[3] ? ['editor'] : []) {
        const page = await HOSTS[host](doc, envOf(screen));
        await scrollThrough(page, screen, `${rows} x ${columns}, ${host}`);
        assert.equal(page.queryAll(n => n.tag === 'list' && n.props.maxHeight !== undefined).length, 0, `${rows} x ${columns}, ${host}, ${screen.join(' x ')}`);
      }
    }
  }
});

test('a formula too deep to draw is shown as it was written', async () => {
  const deep = (open, close, n) => open.repeat(n) + 'x' + close.repeat(n);
  const latexes = [deep('{', '}', 5_000), '\\sqrt'.repeat(5_000) + 'x', deep('\\frac{1}{', '}', 70), deep('x^{', '}', 40), deep('\\sqrt[', ']{2}', 300)];
  const doc = createDocument({ blocks: latexes.flatMap((latex, i) => [mathBlock(latex, { id: `m${i}` }), paragraph([inlineMath(latex)], { id: `p${i}` })]) });
  for (const host of Object.keys(HOSTS)) {
    const page = await HOSTS[host](doc, desk);
    const lists = engineLists(page);
    const left = new Set(latexes);
    for (let stop, i = 0; !stop?.isEnd; i++) {
      stop = await lists.scrollTo(i);
      for (const { text } of page.queryAll(n => n.tag === 'text' && left.has(n.text))) left.delete(text);
    }
    assert.deepEqual([...left].map(latex => latex.slice(0, 20)), [], host);
  }
  // In blocks as deep as a document has them too, however the formula nests; with few around it, it is drawn.
  const around = (count, block, id) => {
    for (let i = 0; i < count; i++) block = callout('info', [block], { id: `${id}${i}` });
    return { id: `k${id}`, type: 'columns', columns: [{ id: `${id}k0`, blocks: [block] }, { id: `${id}k1`, blocks: [words(`${id}beside`)] }] };
  };
  const nested = count => createDocument({ blocks: [deep('\\frac{1}{', '}', 12), deep('\\begin{pmatrix}', '\\end{pmatrix}', 10)].map((latex, i) => around(count, mathBlock(latex, { id: `m${i}` }), `c${i}-`)) });
  for (const [host, open] of [['reader', doc => reader(doc)], ['editor', doc => editor(doc, undefined, '')], ['comparison', doc => comparison(EMPTY, doc)]]) {
    assert.equal(written(await open(nested(14))), 2, host);
    assert.equal(written(await open(nested(4))), 0, host);
  }
});

test('what an agent writes is drawn however long it gets, wherever it is read', async () => {
  const escaped = text => text.replaceAll('&', '&amp;').replaceAll('<', '&lt;');
  const cases = [
    ['paragraphs', 160, i => `<p>So <b>it</b> follows, <i>line</i> ${i}.</p>`, i => `${i}.`],
    ['code', 44, i => `<code language="ts">const a${i} = f(${i}, "x"); // step\nreturn a${i};</code>`, i => `a${i}`],
    ['formulas', 8, i => `<math>${escaped(FORMULAS.matrix)}</math><p>After ${i}.</p>`, i => `After ${i}.`],
  ];
  for (const [name, count, piece, last] of cases) {
    const page = await editor(createDocument({ blocks: [words('a'), words('b')] }), undefined, 'scrollable', envOf(SCREENS[0]));
    const lists = engineLists(page, { width: SCREENS[0][0], height: SCREENS[0][1] });
    const stream = agentAs(page.source, agent).stream({ at: { after: 'a' } });
    for (let i = 0; i < count; i++) {
      assert.deepEqual(stream.push(piece(i)).problems, [], name);
      if (i % 4 === 3) {
        await new Promise(resolve => setTimeout(resolve, 60));
        await page.settle();
      }
    }
    const shows = text => page.nodes.some(n => n.tag === 'text' && textOf(n).includes(text));
    let [stop, isList] = [await lists.scrollTo(0), false];
    for (let i = 0; i < 40 && !shows(last(count - 1)); i++) {
      isList ||= page.queryAll(n => n.tag === 'list').length > 1;
      assert.ok(stop.nodes < MOST && stop.settled && stop.blank.length === 0, `${name}, stop ${i}: ${stop.nodes} nodes`);
      stop = await lists.scrollBy(SCREENS[0][1]);
    }
    assert.ok(shows(last(count - 1)), `${name}: its end is not reached`);
    assert.ok(isList, `${name}: too little for a list of its own`);
  }
});

const suggest = ops => source => {
  const { problems } = applyBatch(source, { batchId: 's', origin: agent, base: source.getState().revision, mode: 'suggest', ops });
  assert.deepEqual(problems, []);
};
/** The tables or formulas first, so that the suggestion is on the first screen. */
const suggested = async (blocks, ops) => {
  const page = await editor(createDocument({ blocks: [...blocks, ...Array.from({ length: 40 }, (_, i) => paragraph(`Words ${i}`, { id: `p${i}` }))] }), suggest(ops));
  assert.equal(suggestionsOf(page.source).length, 1);
  return page;
};
const answers = page => page.queryAll(n => n.tag === 'button' && n.props.ariaLabel === 'Accept this change').length;

/** `count` runs, every other one bold. */
const mixed = count => seq(count, i => run(i % 2 ? 'b' : 'a', i % 2 ? { bold: true } : {}));

test('a table of few rows and many columns is drawn, however many marks its cells have', async () => {
  for (const [columns, rows, runs] of [[52, 2, 40], [52, 5, 16], [13, 2, 150]]) {
    const cells = seq(columns, () => mixed(runs));
    const doc = createDocument({ blocks: [table(cells, seq(rows - 1, () => cells), { id: 't' })] });
    for (const [host, draw] of [['reader', reader], ['editor', (one, props, env) => editor(one, undefined, 'scrollable', env)]]) {
      const page = await draw(doc, '', envOf([390, 844]));
      const { nodes } = await engineLists(page).scrollTo(0);
      assert.ok(nodes < MOST, `${host}: ${rows} rows of ${columns} columns, ${nodes} nodes`);
    }
  }
});

test('a suggestion that only formats a long text shows the first of it', async () => {
  const page = await suggested([paragraph('word '.repeat(2_100), { id: 'long' })], [{ op: 'edit', id: 'long', find: 'word '.repeat(2_100), replace: '<b>word</b> '.repeat(2_100) }]);
  const { nodes } = await engineLists(page).scrollTo(0);
  assert.ok(nodes < MOST, `${nodes} nodes`);
  assert.ok(page.queryAll(n => /^word word .*…$/.test(textOf(n))).length > 0);
});

test('a match among formulas that are not drawn is found, drawn and shown', async () => {
  const blocks = Array.from({ length: 60 }, (_, i) => mathBlock(FORMULAS.derivation, { id: `m${i}` }));
  blocks[40] = callout('info', [mathBlock(FORMULAS.derivation, { id: 'in' }), paragraph('The needle', { id: 'n' })], { id: 'c' });
  for (const props of ['hasFind scrollable', 'hasFind']) {
    const page = await reader(createDocument({ blocks }), props);
    const first = props.endsWith('scrollable') ? 1 : 0;
    const lists = engineLists(page);
    await lists.scrollTo(0);
    const found = () => page.queryAll(n => String(n.props.elementId ?? '').endsWith('-b-n')).length;
    assert.equal(found(), 0);
    assert.equal(page.command('Mod+F'), true);
    page.type(page.queryAll(n => n.props.ariaLabel === 'Find text')[0], 'needle');
    await page.settle();
    const revealed = () => (page.host.__lingxiaTakeReveals() || '[]').toString();
    // A list of its own scroll is moved by row; in the page's, a mark stands where the row will be.
    if (!first) {
      for (let i = 0; i < 3; i++) await page.advance(100);
      page.layout(page.queryAll(n => /-aim-/.test(String(n.props.elementId ?? '')))[0], { width: 0, height: 0 });
      assert.match(revealed(), /-aim-/);
    }
    await lists.scrollTo(40 + first);
    assert.equal(found(), 1, props);
    for (let i = 0; i < 6; i++) await page.advance(100);
    if (!first) assert.match(revealed(), /-b-n"/);
  }
});

test('a suggestion that rewrites any number of tables keeps the page small, with those near the screen drawn', async () => {
  const rows = (word, i) => Array.from({ length: 10 }, (_, r) => [word, '2', '3', `${i}.${r}`]);
  for (const count of isFull ? [3, 12, 20, 30, 40, 55] : [3, 20, 55]) {
    const tables = Array.from({ length: count }, (_, i) => table(['a', 'b', 'c', 'd'], rows('1', i), { id: `t${i}` }));
    const page = await suggested(tables, tables.map(t => ({ op: 'replace', id: t.id, blocks: [{ ...t, rows: t.rows.map(row => ({ ...row, cells: row.cells.map(() => ({ runs: [{ text: 'new' }] })) })) }] })));
    const lists = engineLists(page);
    for (const row of [0, 1, count]) {
      const { nodes, settled, blank } = await lists.scrollTo(row);
      assert.ok(nodes < MOST && settled && blank.length === 0, `${count} tables, row ${row}: ${nodes} nodes`);
    }
    await lists.scrollTo(1);
    assert.ok(answers(page) >= 1, `${count} tables: ${answers(page)} changes drawn`);
  }
});

test('a title, a table and a picture go off the screen and come back, as often as one scrolls', async () => {
  const doc = createDocument({ title: 'Title', blocks: [table(['a', 'b'], [['1', '2']], { id: 't' }), image('https://example.com/a.png', { id: 'i' }), ...Array.from({ length: 150 }, (_, i) => paragraph(`Words ${i}`, { id: `p${i}` }))] });
  for (const page of [await reader(doc, 'scrollable'), await editor(doc)]) {
    const lists = engineLists(page);
    for (const row of [60, 0, 120, 1]) assert.deepEqual((await lists.scrollTo(row)).blank, []);
  }
});

test('the paragraphs around 55 tables rewritten in one suggestion open by a press and by the arrow keys', async () => {
  const tables = seq(55, i => table(['a', 'b', 'c', 'd'], seq(10, r => ['1', '2', '3', `${i}.${r}`]), { id: `t${i}` }));
  const lines = (prefix, count) => seq(count, i => words(`${prefix}${i}`, `Line ${prefix}${i}`));
  const doc = createDocument({ blocks: [...lines('up', 50), ...tables, ...lines('low', 50)] });
  const ops = tables.map(t => ({ op: 'replace', id: t.id, blocks: [{ ...t, rows: t.rows.map(row => ({ ...row, cells: row.cells.map(() => ({ runs: [run('new')] })) })) }] }));
  for (const screen of isFull ? SCREENS : [SCREENS[0], SCREENS[2]]) {
    const page = await editor(doc, suggest(ops), 'scrollable', envOf(screen));
    assert.equal(suggestionsOf(page.source).length, 1);
    const lists = engineLists(page, { width: screen[0], height: screen[1] });
    const opener = id => page.queryAll(n => n.tag === 'button' && (n.props.ariaLabel ?? '').endsWith(`Line ${id}`))[0];
    const typed = () => fieldOf(page)?.props.inputValue;
    for (const i of isFull ? [42, 43, 44, 45, 46, 47, 48, 49] : [43, 46, 49]) {
      const at = `up${i}, ${screen.join(' x ')}`;
      const { nodes, settled, blank } = await lists.scrollTo(i);
      assert.ok(nodes < MOST && settled && blank.length === 0, `${at}: ${nodes} nodes`);
      assert.ok(opener(`up${i}`), `${at}: nothing to press`);
      page.press(opener(`up${i}`));
      await page.settle();
      assert.equal(typed(), `Line up${i}`, at);
      page.selectText(fieldOf(page), 0, 0, { line: 0, lineCount: 1 });
      page.key(fieldOf(page), 'ArrowUp');
      await page.settle();
      assert.equal(typed(), `Line up${i - 1}`, `${at}, up`);
      page.selectText(fieldOf(page), 9, 9, { line: 0, lineCount: 1 });
      page.key(fieldOf(page), 'ArrowDown');
      await page.settle();
      assert.equal(typed(), `Line up${i}`, `${at}, down`);
    }
    for (const id of ['low0', 'low1']) {
      const { nodes, settled, blank } = await lists.scrollTo(106 + Number(id.at(-1)));
      assert.ok(nodes < MOST && settled && blank.length === 0, `${id}: ${nodes} nodes`);
      page.press(opener(id));
      await page.settle();
      assert.equal(typed(), `Line ${id}`);
    }
  }
});

test('formulas draw in a suggestion and in a comparison', async () => {
  const [was, now] = [FORMULAS.derivation, FORMULAS.matrix];
  const made = (latex, count) => Array.from({ length: count }, (_, i) => mathBlock(latex, { id: `m${i}` }));
  const page = await suggested(made(was, 10), made(now, 10).map(block => ({ op: 'replace', id: block.id, blocks: [block] })));
  assert.ok((await engineLists(page).scrollTo(1)).nodes < MOST);
  // A change fills the screen, with the formula before and after.
  const whole = shown => shown.queryAll(n => n.tag === 'scroll').map(nodesIn).filter(nodes => nodes > 200).length;
  assert.ok(whole(page) >= 2, `${whole(page)} drawn`);
  const diff = await comparison(createDocument({ blocks: made(was, 10) }), createDocument({ blocks: made(now, 10) }));
  assert.ok((await engineLists(diff).scrollTo(0)).nodes < MOST);
  assert.ok(whole(diff) >= 2, `${whole(diff)} drawn`);
});

test('an ordinary document is drawn whole: wide tables, lists in lists, many pictures', async () => {
  const deep = level => list('bullet', [0, 1, 2].map(i => listItem(`Level ${level} item ${i}`, { id: `l${level}-${i}`, ...(level < 5 && i === 1 ? { blocks: [deep(level + 1)] } : {}) })), { id: `list${level}` });
  const blocks = [
    table(Array.from({ length: 13 }, (_, c) => `h${c}`), Array.from({ length: 20 }, (_, r) => Array.from({ length: 13 }, (_, c) => (c === 12 ? [inlineMath(`x_${r}`)] : `r${r}c${c}`))), { id: 't' }),
    deep(1),
    ...Array.from({ length: 30 }, (_, i) => ({ id: `im${i}`, type: 'image', src: `https://example.com/${i}.png`, alt: `Picture ${i}`, width: 800, height: 600 })),
  ];
  const page = await reader(createDocument({ blocks }));
  assert.equal(page.queryAll(n => n.tag === 'list').length, 0);
  assert.equal(page.queryAll(n => /^r\d+c\d+$/.test(n.text ?? '')).length, 240);
  assert.equal(page.queryAll(n => /^Level \d item/.test(n.text ?? '')).length, 15);
  assert.equal(page.queryAll(n => n.tag === 'image').length, 30);
});

const marked = n => seq(n, i => run(`w${i} `, i % 2 ? { bold: true } : {}));
const chapters = seq(5, i => ({ atMs: i * 1_000, title: `Chapter ${i}` }));
const LONG = 'A limit describes where a function heads as its input approaches a value. '.repeat(4);
/** One of every kind of block and of inline. */
const EVERY = [
  words('plain'), words('marks', marked(9)), words('links', seq(9, i => run(`l${i} `, { link: `https://example.com/${i}` }))), words('maths', seq(6, i => inlineMath(`x_${i}`))),
  words('atoms', seq(6, i => ({ type: 'x-tag', fallback: `t${i}`, attributes: {} }))), words('breaks', seq(6, i => (i % 2 ? { type: 'break' } : run(`b${i}`)))), words('long', marked(700)), words('longest', 'word '.repeat(3_000)),
  heading(2, 'Head', { id: 'h' }), heading(2, marked(5), { id: 'h2' }),
  ...['bullet', 'ordered', 'task'].map(style => list(style, seq(8, i => ({ ...listItem(marked(4), { id: `${style}${i}` }), ...(style === 'task' ? { checked: i % 2 === 0 } : {}) })), { id: style })),
  list('bullet', seq(4, i => listItem(`n${i}`, { id: `n${i}`, blocks: [list('bullet', [listItem('deep', { id: `nd${i}` })], { id: `nl${i}` }), words(`np${i}`)] })), { id: 'nested' }),
  table(['a', 'b', 'c'], seq(6, () => ['1', marked(3), 'x']), { id: 'table' }), { ...table(['a', 'b'], seq(6, () => ['1', '2']), { id: 'headless' }), headerRow: false },
  quote([words('q1'), words('q2')], { id: 'quote' }), callout('info', [words('c1')], { id: 'callout' }), { ...callout('warning', [words('t1')], { id: 'titled' }), title: marked(7) },
  details(marked(5), [words('d1'), words('d2')], { id: 'closed' }), { ...details('More', [words('o1'), words('o2')], { id: 'open' }), defaultOpen: true },
  { id: 'columns', type: 'columns', columns: seq(3, c => ({ id: `co${c}`, blocks: [words(`x${c}`), words(`y${c}`)] })) },
  ...Object.entries({ ...FORMULAS, fractions: terms(6) }).map(([name, latex]) => mathBlock(latex, { id: name })),
  codeBlock('const a = 1;\nlet b = "x"; // c\n'.repeat(6), { language: 'ts', id: 'code' }), { ...codeBlock('const a = 1;\n'.repeat(12), { language: 'ts', id: 'lit' }), highlightLines: [2, 3] }, codeBlock('plain\n'.repeat(300), { id: 'manyLines' }), codeBlock('a\nb', { id: 'named', filename: 'x.txt', language: 'text' }),
  { id: 'image', type: 'image', src: 'https://example.com/a.png', alt: 'a', width: 800, height: 400, caption: marked(5) },
  { id: 'video', type: 'video', src: 'https://example.com/a.mp4', durationMs: 60_000, caption: marked(4), chapters }, { id: 'audio', type: 'audio', src: 'https://example.com/a.mp3', title: 'T', durationMs: 60_000, chapters, transcript: [words('tr')] },
  heading(1, 'One', { id: 'h1' }), heading(3, 'Three', { id: 'h3' }), mathBlock('\\frac{a}{b}', { id: 'fraction' }), mathBlock(terms(14), { id: 'wide' }), mathBlock('\\begin{cases} 1 & x > 0 \\\\ 0 & x \\le 0 \\end{cases}', { id: 'cases' }), mathBlock('\\sum_{i=1}^{n} x_i^2 + \\binom{n}{k} + \\lim_{x \\to 0} \\sqrt[3]{x}', { id: 'signs' }),
  callout('info', seq(3, i => mathBlock(terms(12), { id: `cm${i}` })), { id: 'mathCallout' }), quote([quote([words('qq', LONG)], { id: 'q3' })], { id: 'quotes' }), table(['a', 'b'], seq(3, () => [LONG, 'y']), { id: 'longCells' }),
  { id: 'side', type: 'columns', columns: seq(2, c => ({ id: `sc${c}`, blocks: [words(`s${c}`, LONG)] })) }, ...['sm', 'md', 'full'].map(size => ({ id: `picture-${size}`, type: 'image', src: 'https://example.com/a.png', alt: 'a', size })),
  { id: 'file', type: 'file', src: 'https://example.com/a.pdf', name: 'a.pdf', mimeType: 'application/pdf', sizeBytes: 1_000 }, { id: 'divider', type: 'divider' }, { id: 'custom', type: 'x-poll', fallback: 'Poll', attributes: {} },
];

/** Every block in its small form, each in a view of its own. */
const bodies = (blocks, env) => renderPage(linked => `import { useEnv } from '@lingxia/view';
import { BlockBody } from ${JSON.stringify(`${linked}/src/internal/Blocks`)};
import { screenOf } from ${JSON.stringify(`${linked}/src/internal/cost`)};
import { ALL_SMALL } from ${JSON.stringify(`${linked}/src/internal/plan`)};
const blocks = ${JSON.stringify(blocks)};
export function render() { const screen = screenOf(useEnv()); return <page>{blocks.map(block => <view key={block.id}><BlockBody block={block} ctx={{ mode: 'view', screen, small: ALL_SMALL }} /></view>)}</page>; }`, { env });

/** The rows of a page: the children of the element that holds as many as there are blocks. */
const rowsOf = (page, count) => {
  const holder = page.queryAll(n => (n.children?.length ?? 0) >= count && n.tag !== 'text').find(n => n.children.length - count <= 2);
  assert.ok(holder, `${count} rows`);
  // A scrolling reader ends in its end mark.
  return holder.children.filter(row => row.key !== 'key:"#end"').slice(-count);
};

test('no block or inline takes more than it is weighed at, whole or small, nor stands lower than it is thought to, in any host', async () => {
  for (const [turn, screen] of [SCREENS[0], SCREENS[2]].entries()) {
    const env = envOf(screen);
    const size = screenOf(env);
    const count = Math.ceil(EVERY.length / 4);
    for (let part = 0; part < 4; part++) {
      // The first block of a page has less space above it.
      const blocks = [words('lead'), ...EVERY.slice(part * count, (part + 1) * count)];
      const check = (kind, rows, around, of) => blocks.forEach((block, i) => {
        const weighed = around + of(shapeOf(block, size));
        assert.ok(nodesIn(rows[i]) <= weighed, `${block.id}, ${kind}, ${screen[0]}: ${nodesIn(rows[i])} drawn, ${weighed} weighed`);
      });
      const checkHeights = async (kind, page) => {
        const lists = engineLists(page, { width: screen[0], height: screen[1] });
        await lists.scrollTo(0);
        rowsOf(page, blocks.length).forEach((row, i) => {
          const [thought, stands] = [shapeOf(blocks[i], size).all.px, lists.heightOf(row) + (row.props.marginTop ?? 0) + (row.props.marginBottom ?? 0)];
          // Too high a guess puts more on a screen than was planned; too low a one draws small what had room.
          if (i > 0) assert.ok(thought <= 1.1 * stands && thought >= 0.5 * stands, `${blocks[i].id}, ${kind}, ${screen[0]}: ${Math.round(stands)} px high, thought ${Math.round(thought)}`);
        });
      };
      const doc = createDocument({ blocks });
      const whole = ({ all }) => all.nodes;
      const small = shape => shape.small.nodes + (shape.rows ?? []).reduce((sum, row) => sum + small(row), 0);
      const isReader = isFull || part % 2 === turn;
      if (isReader) {
        const page = await reader(doc, '', env);
        check('reader', rowsOf(page, blocks.length), 0, whole);
        await checkHeights('reader', page);
        const scrolling = await reader(doc, 'scrollable', env);
        await engineLists(scrolling, { width: screen[0], height: 20_000 }).scrollTo(0);
        check('scrolling reader', rowsOf(scrolling, blocks.length), READER_FRAME, whole);
        check('comparison', rowsOf(await comparison(EMPTY, doc, env), blocks.length), CHANGE_FRAME.nodes, whole);
      }
      if (isFull || !isReader) {
        const page = await editor(doc, undefined, '', env);
        check('editor', rowsOf(page, blocks.length), 5, whole);
        await checkHeights('editor', page);
        check('small', rowsOf(await bodies(blocks, env), blocks.length), 1, small);
      }
    }
  }
});

test('text, tables and code are thought about as high as they stand on a phone and a desktop, at every text size, in English and Chinese', async () => {
  // Both sentences run about equally wide.
  const languages = {
    English: ['A limit describes where a function heads as its input approaches a value. ', 'const value = compute(1); // one step'],
    Chinese: ['极限描述函数在自变量趋近某个值时的走向，例如第3章里用Python画的那条曲线。', 'const value = compute(1); // 第一步'],
  };
  for (const [language, [sentence, line]] of Object.entries(languages)) {
    const doc = createDocument({ blocks: [
      words('lead'),
      ...[2, 5, 9, 20].map(n => words(`p${n}`, sentence.repeat(n))),
      quote([words('q', sentence.repeat(9))], { id: 'quote' }),
      list('bullet', [listItem(sentence.repeat(9), { id: 'item' })], { id: 'list' }),
      table(['One', 'Two'], seq(12, row => [String(row), 'Word']), { id: 'table' }),
      table(['One', 'Two'], seq(6, () => [sentence.repeat(3), sentence.repeat(3)]), { id: 'wordy' }),
      codeBlock(Array(20).fill(line).join('\n'), { language: 'ts', id: 'code' }),
    ] });
    for (const [width, height] of [SCREENS[0], SCREENS[2]]) for (const textScale of [0.85, 1, 1.5, 2]) {
      const env = { ...envOf([width, height]), textScale };
      const screen = screenOf(env);
      for (const [host, page] of [['reader', await reader(doc, '', env)], ['editor', await editor(doc, undefined, '', env)]]) {
        const lists = engineLists(page, { width, height, textScale });
        await lists.scrollTo(0);
        const rows = rowsOf(page, doc.blocks.length);
        for (const [i, block] of doc.blocks.entries()) {
          const { marginTop = 0, marginBottom = 0 } = rows[i].props;
          const stands = lists.heightOf(rows[i]) + marginTop + marginBottom;
          const thought = shapeOf(block, screen).all.px * screen.textScale;
          // A line counts in steps of 8 letters; how a table shares its width between its columns is a low guess.
          const least = block.id === 'wordy' ? 0.6 : 0.75;
          if (i > 0) assert.ok(thought <= 1.15 * stands && thought >= least * stands, `${block.id} in ${language}, ${host}, ${width} at ${textScale}: ${Math.round(stands)} px high, thought ${Math.round(thought)}`);
        }
      }
    }
  }
});

test('large blocks of the app stay within a page where it says how large they are; a number that is none changes nothing', async t => {
  const told = t.mock.method(console, 'error', () => {});
  const docOf = count => createDocument({ blocks: seq(count, i => ({ id: `q${i}`, type: 'x-school-quiz', version: 1, attributes: { at: i }, fallback: '' })) });
  const open = (count, most) => reader(docOf(count), `customBlocks={{ 'x-school-quiz': { renderBlock: ({ block }) => <view>{Array.from({ length: 40 }, (_, i) => <view key={i}>{[1, 2, 3, 4, 5, 6, 7].map(n => <text key={n}>{String(block.attributes.at)}</text>)}</view>)}</view>, maxNodes: ${most} } }}`);
  const drawn = page => new Set(page.queryAll(n => n.tag === 'text' && /^\d+$/.test(n.text ?? '')).map(n => n.text)).size;
  // A page that builds every row of these would stop at its 4,096 nodes.
  await scrollThrough(await open(20, 330), [1100, 760], 'large blocks');
  assert.equal(told.mock.callCount(), 0);
  for (const most of ['Number.NaN', '-3', '"330"']) assert.equal(drawn(await open(3, most)), 3, most);
  assert.match(String(told.mock.calls[0]?.arguments[0]), /maxNodes.*x-school-quiz/);
});
