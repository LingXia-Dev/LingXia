import { test } from 'node:test';
import assert from 'node:assert/strict';
import { openerOf, renderPage } from '../testing/harness.mjs';
import { callout, createDocument, createRegistry, defineBlock, defineInline, paragraph } from '../schema/index.ts';
import { applyBatch, createJinshuSource, serveOn } from '../testing/source.mjs';
import { toolsOver } from '../testing/agent.mjs';

const desk = { sizeClass: 'regular', pointer: 'fine', viewport: { width: 1280, height: 900 } };
const phone = { sizeClass: 'compact', pointer: 'coarse', viewport: { width: 390, height: 844 } };
const textOf = node => (node.text ?? '') + (node.children ?? []).map(textOf).join('');
const buttons = (screen, name) => screen.queryAll(n => n.tag === 'button' && (n.props.ariaLabel ?? textOf(n)) === name);
const options = screen => screen.queryAll(n => n.tag === 'button' && n.props.role === 'option').map(textOf);
const field = screen => screen.queryAll(n => n.tag === 'textarea')[0];

const quiz = defineBlock({
  type: 'x-school-quiz',
  version: 2,
  upgrade: ({ q }) => {
    if (q === 'broken') throw new Error('no question in it');
    return { question: q };
  },
  attributesSchema: { type: 'object', required: ['question'], properties: { question: { type: 'string' } } },
  content: 'none',
  aiDescription: 'A question.',
  fallbackText: attributes => attributes.question,
});

async function open(attributes, { env = desk, entry = `{ renderBlock: Quiz, insert: { label: 'Pop Quiz', icon: 'checklist', keywords: ['测验', 'Ceyan'], attributes: ${JSON.stringify(attributes)} } }`, ...options } = {}) {
  const source = createJinshuSource({ key: 'q', defaultDoc: createDocument({ blocks: [paragraph('', { id: 'p' }), paragraph('After.', { id: 'q' })] }), registry: createRegistry({ blocks: [quiz] }), ...options });
  const replies = [];
  let holding = false;
  const hold = () => { holding = true; };
  const release = async () => {
    assert.ok(replies.length);
    holding = false;
    for (const send of replies.splice(0)) send();
    await screen.settle();
  };
  const screen = await renderPage(linked => `import { useView } from '@lingxia/view';
import { JinshuEditor } from ${JSON.stringify(`${linked}/src/JinshuEditor/JinshuEditor`)};
const Quiz = ({ block }) => <text>{\`\${block.attributes.question} v\${block.version}\`}</text>;
const customBlocks = {
  'x-school-quiz': ${entry},
  'x-school-poll': Quiz,
};
export function render() {
  const { actions } = useView();
  return <page>{actions?.syncDoc && <JinshuEditor channel={actions.syncDoc} docKey="q" customBlocks={customBlocks} confirmLeave={false} />}</page>;
}
`, { env, channels: { syncDoc: (params, channel) => serveOn(source, params, {
  closed: channel.closed, onData: fn => channel.onData(fn),
  send: msg => holding ? replies.push(() => channel.send(msg)) : channel.send(msg),
}) } });
  await screen.settle();
  const type = async text => {
    for (const c of text) screen.type(field(screen), field(screen).props.inputValue + c);
    await screen.settle();
  };
  const press = async node => {
    screen.press(node);
    await screen.settle();
  };
  await press(openerOf(screen, 'p'));
  return { source, screen, type, press, hold, release };
}

test('a block of the app is found in the slash menu by its name and its search words, starts with what the app says, and stands under + too', async () => {
  for (const query of ['quiz', '测验', 'cey']) {
    const { source, screen, type } = await open({ question: 'Which?' });
    await type(`/${query}`);
    assert.deepEqual(options(screen), ['Pop Quiz'], query);
    screen.key(field(screen), 'Enter');
    await screen.settle();
    const [made] = source.getState().doc.blocks;
    assert.deepEqual({ ...made, id: '' }, { id: '', type: 'x-school-quiz', version: 2, attributes: { question: 'Which?' }, fallback: 'Which?' });
    assert.ok(screen.getByText('Which? v2'));
  }
  for (const env of [desk, phone]) {
    const { source, screen, press } = await open({ question: 'Which?' }, { env });
    await press(buttons(screen, 'Insert').at(-1));
    assert.equal(buttons(screen, 'x-school-poll').length, 0);
    await press(buttons(screen, 'Pop Quiz')[0]);
    assert.ok(source.getState().doc.blocks.some(block => block.type === 'x-school-quiz'));
  }
  const { screen, type } = await open({ question: 'Which?' }, { format: 'markdown' });
  await type('/');
  assert.ok(options(screen).length > 3 && !options(screen).includes('Pop Quiz'), 'Markdown has no place for it');
});

test('a block of the app that its own rules refuse says so to the person, and to the developer what is wrong', async t => {
  const { source, screen, type } = await open({ questions: 1 });
  const told = t.mock.method(console, 'error', () => {});
  await type('/quiz');
  screen.key(field(screen), 'Enter');
  await screen.settle();
  assert.deepEqual(source.getState().doc.blocks.map(block => block.type), ['paragraph', 'paragraph']);
  assert.ok(screen.getByText('“Pop Quiz” could not be added: the app gives it content that does not fit.'));
  assert.match(told.mock.calls.map(({ arguments: said }) => said.join(' ')).join('\n'), /x-school-quiz.*question/);
});

test('a slip in `customBlocks` never stops the page, and the developer reads what is wrong and what comes of it', async t => {
  const told = t.mock.method(console, 'error', () => {});
  const start = `attributes: { question: 'Which?' }`;
  for (const [entry, offered, said] of [
    [`{ renderBlock: Quiz, insert: { label: 'Pop Quiz', icon: 'nope', ${start} } }`, ['Pop Quiz'], /`insert\.icon` of "x-school-quiz".*`nope`/],
    [`{ renderBlock: Quiz, insert: { label: 'Pop Quiz', icon: 'star-filled', ${start} } }`, ['Pop Quiz'], null],
    [`{ render: Quiz, insert: { label: 'Pop Quiz', ${start} } }`, [], /`renderBlock`.*has `render`, `insert`/],
    [`{ renderBlock: Quiz, insert: { label: 'Pop Quiz', attributes: () => ({ question: 'Which?' }) } }`, [], /`insert\.attributes` of "x-school-quiz".*a function/],
  ]) {
    told.mock.resetCalls();
    const { screen, type } = await open({}, { entry });
    await type('/quiz');
    const lines = told.mock.calls.map(({ arguments: words }) => words.join(' ')).filter(line => line.startsWith('Jinshu'));
    assert.deepEqual([options(screen), lines.length, said === null || said.test(lines[0])], [offered, said ? 1 : 0, true], `${entry}\n${lines.join('\n')}`);
  }
});

test('a block of the app holds state of its own, inside other blocks too, and keeps it as blocks around it come and go', async () => {
  const own = id => ({ id, type: 'x-school-quiz', version: 2, attributes: { question: id }, fallback: '' });
  const source = createJinshuSource({ key: 'q', registry: createRegistry({ blocks: [quiz] }), defaultDoc: createDocument({ blocks: [own('a'), callout('info', [paragraph('in', { id: 'in' }), own('b'), own('c')])] }) });
  const screen = await renderPage(linked => `import { useLocal, useView } from '@lingxia/view';
import { JinshuView } from ${JSON.stringify(`${linked}/src/index`)};
function Quiz({ block }) { const presses = useLocal(0); return <button onClick={() => presses.set(presses.value + 1)}><text>{\`\${block.attributes.question}: \${presses.value}\`}</text></button>; }
const customBlocks = { 'x-school-quiz': Quiz };
export function render() { const { actions } = useView(); return <page>{actions?.syncDoc && <JinshuView channel={actions.syncDoc} docKey="q" customBlocks={customBlocks} />}</page>; }`, { env: desk, channels: { syncDoc: (params, channel) => serveOn(source, params, channel) } });
  await screen.settle();
  const shown = () => screen.queryAll(n => n.tag === 'button' && /^[a-z]: \d$/.test(textOf(n)));
  for (const name of ['a', 'b', 'c', 'c']) {
    screen.press(shown().find(node => textOf(node).startsWith(name)));
    await screen.settle();
  }
  applyBatch(source, { batchId: 'x', origin: { kind: 'person', id: 'editor' }, base: source.getState().revision, ops: [{ op: 'insert', at: { before: 'a' }, blocks: [own('n')] }, { op: 'delete', id: 'b' }] });
  await screen.settle();
  assert.deepEqual(shown().map(textOf), ['n: 0', 'a: 1', 'c: 2']);
});

test('a block of an older version is shown and read as one of today, and stored as it was until someone changes it; one this app cannot read shows its fallback and stays', async () => {
  const own = (id, version, attributes) => ({ id, type: 'x-school-quiz', version, attributes, fallback: `Quiz ${id}` });
  const stored = createDocument({ blocks: [paragraph('Before.', { id: 'p' }), callout('info', [own('old', 1, { q: 'Which?' })], { id: 'box' }), own('broken', 1, { q: 'broken' }), own('newer', 3, { ask: 'Who?' })] });
  const files = [];
  const source = createJinshuSource({ key: 'q', defaultDoc: stored, registry: createRegistry({ blocks: [quiz] }), save: async ({ doc }) => (files.push(doc), { status: 'saved', version: `v${files.length + 1}` }) });
  const channels = { syncDoc: (params, channel) => serveOn(source, params, channel) };
  const pages = await Promise.all(['JinshuEditor', 'JinshuView'].map(name => renderPage(linked => `import { useView } from '@lingxia/view';
import { ${name} } from ${JSON.stringify(`${linked}/src/index`)};
const customBlocks = { 'x-school-quiz': ({ block }) => <text>{\`\${block.attributes.question} v\${block.version}\`}</text> };
export function render() { const { actions } = useView(); return <page>{actions?.syncDoc && <${name} channel={actions.syncDoc} docKey="q" customBlocks={customBlocks} />}</page>; }`, { env: desk, channels })));
  const shows = async (...words) => {
    for (const page of pages) {
      await page.settle();
      const texts = page.queryAll(n => n.tag === 'text').map(textOf);
      for (const word of [...words, 'Quiz broken', 'Quiz newer']) assert.ok(texts.includes(word), `${word} in ${texts.join(' | ')}`);
      assert.ok(!texts.some(text => text.includes('undefined')), texts.join(' | '));
    }
  };
  const t = toolsOver({ q: source });
  const change = (id, attributes) => t.call('jinshu_edit', { key: 'q', mode: 'direct', ops: [{ op: 'update', id, attributes }] });
  await shows('Which? v2');
  const { data } = await t.call('jinshu_read', { key: 'q' });
  assert.match(data.markup, /"question":\s*"Which\?"/);
  assert.equal((await change('newer', { question: 'Mine' })).code, 'VERSION');
  assert.equal((await change('broken', { question: 'Mine' })).code, 'INVALID');
  assert.deepEqual([source.getState().doc, source.getState().saveStatus], [stored, 'saved'], 'opening it changed nothing');

  assert.equal((await t.call('jinshu_edit', { key: 'q', mode: 'direct', ops: [{ op: 'edit', id: 'p', find: 'Before', replace: 'First' }] })).status, 'ok');
  const saving = source.save();
  for (const page of pages) await page.settle();
  assert.equal((await saving).status, 'saved');
  assert.deepEqual(files[0].blocks.slice(1), stored.blocks.slice(1), 'an edit elsewhere leaves them as they are');

  assert.equal((await change('old', { question: 'What?' })).status, 'ok');
  assert.deepEqual(source.getState().doc.blocks[1].blocks[0], { ...own('old', 2, { question: 'What?' }), fallback: 'What?' });
  await shows('What? v2');
  await t.call('jinshu_undo', { key: 'q' });
  assert.deepEqual(source.getState().doc.blocks.slice(1), stored.blocks.slice(1), 'taken back, it is the one that was stored');
  await shows('Which? v2');
});

test('a registry on a page updates the saved fallback, and an undefined block warns once', async t => {
  const told = t.mock.method(console, 'error', () => {});
  const start = createDocument({ blocks: [{ id: 'card', type: 'x-school-card', version: 1, attributes: { question: 'Old' }, fallback: 'Old' }] });
  for (const defined of [true, false]) {
    const screen = await renderPage(linked => `import { useLocal, useView } from '@lingxia/view';
import { JinshuEditor } from ${JSON.stringify(linked + '/src/index')};
import { createRegistry, defineBlock, documentToMarkdown } from '@liulidesign/jinshu/schema';
const card = defineBlock({
  type: 'x-school-card', version: 1, content: 'none', aiDescription: 'A question.',
  attributesSchema: { type: 'object', properties: { question: { type: 'string' } } },
  fallbackText: a => a.question,
});
const registry = createRegistry({ blocks: [card] });
function Card({ block, updateAttributes }: any) {
  return <button data-testid="edit" onClick={() => updateAttributes({ question: block.attributes.question + '!' })}><text>{block.attributes.question}</text></button>;
}
export function render() {
  const doc = useLocal<any>(${JSON.stringify(start)});
  return <page>
    <text data-testid="export">{documentToMarkdown(doc.value).text}</text>
    <JinshuEditor doc={doc.value} onChange={next => doc.set(next)} registry={useView().data.defined ? registry : undefined}
      customBlocks={{ 'x-school-card': Card }} confirmLeave={false} />
  </page>;
}`, { env: desk, data: { defined } });
    await screen.settle();
    if (!defined) assert.equal(told.mock.calls.filter(call => /x-school-card.*registry/.test(call.arguments.join(' '))).length, 1);
    for (const text of ['Old!', 'Old!!']) {
      screen.press(screen.getByTestId('edit'));
      await screen.settle();
      assert.ok(screen.getByText(text));
      if (defined) assert.equal(textOf(screen.getByTestId('export')).trim(), text);
    }
    assert.equal(told.mock.calls.filter(call => /x-school-card.*registry/.test(call.arguments.join(' '))).length, defined ? 0 : 1);
  }
});

const tag = defineInline({
  inline: 'x-school-tag', version: 2, aiDescription: 'A tag.',
  attributesSchema: quiz.attributesSchema, upgrade: quiz.upgrade, fallbackText: quiz.fallbackText,
});

const cases = [
  ['old', 1, { q: 'First?' }, 'Old', 'First?'],
  ['current', 2, { question: 'Today?' }, 'Today?', 'Today?'],
  ['newer', 3, { title: 'Keep this' }, 'Future'],
  ['invalid', 1, { q: 7 }, 'Invalid'],
  ['broken', 1, { q: 'broken' }, 'Broken'],
  ['unknown', 5, { data: 'Private' }, 'Unknown'],
];

for (const page of [true, false]) for (const editor of [true, false]) {
  const component = editor ? 'JinshuEditor' : 'JinshuView';
  test(component + (page ? ' doc' : ' channel') + ' reads versions together and stores only edits', async t => {
    const told = t.mock.method(console, 'error', () => {});
    const own = cases.map(([id, version, attributes, fallback]) => ({
      id, type: id === 'unknown' ? 'x-school-other' : quiz.type, version, attributes, fallback,
    }));
    const start = createDocument({ blocks: [
      paragraph('Start', { id: 'start' }), callout('info', [paragraph('Beside', { id: 'in' }), ...own]),
      paragraph([
        { id: 'tag1', inline: tag.inline, version: 1, attributes: { q: 'Upgraded tag' }, fallback: 'Old tag' },
        { id: 'tag2', inline: tag.inline, version: 3, attributes: {}, fallback: 'Later tag' },
      ]),
      paragraph('', { id: 'p' }), paragraph('Last', { id: 'last' }),
      { id: 'silent', type: 'x-school-silent', version: 1, attributes: {}, fallback: 'Silent' },
    ] });
    const source = createJinshuSource({ key: 'q', defaultDoc: start, registry: createRegistry({ blocks: [quiz], inlines: [tag] }) });
    const screen = await renderPage(linked => `import { useLocal, useView } from '@lingxia/view';
import { ${component} } from ${JSON.stringify(linked + '/src/index')};
import { createRegistry, defineBlock, defineInline } from '@liulidesign/jinshu/schema';
const registry = createRegistry({ blocks: [defineBlock({
  ...${JSON.stringify(quiz)}, upgrade: ${quiz.upgrade}, fallbackText: ${quiz.fallbackText},
})], inlines: [defineInline({ ...${JSON.stringify(tag)}, upgrade: ${tag.upgrade}, fallbackText: ${tag.fallbackText} })] });
const customInlines = { 'x-school-tag': ({ atom }: any) => <span>{atom.attributes.question}</span> };
function Quiz({ block, updateAttributes }: any) {
  return <view><text>{'Read ' + block.attributes.question + ' v' + block.version}</text>
    {updateAttributes && <button data-testid={'edit-' + block.id} onClick={() => updateAttributes({ question: 'Edited' })}><text>Edit</text></button>}
    {updateAttributes && <button data-testid={'bad-' + block.id} onClick={() => updateAttributes({ question: 7 })}><text>Bad</text></button>}
  </view>;
}
const customBlocks = { 'x-school-quiz': { renderBlock: Quiz, insert: { label: 'Quiz', attributes: { question: 'Inserted' } } }, 'x-school-typo': Quiz, 'x-school-other': Quiz };
export function render() {
  const { actions, data } = useView<any>();
  const doc = useLocal<any>(JSON.parse(data.first));
  return <page><text data-testid="stored">{JSON.stringify(doc.value)}</text>
    {actions?.syncDoc && <${component} customBlocks={customBlocks} customInlines={customInlines}
      ${page ? 'doc={doc.value} registry={registry}' + (editor ? ' onChange={d => doc.set(d)}' : '') : 'channel={actions.syncDoc} docKey="q"'}
      ${editor ? 'tools={["markdown","history"]} confirmLeave={false}' : ''} />}
  </page>;
}`, { env: desk, data: { first: JSON.stringify(start) }, channels: { syncDoc: (p, c) => serveOn(source, p, c) } });
    const stored = () => page ? JSON.parse(textOf(screen.getByTestId('stored'))) : source.getState().doc;
    const press = async node => { screen.press(node); await screen.settle(); };
    const verify = () => {
      for (const [id, , , fallback, title] of cases) {
        assert.ok(screen.getByText(title ? 'Read ' + title + ' v2' : fallback), id);
        assert.equal(screen.queryAll(n => n.testId === 'edit-' + id).length, editor && title ? 1 : 0);
      }
      const shown = screen.nodes.map(n => n.text).join(' ');
      for (const word of ['Upgraded tag', 'Later tag']) assert.ok(shown.includes(word), shown);
      assert.deepEqual(stored().blocks[2], start.blocks[2]);
      assert.deepEqual(stored().blocks[1].blocks.slice(1), own);
    };
    await screen.settle();
    verify();
    if (page) assert.equal(told.mock.calls.filter(c => /x-school-typo.*registry/.test(c.arguments[0])).length, 1);
    const warnings = () => told.mock.calls.map(c => c.arguments[0]).filter(line => /source's registry/.test(line));
    if (!page) {
      assert.equal(warnings().length, 2);
      for (const type of ['x-school-quiz', 'x-school-other']) {
        const [line] = warnings().filter(line => line.includes(type));
        assert.match(line, /define this type.*older version.*document/);
      }
    }
    if (!editor) return;
    await press(openerOf(screen, 'in'));
    screen.type(field(screen), 'Beside them');
    screen.key(field(screen), 'Escape');
    await screen.settle();
    assert.equal(stored().blocks[1].blocks[0].runs[0].text, 'Beside them');
    verify();
    for (const id of ['old', 'current']) {
      await press(screen.getByTestId('edit-' + id));
      const changed = stored().blocks[1].blocks.find(b => b.id === id);
      assert.deepEqual([changed.attributes, changed.version, changed.fallback], [{ question: 'Edited' }, 2, 'Edited']);
      await press(buttons(screen, 'Undo')[0]);
      verify();
    }
    await press(screen.getByTestId('bad-old'));
    assert.match(told.mock.calls.map(c => c.arguments[0]).join(' '), /attributes.question.*string/);
    assert.ok(screen.getByText('Your last change could not be applied.'));
    verify();
    const markdown = buttons(screen, 'Edit as Markdown')[0];
    assert.ok(markdown && !markdown.props.onClick);
    assert.equal(buttons(screen, 'Back to blocks').length, 0);
    await press(openerOf(screen, 'p'));
    for (const c of '/quiz') screen.type(field(screen), field(screen).props.inputValue + c);
    await screen.settle();
    screen.key(field(screen), 'Enter');
    await screen.settle();
    const inserted = stored().blocks[3];
    assert.deepEqual([inserted.attributes, inserted.version, inserted.fallback], [{ question: 'Inserted' }, 2, 'Inserted']);
    await press(buttons(screen, 'Undo')[0]);
    verify();
    await press(openerOf(screen, 'start'));
    screen.key(field(screen), 'Escape');
    await screen.settle();
    const end = field(screen).props.inputValue.length;
    screen.selectText(field(screen), 2, end - 1);
    screen.selectText(field(screen), 2, end);
    await screen.settle();
    await press(buttons(screen, 'Copy')[0]);
    const text = screen.clipboard.at(-1).text;
    for (const item of own) assert.ok(text.includes(item.fallback), text);
    await press(openerOf(screen, 'last'));
    screen.paste(field(screen), { text, selection: { start: 4, end: 4 } });
    await screen.settle();
    const copy = stored().blocks.filter(b => b.type === 'callout')[1];
    assert.ok(copy, JSON.stringify(stored()));
    for (const [i, block] of copy.blocks.slice(1).entries()) {
      assert.notEqual(block.id, own[i].id);
      const expected = i ? own[i] : { ...own[0], version: 2, attributes: { question: 'First?' }, fallback: 'First?' };
      assert.deepEqual({ ...block, id: own[i].id }, expected);
    }
    assert.equal(copy.blocks.length, own.length + 1);
    assert.equal(screen.nodes.filter(n => n.text === 'Future').length, 2);
    assert.equal(screen.nodes.filter(n => n.text === 'Unknown').length, 2);
    if (!page) assert.equal(warnings().length, 2);
  });
}

test('a source tells the developer about missing definitions once on insert and update', t => {
  const told = t.mock.method(console, 'error', () => {});
  const own = { id: 'poll', type: 'x-school-poll', attributes: { count: 1 }, version: 1, fallback: 'Poll' };
  const source = createJinshuSource({ key: 'survey', defaultDoc: createDocument({ blocks: [own] }) });
  for (let count = 2; count <= 3; count++) {
    const change = source.apply([
      { op: 'update', id: own.id, attributes: { count } },
      { op: 'insert', at: { end: 'doc' }, blocks: [{ ...own, id: 'quiz' + count, type: 'x-school-quiz' }] },
    ], { by: 'person' });
    assert.equal(change.status, 'applied');
  }
  for (const type of [own.type, quiz.type]) assert.equal(told.mock.calls.filter(c => c.arguments[0].includes(type) && c.arguments[0].includes('registry')).length, 1);
});

for (const action of ['slash', 'plus', 'duplicate', 'paste']) {
  test('before the source answers, only an unreadable copy shows its fallback: ' + action, async t => {
    const told = t.mock.method(console, 'error', () => {});
    const menu = action === 'slash' || action === 'plus';
    const start = createDocument({ blocks: [
      callout('info', [
        { id: 'quiz', type: quiz.type, attributes: { question: 'Which?' }, version: 2, fallback: 'Which?' },
        { id: 'later', type: quiz.type, attributes: { body: 'New' }, version: 3, fallback: 'Future' },
      ]),
      paragraph('Here', { id: 'p' }),
    ] });
    const defaultDoc = action === 'plus' ? createDocument({ blocks: [paragraph('Here', { id: 'p' })] }) : start;
    const { screen, type, press, source, hold, release } = await open({ question: 'Which?' }, action === 'slash' ? {} : { defaultDoc });
    const count = pattern => screen.nodes.filter(n => n.tag === 'text' && pattern.test(n.text)).length;
    const check = () => {
      assert.equal(count(/^Which\? v\d+$/), menu ? 1 : 2);
      assert.equal(count(/^(Which\?|\[x-school-quiz\]|undefined v\d+)$/), 0);
      assert.equal(count(/^Future$/), menu ? 0 : 2);
      assert.equal(told.mock.calls.filter(c => /source's registry/.test(c.arguments[0])).length, menu ? 0 : 1);
    };
    if (menu) {
      if (action === 'slash') await type('/quiz');
      else await press(buttons(screen, 'Insert').at(-1));
      hold();
      if (action === 'slash') screen.key(field(screen), 'Enter');
      else screen.press(buttons(screen, 'Pop Quiz')[0]);
    } else {
      screen.key(field(screen), 'Escape');
      await screen.settle();
      screen.key(field(screen), 'ArrowUp');
      await screen.settle();
      const text = field(screen).props.inputValue.slice(2, -1);
      if (action === 'paste') await press(openerOf(screen, 'p'));
      hold();
      if (action === 'duplicate') screen.key(field(screen), 'Mod+D');
      else screen.paste(field(screen), { text, selection: { start: 4, end: 4 } });
    }
    await screen.settle();
    check();
    await release();
    check();
    assert.equal(count(/^Which\? v2$/), menu ? 1 : 2);
    assert.equal(source.getState().doc.blocks.filter(b => b.type === (menu ? quiz.type : 'callout')).length, menu ? 1 : 2);
  });
}

test('a paste with no readable example waits for the source without warning', async t => {
  const told = t.mock.method(console, 'error', () => {});
  const own = { id: 'quiz', type: quiz.type, version: 2, attributes: { question: 'When?' }, fallback: 'When?' };
  const defaultDoc = createDocument({ blocks: [own, paragraph('Here', { id: 'p' })] });
  const { screen, press, hold, release, source } = await open({}, { defaultDoc });
  screen.key(field(screen), 'Escape');
  await screen.settle();
  screen.key(field(screen), 'ArrowUp');
  await screen.settle();
  const text = field(screen).props.inputValue.slice(2, -1);
  screen.type(field(screen), field(screen).props.inputValue.slice(0, 2) + '\n');
  await screen.settle();
  assert.equal(source.getState().doc.blocks.length, 1);
  await press(openerOf(screen, 'p'));
  hold();
  screen.paste(field(screen), { text, selection: { start: 4, end: 4 } });
  await screen.settle();
  const shown = () => screen.nodes.filter(n => n.text?.startsWith('When?')).map(n => n.text);
  assert.deepEqual(shown(), ['When?']);
  await release();
  assert.deepEqual(shown(), ['When? v2']);
  assert.deepEqual(source.getState().doc.blocks.at(-1), own);
  assert.equal(told.mock.calls.length, 0);
});

test('a source with no registry also reports unreadable blocks when they arrive in a delta', async t => {
  const told = t.mock.method(console, 'error', () => {});
  const { screen, source } = await open({}, { registry: undefined });
  const own = { id: 'quiz', type: quiz.type, version: 2, attributes: { question: 'Hidden' }, fallback: 'Question' };
  const add = source.apply([{ op: 'insert', at: { end: 'doc' }, blocks: [own] }], { by: 'person' });
  assert.equal(add.status, 'applied');
  await screen.settle();
  assert.ok(screen.getByText('Question'));
  assert.equal(told.mock.calls.filter(c => /x-school-quiz.*source's registry/.test(c.arguments[0])).length, 1);
});
