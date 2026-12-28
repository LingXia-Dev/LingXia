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
