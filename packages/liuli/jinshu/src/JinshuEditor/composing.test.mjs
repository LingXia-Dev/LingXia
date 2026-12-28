// A word can still be composing when the person leaves, saves or presses a command.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { renderPage, openerOf } from '../testing/harness.mjs';
import { createJinshuSource, serveOn } from '../testing/source.mjs';
import { createDocument, paragraph, plainText } from '../schema/index.ts';
const phone = { pointer: 'coarse', sizeClass: 'compact' };
const labelOf = n => n.props.ariaLabel ?? n.props['aria-label'];
async function open(blocks, attributes = '', env = phone) {
  const copies = [];
  const source = createJinshuSource({ key: 'w3', defaultDoc: createDocument({ blocks }), saveAs: async ({ text }) => {
    copies.push(text);
    return { status: 'saved' };
  } });
  const screen = await renderPage(linked => `import { useView, useLocal } from '@lingxia/view';
import { JinshuEditor } from ${JSON.stringify(`${linked}/src/JinshuEditor/JinshuEditor`)};
export function render() {
  const { actions } = useView();
  const shown = useLocal(true);
  return <page><button aria-label="Leave the page" onClick={() => shown.set(false)}><text>x</text></button>
    {shown.value && actions?.syncDoc && <JinshuEditor channel={actions.syncDoc} docKey="w3" confirmLeave={false} ${attributes} />}</page>;
}`, { env, actions: {}, channels: { syncDoc: (params, channel) => serveOn(source, params, channel) } });
  await screen.settle();
  screen.press(openerOf(screen, blocks[0].id)); await screen.settle();
  const field = () => screen.queryAll(n => n.tag === 'textarea')[0];
  const by = l => screen.queryAll(n => labelOf(n) === l)[0];
  const text = () => source.getState().doc.blocks.map(b => plainText(b.runs)).join('|');
  const type = (words, composing) => { screen.type(field(), words, { composing }); };
  return { screen, source, copies, field, by, text, type, settle: () => screen.settle() };
}
const start = [paragraph('Meet', { id: 'a' })];
async function word(s) {
  s.type('Meet ', false);
  await s.settle();
  for (const w of ['Meet A', 'Meet An', 'Meet Ann']) s.type(w, true);
  s.screen.selectText(s.field(), 8, 8);
  await s.settle();
}

test('the page is left while the last word is still the keyboard’s', async () => {
  const s = await open(start); await word(s);
  s.screen.press(s.by('Leave the page')); await s.settle();
  assert.equal(s.text(), 'Meet Ann');
});
test('ten seconds go by after the last word', async () => {
  const s = await open(start); await word(s);
  await s.screen.advance(10000); await s.settle();
  assert.equal(s.text(), 'Meet Ann');
});
test('the Undo button right after a word', async () => {
  const s = await open(start); await word(s);
  const button = s.by('Undo'); assert.ok(button, 'there is an Undo button');
  s.screen.press(button); await s.settle();
  assert.equal(s.text(), 'Meet');
  s.screen.press(s.by('Redo'));
  await s.settle();
  assert.equal(s.text(), 'Meet Ann');
});
test('the keyboard’s Undo right after a word', async () => {
  const s = await open(start); await word(s);
  // The input method takes back its own word; the page hears of the next one.
  assert.ok(!s.screen.undo(s.field()).prevented);
  await s.settle();
  assert.equal(s.field().props.inputValue, 'Meet ');
  assert.ok(s.screen.undo(s.field()).prevented);
  await s.settle();
  assert.equal(s.text(), 'Meet');
  s.screen.redo(s.field());
  await s.settle();
  assert.equal(s.text(), 'Meet ');
});
test('Bold right after a word, and typing on', async () => {
  const s = await open(start); await word(s);
  s.screen.press(s.by('Bold')); await s.settle();
  const v = s.field().props.inputValue;
  assert.ok(v.includes('Ann'), v);
  assert.match(v, /^Meet Ann|^Meet \*\*Ann/, v);
});
test('turned into a heading right after a word', async () => {
  const s = await open(start); await word(s);
  s.screen.press(s.by('Text')); await s.settle();
  const b = s.by('Heading 1') ?? s.screen.getByText('Heading 1').parent;
  assert.ok(b, s.screen.queryAll(n => n.tag === 'button').map(labelOf).join(','));
  s.screen.press(b); await s.settle();
  assert.equal(s.source.getState().doc.blocks[0].type, 'heading');
  assert.equal(s.text(), 'Meet Ann');
});
test('the menu of kinds is searched as one types', async () => {
  const s = await open([paragraph('', { id: 'a' })]);
  s.type('/', false); await s.settle();
  const all = s.screen.queryAll(n => n.props.role === 'option').length;
  s.type('/ta', true); await s.settle();
  const some = s.screen.queryAll(n => n.props.role === 'option').length;
  s.type('', false);
  await s.settle();
  s.type('/ta', true);
  await s.screen.advance(800);
  await s.settle();
  assert.equal(s.screen.queryAll(n => n.props.role === 'option').length, some);
  assert.equal(s.text(), '');
  assert.ok(all > 0 && some > 0 && some < all, `${all} -> ${some}`);
});
test('another block is pressed right after a word', async () => {
  const s = await open([...start, paragraph('Next', { id: 'b' })]); await word(s);
  s.screen.press(openerOf(s.screen, 'b')); await s.settle();
  assert.equal(s.text(), 'Meet Ann|Next');
});
test('Enter right after a word', async () => {
  const s = await open(start); await word(s);
  s.screen.key(s.field(), 'Enter'); await s.settle();
  assert.ok(s.text().startsWith('Meet Ann'), s.text());
});
test('the file is saved right after a word', async () => {
  const s = await open(start); await word(s);
  const got = s.source.saveAs(); await s.settle();
  assert.equal((await got).status, 'saved');
  assert.match(s.copies[0], /Meet Ann/);
  assert.equal(s.text(), 'Meet Ann');
});

test('the same word across a save is undone and redone whole', async () => {
  const s = await open(start);
  s.type('Meet A', true);
  await s.screen.advance(800);
  await s.settle();
  assert.equal(s.text(), 'Meet A');
  const copy = s.source.saveAs();
  await s.settle();
  assert.equal((await copy).status, 'saved');
  assert.match(s.copies[0], /Meet A/);
  s.type('Meet Ann', true);
  await s.screen.advance(800);
  s.type('Meet Ann ', false);
  await s.settle();
  s.screen.undo(s.field());
  await s.settle();
  assert.equal(s.text(), 'Meet');
  s.screen.redo(s.field());
  await s.settle();
  assert.equal(s.text(), 'Meet Ann ');
});

test('composed delimiters stay letters until the final change repeats them', async () => {
  for (const [words, kind] of [['# ', 'heading'], ['- ', 'list'], ['**a**', 'paragraph']]) {
    const s = await open([paragraph('', { id: 'a' })]);
    if (kind === 'heading') s.type(words, true);
    else for (let i = 1; i <= words.length; i++) s.type(words.slice(0, i), true);
    await s.screen.advance(700);
    await s.settle();
    assert.equal(s.text(), words);
    s.type(words, false);
    await s.settle();
    s.screen.press(s.by('Leave the page'));
    await s.settle();
    const block = s.source.getState().doc.blocks[0];
    assert.equal(block.type, kind);
    if (kind === 'paragraph') assert.deepEqual(block.runs, [{ text: 'a', bold: true }]);
  }
});

test('a selection during composition is where a command applies', async () => {
  const s = await open(start);
  await word(s);
  s.screen.selectText(s.field(), 0, 4);
  s.screen.press(s.by('Bold'));
  await s.settle();
  assert.equal(s.field().props.inputValue, '**Meet** Ann');
});

test('a change beside a composing word waits for the end of that word', async () => {
  const s = await open(start);
  s.type('Meet An', true);
  await s.settle();
  const result = s.source.apply([{ op: 'text', target: { blockId: 'a' }, from: 0, to: 0, insert: [{ text: 'Today ' }] }], { by: 'person' });
  assert.equal(result.status, 'applied');
  await s.settle();
  assert.equal(s.field().props.inputValue, 'Meet An');
  await s.screen.advance(800);
  s.type('Meet Ann', false);
  await s.settle();
  assert.equal(s.field().props.inputValue, 'Today Meet Ann');
  s.screen.press(s.by('Leave the page'));
  await s.settle();
  assert.equal(s.text(), 'Today Meet Ann');
});
