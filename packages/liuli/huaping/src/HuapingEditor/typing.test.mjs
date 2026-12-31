// Wherever a person types something of the drawing, a save has it, one undo takes it back, and it is what was typed.
import { describe, it } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync, readdirSync, statSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { join } from 'node:path';
import { parseDrawing, serializeDrawing, sketch } from '../schema/index.ts';
import { writtenIn } from '../schema/ops.ts';
import { createHuapingSource } from '../source/source.ts';
import { broad, middleOf, saved, tap } from '../testing/board.mjs';
import { layBoard, renderPage } from '../testing/harness.mjs';

const JSON_LETTERS = '{"type":"excalidraw","elements":[{"id":"r99","type":"rectangle","x":0,"y":0,"width":80,"height":50}]}';
const start = () => sketch().shape('s', 'rectangle', [100, 150, 160, 80], { text: 'Old' }).shape('bare', 'ellipse', [100, 300, 160, 80]).text('t', 'Old', [400, 150]).frame('f', 'Old', [400, 300, 200, 150]).drawing();
async function board(drawing = start()) {
  const file = { text: serializeDrawing(drawing), version: '1' };
  const source = createHuapingSource({ key: 'k', load: async () => ({ ...file }), save: async ({ text }) => { Object.assign(file, { text, version: `${file.version}+` }); return { status: 'saved', version: file.version }; } });
  await source.open();
  const other = createHuapingSource({ key: 'other', load: async () => ({ text: '', version: '1' }) });
  await other.open();
  const screen = await renderPage(
    linked => `import { useLocal, useView } from '@lingxia/view';
import { HuapingEditor } from ${JSON.stringify(`${linked}/src/HuapingEditor/HuapingEditor`)};
export function render() {
  const { actions } = useView();
  const key = useLocal('k');
  return <page>
    <button data-testid="other" onClick={() => key.set('other')}><text>Other</text></button>
    <HuapingEditor channel={actions.syncDrawing} drawingKey={key.value} label="Flow" data-testid="board" className="grow" />
  </page>;
}`,
    { env: broad, channels: { syncDrawing: (params, channel) => (params.drawing === 'k' ? source : other).serve(params, channel) } },
  );
  await screen.settle();
  layBoard(screen, 'board', broad.viewport.width, broad.viewport.height);
  await screen.settle();
  return { source, screen, file, at: id => source.getState().drawing.elements.find(each => each.id === id && !each.isDeleted), stored: () => parseDrawing(file.text).drawing.elements.filter(({ isDeleted }) => !isDeleted) };
}
const isThere = (screen, id) => screen.queryAll(node => node.testId === id).length > 0;
const type = async (screen, id, letters) => { screen.type(screen.getByTestId(id), letters); await screen.settle(); };
const wordsOn = ({ source }, id) => { const { elements } = source.getState().drawing; const element = elements.find(each => each.id === id); return writtenIn(elements.find(each => each.containerId === id && !each.isDeleted) ?? element); };
const typeOn = id => async ({ screen }) => { tap(screen, middleOf(screen, id), 2); await screen.settle(); };
const endWords = async ({ screen }) => { screen.key(screen.getByTestId('board-text'), 'Mod+Enter'); await screen.settle(); };

/** Every field for something of the drawing: how it opens and ends, its letters, and what the drawing has of it. */
const FIELDS = [
  ['the words on a shape', 'board-text', typeOn('s'), endWords, all => wordsOn(all, 's'), 'Old', ['Hello', 'Hello world']],
  ['the first words on a shape', 'board-text', typeOn('bare'), endWords, all => wordsOn(all, 'bare'), '', ['Hello', 'Hello world']],
  ['a text', 'board-text', typeOn('t'), endWords, all => wordsOn(all, 't'), 'Old', ['Hello', 'Hello world']],
  ['a new text', 'board-text', async ({ screen }) => { screen.press(screen.getByTestId('board-tool-text')); tap(screen, [800, 500]); await screen.settle(); }, endWords, ({ source }) => source.getState().drawing.elements.find(({ type, id, isDeleted, containerId }) => type === 'text' && id !== 't' && !containerId && !isDeleted)?.originalText, undefined, ['Hello', 'Hello world']],
  ['the name of a frame', 'board-text', async ({ screen }) => { const [x, y] = middleOf(screen, 'f'); tap(screen, [x - 100, y + 10], 2); await screen.settle(); }, endWords, ({ at }) => at('f').name, 'Old', ['Hello', 'Hello world']],
  ['an address', 'board-link-field', async ({ screen }) => { tap(screen, middleOf(screen, 's')); await screen.settle(); screen.command('Mod+K'); await screen.settle(); }, async ({ screen }) => { screen.press(screen.getByTestId('board-link-done')); await screen.settle(); }, ({ at }) => at('s').link, null, ['https://example.com/a', 'https://example.com/all']],
  ['a color', 'board-style-panel-stroke-code', async ({ screen }) => { tap(screen, middleOf(screen, 's')); await screen.settle(); screen.press(screen.getByTestId('board-style-panel-stroke-more')); await screen.settle(); }, async ({ screen }) => { screen.blur(screen.getByTestId('board-style-panel-stroke-code')); await screen.settle(); }, ({ at }) => at('s').strokeColor, '#1e1e1e', ['#112233', '#445566']],
];

for (const [what, field, begin, end, has, was, [first, second]] of FIELDS)
  describe(what, () => {
    it('is unsaved while it is typed, is in a save asked for elsewhere, and typing goes on as one step', async () => {
      const all = await board();
      const { source, screen } = all;
      await begin(all);
      assert.equal(source.getState().unsaved, 'none');
      await type(screen, field, first);
      assert.equal(source.getState().unsaved, 'in-memory');
      assert.equal((await saved(screen, source)).status, 'saved');
      assert.deepEqual([has(all), source.getState().unsaved, isThere(screen, field)], [first, 'none', true]);
      assert.ok(all.file.text.includes(first), 'it is in the file');
      await type(screen, field, second);
      assert.equal(source.getState().unsaved, 'in-memory');
      await end(all);
      assert.equal(has(all), second);
      source.undo();
      await screen.settle();
      assert.deepEqual([has(all), source.getState().canUndo], [was, false]);
      source.redo();
      await screen.settle();
      assert.equal(has(all), second);
      source.close();
    });

    it('goes on its own drawing when the page shows another', async () => {
      const all = await board();
      await begin(all);
      await type(all.screen, field, first);
      all.screen.press(all.screen.getByTestId('other'));
      await all.screen.settle();
      assert.equal(has(all), first);
      all.source.close();
    });
  });

it('words are on the drawing and in its draft a second after they are typed, and typing goes on as one step', async () => {
  for (const [what, field, begin, end, has, was, [first, second]] of FIELDS.filter(([, field]) => field === 'board-text')) {
    const all = await board();
    const { source, screen } = all;
    await begin(all);
    await type(screen, field, first);
    screen.advance(1000);
    await screen.settle();
    assert.deepEqual([has(all), isThere(screen, field)], [first, true], what);
    assert.notEqual(source.getState().unsaved, 'none');
    await type(screen, field, second);
    screen.advance(1000);
    await screen.settle();
    await end(all);
    assert.equal(has(all), second, what);
    source.undo();
    await screen.settle();
    assert.deepEqual([has(all), source.getState().canUndo], [was, false], `${what}: one step`);
    source.close();
  }
});

it('letters that are a drawing are letters wherever they are typed', async () => {
  for (const [what, field, begin, end, has] of FIELDS.filter(([, field]) => field === 'board-text')) {
    const all = await board();
    await begin(all);
    await type(all.screen, field, JSON_LETTERS);
    await saved(all.screen, all.source);
    assert.deepEqual([has(all), isThere(all.screen, field)], [JSON_LETTERS, true], what);
    await end(all);
    assert.equal(has(all), JSON_LETTERS, what);
    assert.ok(!all.at('r99'), what);
    all.source.close();
  }
});

it('letters that are no address stay in the field with the reason, and are on no drawing and in no save', async () => {
  const all = await board();
  const { screen, source } = all;
  await FIELDS[5][2](all);
  await type(screen, 'board-link-field', 'see below');
  screen.press(screen.getByTestId('board-link-done'));
  await screen.settle();
  assert.ok(screen.getByText('This is not a web or email address'));
  assert.deepEqual([(await saved(screen, source)).reason, all.at('s').link, isThere(screen, 'board-link-field')], ['unfinished-text', null, true]);
  await type(screen, 'board-link-field', 'example.com');
  assert.equal(screen.queryAll(node => node.text === 'This is not a web or email address').length, 0, 'the reason goes with the next letter');
  screen.press(screen.getByTestId('board-link-done'));
  await screen.settle();
  assert.deepEqual([all.at('s').link, isThere(screen, 'board-link-field')], ['https://example.com', false]);
  source.close();
});

it('an address that a save took goes again when the dialog is put away', async () => {
  const all = await board();
  const { screen, source } = all;
  const address = FIELDS[5];
  await address[2](all);
  await type(screen, 'board-link-field', 'https://example.com/a');
  screen.command('Mod+S');
  await screen.settle();
  assert.deepEqual([all.stored().find(({ id }) => id === 's').link, isThere(screen, 'board-link-field')], ['https://example.com/a', true]);
  screen.escape();
  await screen.settle();
  assert.deepEqual([isThere(screen, 'board-link-field'), all.at('s').link], [false, null]);
  source.close();
});

it('a color that is none counts for nothing', async () => {
  const all = await board();
  const { screen, source } = all;
  const color = FIELDS[6];
  await color[2](all);
  await type(screen, 'board-style-panel-stroke-code', '#12');
  assert.equal(all.at('s').strokeColor, '#1e1e1e');
  await color[3](all);
  assert.equal(screen.getByTestId('board-style-panel-stroke-code').props.inputValue, '#1e1e1e');
  source.close();
});

it('a color field says what the drawing does once nobody types in it', async () => {
  const all = await board();
  const { screen, source } = all;
  const [, field, begin] = FIELDS[6];
  await begin(all);
  const shown = () => screen.getByTestId(field).props.inputValue;
  screen.press(screen.getByTestId('board-style-panel-stroke-red-5'));
  await screen.settle();
  assert.equal(shown(), '#e03131');
  screen.press(screen.getByTestId('board-undo'));
  await screen.settle();
  assert.equal(shown(), '#1e1e1e');
  source.edit(plan => plan.style('s', { strokeColor: '#1971c2' }));
  await screen.settle();
  assert.equal(shown(), '#1971c2');
  // Typed for this shape, it is not for the next one.
  await type(screen, field, '#112233');
  tap(screen, middleOf(screen, 'bare'));
  await screen.settle();
  assert.deepEqual([all.at('s').strokeColor, all.at('bare').strokeColor], ['#112233', '#1e1e1e']);
  source.close();
});

it('every field in the sources that holds something of the drawing is one a save knows of', () => {
  const src = fileURLToPath(new URL('..', import.meta.url));
  /** What is searched for, and the board's own field for keys, hold nothing of the drawing. */
  const OTHERS = ['FindBar.tsx', 'KeyField.tsx'];
  const walk = folder => readdirSync(folder).flatMap(name => { const path = join(folder, name); return statSync(path).isDirectory() ? walk(path) : [path]; });
  let count = 0;
  for (const path of walk(src)) {
    if (!path.endsWith('.tsx') || path.includes('.examples.') || OTHERS.some(name => path.endsWith(name))) continue;
    const text = readFileSync(path, 'utf8');
    for (const { index } of text.matchAll(/<(?:input|textarea|TextInput|TextArea|SearchInput|NumberInput)\b/g)) {
      count += 1;
      // The whole tag: up to its own end, past those of what is in braces.
      let [depth, end] = [0, index];
      while (depth || !/[>]/.test(text[end])) { depth += text[end] === '{' ? 1 : text[end] === '}' ? -1 : 0; end += 1; }
      const tag = text.slice(index, end);
      assert.ok(/\{\.\.\.(typed|useTyped\()/.test(tag), `${path}: a field without useTyped: ${tag.slice(0, 80)}`);
    }
  }
  assert.ok(count >= 3);
});
