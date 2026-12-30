import { test } from 'node:test';
import assert from 'node:assert/strict';
import { renderExample, zh } from '../testing/harness.mjs';

test('Revision: the summary counts each kind and the steppers move between changes', async () => {
  const screen = await renderExample('JinshuDiff/JinshuDiff', 'Revision');
  assert.ok(screen.getByText('3 changes'));
  for (const badge of ['+1 added', '~1 changed', '-1 removed']) assert.ok(screen.queryAll(node => node.props.ariaLabel === badge || node.text === badge).length > 0, badge);
  assert.ok(screen.getByText('1 / 3'));
});

test('Revision: zh renders the wording it always had', async () => {
  const screen = await renderExample('JinshuDiff/JinshuDiff', 'Revision', zh);
  assert.ok(screen.getByText('共 3 处修改'));
  assert.ok(screen.getByText('上一处'));
});

test('NoChanges: says so, with no steppers', async () => {
  const en = await renderExample('JinshuDiff/JinshuDiff', 'NoChanges');
  assert.ok(en.getByText('No changes'));
  assert.equal(en.queryAll(node => node.text === 'Previous').length, 0);
  const cn = await renderExample('JinshuDiff/JinshuDiff', 'NoChanges', zh);
  assert.ok(cn.getByText('无修改'));
});

test('a block both moved and edited: its changed card carries the same moved badge as a pure move', async () => {
  const { renderPage } = await import('../testing/harness.mjs');
  const screen = await renderPage(
    linked => `import { JinshuDiff } from ${JSON.stringify(`${linked}/src/JinshuDiff/JinshuDiff`)};
import { createDocument, paragraph } from ${JSON.stringify(`${linked}/src/schema/index`)};
const a = createDocument({ blocks: [paragraph('Alpha', { id: 'a' }), paragraph('Beta', { id: 'b' }), paragraph('Gamma', { id: 'c' }), paragraph('Delta', { id: 'd' })] });
const b = createDocument({ blocks: [paragraph('Gamma edited', { id: 'c' }), paragraph('Delta', { id: 'd' }), paragraph('Alpha', { id: 'a' }), paragraph('Beta', { id: 'b' })] });
export function render() {
  return <page><JinshuDiff before={a} after={b} mode="inline" /></page>;
}
`,
  );
  const badge = label => screen.queryAll(n => n.props.ariaLabel === label || n.text === label).length > 0;
  assert.ok(badge('Changed'), 'c is a changed card');
  assert.ok(badge('Moved from 3 to 1'), 'c also says where it moved');
});

const page = (linked, body) => `import { JinshuDiff } from ${JSON.stringify(`${linked}/src/JinshuDiff/JinshuDiff`)};
import { callout, createDocument, paragraph } from ${JSON.stringify(`${linked}/src/schema/index`)};
${body}
export function render() {
  return <page><scroll className="h-full"><JinshuDiff before={a} after={b} data-testid="diff" /></scroll></page>;
}
`;
const shown = screen => screen.queryAll(node => typeof node.text === 'string').map(node => node.text);
const pressable = (screen, text) => {
  let at = screen.getByText(text);
  while (at && at.tag !== 'button') at = at.parent;
  return at;
};

test('what changed reads in words: kinds and settings by name, one line of what is around, no ids', async () => {
  const { renderPage } = await import('../testing/harness.mjs');
  const body = `const same = Array.from({ length: 5 }, (_, i) => paragraph('Same ' + (i + 1), { id: 'p_same' + i }));
const a = createDocument({ blocks: [...same, callout('tip', [paragraph('Kept'), paragraph('Old words here', { id: 'p_in' })].map((b, i) => ({ ...b, id: 'p_in' + i })), { id: 'p_callout' })] });
const b = createDocument({ blocks: [...same, callout('danger', [paragraph('Kept'), paragraph('New words here', { id: 'p_in' })].map((b, i) => ({ ...b, id: 'p_in' + i })), { id: 'p_callout' })] });`;
  for (const [env, tone, kind] of [[undefined, 'Style: Tip → Danger', 'Callout'], [{ env: { language: 'zh-CN' } }, '样式：技巧 → 警告', '提示块']]) {
    const screen = await renderPage(linked => page(linked, body), env);
    const texts = shown(screen);
    assert.ok(texts.includes(tone), `${tone} in ${JSON.stringify(texts)}`);
    assert.ok(texts.includes(kind), `${kind} in ${JSON.stringify(texts)}`);
    assert.ok(texts.includes('Same 5'), 'the line above the change');
    assert.ok(!texts.includes('Same 4'), 'and no more');
    assert.ok(!texts.some(text => /p_|"/.test(text)), `no ids or quoted values: ${JSON.stringify(texts)}`);
    assert.ok(!texts.includes('Kept'), 'an unchanged block inside a changed one is no part of the change');
  }
});

test('inside a container a block says it was added or removed; an edited one shows its words, the card saying it once', async () => {
  const { renderPage } = await import('../testing/harness.mjs');
  const screen = await renderPage(linked => page(linked, `const a = createDocument({ blocks: [callout('tip', [paragraph('Old words here', { id: 'x' }), paragraph('Leaves', { id: 'y' })], { id: 'c' })] });
const b = createDocument({ blocks: [callout('tip', [paragraph('New words here', { id: 'x' }), paragraph('Comes', { id: 'z1' }), paragraph('Comes too', { id: 'z2' })], { id: 'c' })] });`));
  const badges = screen.queryAll(node => ['Added', 'Removed', 'Changed'].includes(node.props.ariaLabel ?? node.text)).map(node => node.props.ariaLabel ?? node.text);
  assert.deepEqual(badges.sort(), ['Added', 'Added', 'Changed', 'Removed']);
});

test('unchanged blocks unfold and fold again', async () => {
  const { renderPage } = await import('../testing/harness.mjs');
  const screen = await renderPage(linked => page(linked, `const same = Array.from({ length: 5 }, (_, i) => paragraph('Same ' + (i + 1), { id: 's' + i }));
const a = createDocument({ blocks: [...same] });
const b = createDocument({ blocks: [...same, paragraph('More', { id: 'x' })] });`));
  assert.ok(!shown(screen).includes('Same 2'));
  screen.press(pressable(screen, 'Show 4 unchanged blocks'));
  assert.ok(shown(screen).includes('Same 2'));
  screen.press(pressable(screen, 'Hide 4 unchanged blocks'));
  assert.ok(!shown(screen).includes('Same 2'));
});

test('hundreds of changes draw, and stepping reaches one far down', async () => {
  const { renderPage } = await import('../testing/harness.mjs');
  const screen = await renderPage(linked => page(linked, `const blocks = Array.from({ length: 1500 }, (_, i) => paragraph('Line ' + i, { id: 'l' + i }));
const a = createDocument({ blocks });
const b = createDocument({ blocks: blocks.map((block, i) => (i % 3 === 0 ? paragraph('Changed line ' + i, { id: 'l' + i }) : block)) });`));
  assert.ok(screen.getByText('500 changes'));
  assert.ok(screen.nodes.length < 1000, `${screen.nodes.length} nodes`);
  screen.press(pressable(screen, 'Previous'));
  assert.ok(screen.getByText('500 / 500'));
});

test('a list or table rewritten whole shows only the items and rows that differ, what went before what came', async () => {
  const { renderPage } = await import('../testing/harness.mjs');
  const screen = await renderPage(linked => `import { JinshuDiff } from ${JSON.stringify(`${linked}/src/JinshuDiff/JinshuDiff`)};
import { createDocument, list, listItem, table } from ${JSON.stringify(`${linked}/src/schema/index`)};
const nested = text => listItem('outer', { blocks: [list('bullet', [listItem('deep same'), listItem(text)])] });
const a = createDocument({ blocks: [list('bullet', [listItem('one'), listItem('two'), listItem('last')], { id: 'l' }), table(['A', 'B'], [['1', '2'], ['3', '4']], { id: 't' }), list('ordered', [nested('deep old')], { id: 'n' })] });
const b = createDocument({ blocks: [list('bullet', [listItem('one'), listItem('three'), listItem('four'), listItem('last')], { id: 'l' }), table(['A', 'B'], [['1', '2'], ['3', '999']], { id: 't' }), list('ordered', [nested('deep new')], { id: 'n' })] });
export function render() {
  return <page><scroll className="h-full"><JinshuDiff before={a} after={b} data-testid="diff" /></scroll></page>;
}
`);
  const texts = shown(screen);
  for (const kept of ['one', 'last', '1', '2', 'deep same']) assert.ok(!texts.includes(kept), `${kept} did not change: ${texts}`);
  assert.deepEqual(texts.filter(text => ['two', 'three', 'four', '4', '999'].includes(text)), ['two', 'three', 'four', '4', '999']);
});

test('a changed title comes first, counted and stepped to like any change, its words struck and inserted', async () => {
  const { renderPage } = await import('../testing/harness.mjs');
  const blocks = "blocks: [paragraph('Same', { id: 'a' }), paragraph('Old words here now', { id: 'b' })]";
  const body = (from, to, more = '') => `const a = createDocument({ ${from}, ${blocks} });\nconst b = { ...a, ${to}${more} };`;
  const edited = ", blocks: [a.blocks[0], paragraph('New words here now', { id: 'b' })]";
  const labels = screen => screen.queryAll(node => typeof node.props.ariaLabel === 'string').map(node => node.props.ariaLabel);
  const screen = await renderPage(linked => page(linked, body("title: 'Plan for the old week'", "title: 'Plan for the new week'", edited)));
  const texts = shown(screen);
  assert.ok(texts.includes('2 changes') && texts.includes('1 / 2'), JSON.stringify(texts));
  assert.ok(texts.indexOf('Title') >= 0 && texts.indexOf('Title') < texts.indexOf('Same'), JSON.stringify(texts));
  assert.ok(labels(screen).includes('From “Plan for the old week” to “Plan for the new week”'), JSON.stringify(labels(screen)));

  const only = shown(await renderPage(linked => page(linked, body("title: 'Alpha'", "title: 'Omega'"))));
  assert.ok(only.includes('1 change') && !only.includes('Same'), JSON.stringify(only));
  assert.deepEqual(['Before', 'Alpha', 'After', 'Omega'].filter(text => !only.includes(text)), []);

  const cn = await renderPage(linked => page(linked, body("title: 'Plan for the old week'", "title: 'Plan for the new week'")), { env: { language: 'zh-CN' } });
  assert.ok(shown(cn).includes('标题') && labels(cn).some(label => label.startsWith('从“')), JSON.stringify([shown(cn), labels(cn)]));
  const named = shown(await renderPage(linked => page(linked, body("lang: 'en'", "title: 'A name'"))));
  assert.ok(named.includes('Added') && named.includes('A name'), JSON.stringify(named));
});

test("a Markdown file's changed front matter is a change with its own card", async () => {
  const { renderPage } = await import('../testing/harness.mjs');
  const body = "const a = createDocument({ blocks: [paragraph('Same', { id: 'a' })], meta: { frontMatter: 'tags: one, two\\ndate: today' } });\nconst b = { ...a, meta: { frontMatter: 'tags: one, three\\ndate: today' } };";
  for (const [env, words] of [[undefined, ['1 change', 'Changed', 'Front matter']], [{ env: { language: 'zh-CN' } }, ['共 1 处修改', '文件头信息']]]) {
    const screen = await renderPage(linked => page(linked, body), env);
    const texts = shown(screen);
    assert.deepEqual(words.filter(word => !texts.includes(word)), [], JSON.stringify(texts));
    assert.ok(texts.some(text => /two/.test(text)) && texts.some(text => /three/.test(text)), JSON.stringify(texts));
  }
});

const line = (id, text) => ({ id, type: 'paragraph', runs: [{ text }] });
const compare = async (before, after, mode = 'smart', env) => {
  const { renderPage } = await import('../testing/harness.mjs');
  return renderPage(`import { useView } from '@lingxia/view';
import { JinshuDiff } from '@liulidesign/jinshu/JinshuDiff';
export function render() {
  const { before, after, mode } = useView().data;
  return <page><scroll className="h-full"><JinshuDiff before={before} after={after} mode={mode} /></scroll></page>;
}`, { ...env, data: { before: { version: 1, blocks: before }, after: { version: 1, blocks: after }, mode } });
};
const labelsOf = screen => screen.nodes.map(node => node.props.ariaLabel ?? node.text);

test('a task check and a column crossing survive a simultaneous word edit', async () => {
  const tasks = (checked, text) => ({ id: 't', type: 'list', style: 'task', items: [
    { id: 'i', checked, runs: [{ text: 'Pack' }] }, { id: 'j', runs: [{ text }] }, { id: 'k', runs: [{ text: 'Rest' }] },
  ] });
  const columns = (moved, text) => {
    const across = line('p', 'Across');
    return { id: 'c', type: 'columns', columns: [
      { id: 'left', blocks: [line('q', text), ...(moved ? [] : [across])] },
      { id: 'right', blocks: [...(moved ? [across] : []), line('r', 'Right')] },
    ] };
  };
  const make = (changed, text) => [tasks(changed, text), columns(changed, text)];
  const texts = shown(await compare(make(false, 'Old word'), make(true, 'New word')));
  for (const word of ['Pack', 'Rest', 'Across', 'Before', 'After']) assert.equal(texts.filter(t => t === word).length, 2, word);
});

test('an edited row or item does not hide a reorder', async () => {
  const table = values => ({ id: 't', type: 'table', rows: values.map(([id, text]) => ({ id, cells: [{ runs: [{ text }] }] })) });
  const list = values => ({ id: 'l', type: 'list', style: 'bullet', items: values.map(([id, text]) => ({ id, runs: [{ text }] })) });
  for (const make of [table, list]) {
    const texts = shown(await compare([make([['a', 'Alpha'], ['b', 'Beta']])], [make([['b', 'Beta'], ['a', 'Edited']])], 'block'));
    assert.deepEqual(texts.filter(t => ['Alpha', 'Beta', 'Edited'].includes(t)), ['Alpha', 'Beta', 'Beta', 'Edited']);
  }
});

test('links, formulas and marks on retained words are visible alongside other edits', async () => {
  const blocks = changed => [
    { ...line('h', ''), type: 'heading', level: changed ? 2 : 1, runs: [{ text: 'Read', link: changed ? '#next' : '#h' }] },
    { ...line('f', 'x'), runs: [changed ? { text: 'x' } : { math: 'x' }] },
    { ...line('p', ''), runs: [{ text: changed ? 'New ' : 'Old ' }, { text: 'word', bold: changed }] },
  ];
  const screen = await compare(blocks(false), blocks(true), 'inline');
  const labels = labelsOf(screen);
  for (const text of ['Level: 1 → 2', 'Link: #h → #next', 'Formula changed', 'Formatting changed', 'Old', 'New']) assert.ok(labels.includes(text), text);
  const whole = await compare(blocks(false), blocks(true), 'block');
  assert.ok(labelsOf(whole).includes('Formatting changed'));
  const plain = await compare([{ ...line('p', 'old'), runs: [{ text: 'old', bold: true }, { text: ' kept' }] }], [line('p', 'new kept')], 'inline');
  assert.ok(!labelsOf(plain).includes('Formatting changed'));
});

test('transcript edits are readable without opening the player', async () => {
  const audio = text => ({ id: 'a', type: 'audio', src: 'clip', transcript: [line('p', text)] });
  const texts = shown(await compare([audio('Old words')], [audio('New words')], 'inline'));
  assert.ok(texts.includes('Old') && texts.includes('New'));
});

test('inline covers every piece of a long change including the title', async () => {
  const { renderPage } = await import('../testing/harness.mjs');
  const screen = await renderPage(linked => page(linked, `const make = word => {
    const title = (word + ' keep ').repeat(100);
    return createDocument({ title, blocks: [paragraph(title, { id: 'p' })] });
  };
  const a = make('old'), b = make('new');`).replace('<JinshuDiff ', '<JinshuDiff mode="inline" '));
  assert.equal(screen.nodes.filter(n => n.tag === 'span' && n.text === 'new').length, 200);
});

test('the stepper stays pinned and starts over for a different comparison', async () => {
  const { renderPage } = await import('../testing/harness.mjs');
  const screen = await renderPage(`import { useLocal } from '@lingxia/view';
import { JinshuDiff } from '@liulidesign/jinshu/JinshuDiff';
import { createDocument, paragraph } from '@liulidesign/jinshu/schema';
const a = createDocument(), b = createDocument({ blocks: ['a','b','c'].map(id => paragraph(id, { id })) });
const c = { ...b, blocks: b.blocks.slice(1) };
export function render() {
  const other = useLocal(false);
  return <page><button onClick={() => other.set(true)}>Swap</button><JinshuDiff before={a} after={other.value ? c : b} /></page>;
}`);
  screen.press(pressable(screen, 'Previous'));
  assert.ok(screen.getByText('3 / 3'));
  screen.press(pressable(screen, 'Swap'));
  assert.ok(screen.getByText('1 / 2'));
  assert.equal(screen.getByText('2 changes').parent.parent.props.position, 'sticky');
});

test('insertions are underlined and code and formula words use monospace', async () => {
  const blocks = word => [{ id: 'c', type: 'code', language: 'text', code: word }, { id: 'm', type: 'math', latex: word }];
  const screen = await compare(blocks('old'), blocks('new'), 'inline');
  const added = screen.nodes.filter(n => n.tag === 'span' && n.text === 'new');
  assert.equal(added.length, 2);
  for (const span of added) {
    assert.equal(span.props.textDecorationLine, 'underline');
    assert.equal(span.parent.props.fontFamily, 'mono');
  }
});

test('heading changes include the words that identify the heading', async () => {
  const h = { ...line('h', 'First'), type: 'heading', level: 1 };
  const p = line('p', 'Second');
  const texts = shown(await compare([h, p], [{ ...h, level: 2 }, { ...p, type: 'heading', level: 3 }]));
  assert.ok(texts.includes('First') && texts.includes('Second'));
});

test('links need a handler and media and links use the current callbacks', async () => {
  const { renderPage } = await import('../testing/harness.mjs');
  const screen = await renderPage(`import { useLocal } from '@lingxia/view';
import { JinshuDiff } from '@liulidesign/jinshu/JinshuDiff';
const a = { version: 1, blocks: [] };
const b = { version: 1, blocks: [{ id: 'p', type: 'paragraph', runs: [{ text: 'Read', link: 'mailto:help' }] }, { id: 'i', type: 'image', src: 'picture' }] };
export function render() {
  const active = useLocal(false), heard = useLocal('');
  return <page><button onClick={() => active.set(true)}>Enable</button><text>{heard.value}</text>
    <JinshuDiff before={a} after={b} resolveSrc={src => active.value ? 'new-' + src : src}
      onLinkClick={active.value ? (href, { blockId }) => heard.set(blockId + ' ' + href) : undefined} /></page>;
}`);
  const links = () => screen.queryAll(n => n.tag === 'link');
  assert.equal(links().length, 0);
  screen.press(pressable(screen, 'Enable'));
  assert.ok(screen.nodes.some(n => n.props.imageSrc === 'new-picture'));
  screen.press(links()[0]);
  assert.ok(screen.getByText('p mailto:help'));
});

test('both catalogues name every enumerated block setting', async () => {
  const { BLOCK_FIELDS } = await import('../schema/fields.ts');
  const { renderPage } = await import('../testing/harness.mjs');
  const fields = Object.values(BLOCK_FIELDS).flat().filter(field => field.enum && field.type !== 'integer');
  const attributeChanges = fields.flatMap(({ name, type, enum: values }) =>
    values.map(value => ({ key: name, after: type === 'enum-list' ? [value] : value })));
  const block = { type: 'divider', id: 'd' };
  const diff = { entries: [{ kind: 'modified', id: 'd', before: block, after: block, attributeChanges }], stats: { modified: 1 } };
  for (const env of [undefined, zh]) {
    const screen = await renderPage(`import { useView } from '@lingxia/view';
import { JinshuDiff } from '@liulidesign/jinshu/JinshuDiff';
export function render() { return <page><JinshuDiff diff={useView().data.diff} /></page>; }`, { ...env, data: { diff } });
    const words = shown(screen).filter(text => text.includes(' → ')).map(text => text.split(' → ')[1]);
    for (const field of fields) {
      const labels = words.splice(0, field.enum.length);
      assert.equal(new Set(labels).size, field.enum.length, field.name);
      for (const label of labels) assert.ok(label && !field.enum.includes(label) && (!env || /\p{Script=Han}/u.test(label)), field.name + ' ' + label);
    }
  }
});

test('the contrast table describes the actual card and side backgrounds', async () => {
  const { doc } = await import('./JinshuDiff.doc.ts');
  const { jinshuDiffRecipe: recipe } = await import('./JinshuDiff.recipe.ts');
  for (const [part, classes] of [['added card', recipe.change.kind.added], ['removed card', recipe.change.kind.removed], ['before label', recipe.side.before], ['after label', recipe.side.after]]) {
    const contrast = doc.accessibility.contrast.find(item => item.what.endsWith(part));
    assert.ok(classes.split(' ').includes('bg-' + contrast.pair[1]), part);
  }
});

test('a suggested link edit identifies both targets and opens through the supplied handler', async () => {
  const { renderPage } = await import('../testing/harness.mjs');
  const screen = await renderPage(linked => `import { useEnv, useLocal } from '@lingxia/view';
import { SuggestionCard } from "${linked}/src/JinshuEditor/SuggestionCard";
import { changePage } from "${linked}/src/JinshuDiff/DiffEntry";
import { screenOf } from "${linked}/src/internal/cost";
import { useLoad } from "${linked}/src/internal/load";
import { usePresses } from "${linked}/src/internal/presses";
const block = { type: 'paragraph', id: 'p', runs: [{ text: 'Read', link: 'https://a.test' }] };
const doc = { version: 1, blocks: [block] };
const op = { op: 'text', target: { blockId: 'p' }, from: 0, to: 4, insert: [{ text: 'Read', link: 'https://b.test' }] };
const sug = { id: 's', base: 1, status: 'pending', origin: { kind: 'agent', id: 'test' }, changes: [{ id: 'c', ops: [op] }] };
export function render() {
  const heard = useLocal('');
  const page = changePage(usePresses(), screenOf(useEnv()), useLoad(), undefined, { onLinkClick: href => heard.set(href) });
  return <page><text>{heard.value}</text><SuggestionCard sug={sug} doc={doc} block={block} format="json" page={page} onAccept={() => {}} onReject={() => {}} /></page>;
}`);
  assert.ok(screen.getByText('Link: https://a.test → https://b.test'));
  screen.press(screen.queryAll(n => n.tag === 'link').at(-1));
  assert.ok(screen.getByText('https://b.test'));
});

test('an address inside the document never reaches the link handler', async () => {
  const { renderPage } = await import('../testing/harness.mjs');
  const screen = await renderPage(`import { JinshuDiff } from '@liulidesign/jinshu/JinshuDiff';
const before = { version: 1, blocks: [] };
const after = { version: 1, blocks: [{ type: 'paragraph', id: 'p', runs: [{ text: 'Site', link: 'https://a.test' }, { text: ' ' }, { text: 'Part', link: '#a' }] }] };
export function render() { return <page><JinshuDiff before={before} after={after} onLinkClick={() => {}} /></page>; }`);
  assert.equal(screen.queryAll(n => n.tag === 'link').length, 1);
  assert.ok(screen.nodes.some(n => n.text?.includes('Part')));
});

test('dense inline comparisons budget every span without dropping word marks', async () => {
  const blocks = word => Array.from({ length: 20 }, (_, i) => line('p' + i, (word + ' ').repeat(140)));
  const screen = await compare(blocks('a'), blocks('b'), 'inline');
  assert.ok(screen.nodes.length < 4096);
  assert.ok(screen.nodes.filter(n => n.tag === 'span' && n.text === 'b').length >= 140);
});
