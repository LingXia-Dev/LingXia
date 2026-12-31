// A letter more in a text of a file: the rest of the file, and every other letter, is as it was.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { at, middleOf, open, saved, tap, wide } from '../testing/board.mjs';
import { createHuapingSource } from '../source/source.ts';

const base = { angle: 0, strokeColor: '#1e1e1e', backgroundColor: 'transparent', fillStyle: 'solid', strokeWidth: 2, strokeStyle: 'solid', roughness: 1, opacity: 100, groupIds: [], frameId: null, roundness: null, seed: 1, version: 3, versionNonce: 7, isDeleted: false, updated: 1, link: null, locked: false };
const textIn = (id, words, more = {}) => ({ ...base, id, type: 'text', x: 0, y: 0, width: 400, height: 25 * words.split('\n').length, text: words, originalText: words, fontSize: 20, fontFamily: 5, textAlign: 'left', verticalAlign: 'top', containerId: null, autoResize: true, lineHeight: 1.25, boundElements: null, ...more });
const WORDS = {
  'an address': 'See https://example.com/a_b/(c)?q=1&r=%20#top, or mail me@example.com',
  prices: '$5 to $10, $x^2$ and US$ 1,000.00',
  'several lines': 'One\n\n  Two, further in\n\tThree\nFour\n',
  'spaces at both ends': '  between  two  spaces   ',
  'signs of a markup': '# not a *title* & <b>not bold</b> \\n `code` [x](y)',
  emoji: 'Go 👩‍👩‍👧‍👦 🇪🇺 👍🏽 ❤️',
  'other scripts': '画板 — עברית العربية हिन्दी ไทย 한국어',
  'letters made of two': 'e\u0301 and é, ﬁ, a\u00a0b\u200bc',
  'lines of another system': 'One\r\nTwo\r\nThree',
};
/** What an editor counts itself, and what follows from longer words: the room of the text, of its shape, and where its arrows meet that. */
const OWN = new Set(['version', 'versionNonce', 'updated', 'index', 'boundElements']);
const FOLLOWS = new Set(['x', 'y', 'width', 'height', 'text', 'originalText', 'points']);

/** Types a letter behind the words of each text, saves, and answers what the file has then and which texts a press did not reach. */
export async function typeInto(file, ids) {
  let written = null;
  const source = createHuapingSource({ key: 'flow', load: async () => ({ text: JSON.stringify(file), version: '1' }), save: async ({ text }) => { written = text; return { status: 'saved', version: '2' }; } });
  await source.open();
  const screen = await open(source, { ...wide, viewport: { width: at.width, height: at.height } });
  const missed = [];
  for (const id of ids) {
    const { containerId, originalText } = file.elements.find(each => each.id === id);
    tap(screen, middleOf(screen, containerId ?? id), 2);
    const [field] = screen.queryAll(node => node.testId === 'board-text');
    if (field?.props.inputValue === originalText) screen.type(field, `${originalText}x`);
    else missed.push(id);
    if (field) screen.key(screen.getByTestId('board-text'), 'Escape');
    screen.key(screen.getByTestId('board-keys'), 'Escape');
    await screen.settle();
  }
  if (missed.length < ids.length) assert.equal((await saved(screen, source)).status, 'saved');
  source.close();
  return { after: written && JSON.parse(written), missed };
}

/** The one letter in each of `ids` is all that is different. */
export function assertOnly(file, after, ids) {
  assert.deepEqual({ ...after, elements: null, files: null }, { ...file, elements: null, files: null });
  for (const element of file.elements) {
    const is = after.elements.find(({ id }) => id === element.id);
    const isTyped = ids.includes(element.id);
    const follows = isTyped || ids.some(id => file.elements.find(each => each.id === id).containerId === element.id) || element.type === 'arrow';
    for (const [field, value] of Object.entries(element)) if (!OWN.has(field) && !(follows && FOLLOWS.has(field))) assert.deepEqual(is[field] ?? null, value ?? null, `${field} of ${element.id}`);
    if (isTyped) assert.deepEqual([is.originalText, is.text.replace(/\s/g, '')], [`${element.originalText}x`, `${element.originalText}x`.replace(/\s/g, '')]);
  }
}

test('a save leaves a field open that was emptied to type anew, and it is the same field after', async () => {
  const source = createHuapingSource({ key: 'k', load: async () => ({ text: JSON.stringify({ type: 'excalidraw', version: 2, elements: [textIn('t', 'Old words')] }), version: '1' }), save: async () => ({ status: 'saved', version: '2' }) });
  await source.open();
  const screen = await open(source, wide);
  tap(screen, middleOf(screen, 't'), 2);
  await screen.settle();
  const field = () => screen.getByTestId('board-text');
  const { id } = field();
  screen.type(field(), '');
  await screen.settle();
  await saved(screen, source);
  assert.equal(field().id, id);
  for (const words of ['New', 'New words']) {
    screen.type(field(), words);
    await screen.settle();
    assert.equal((await saved(screen, source)).status, 'saved');
    assert.equal(field().id, id);
  }
  assert.deepEqual(source.getState().drawing.elements.filter(({ isDeleted }) => !isDeleted).map(({ originalText }) => originalText), ['New words']);
  await source.close();
});

test('one letter typed in a text or a label of a file is all that changes in it', async () => {
  const elements = Object.values(WORDS).flatMap((words, i) => {
    const [x, y] = [(i % 3) * 1_500, Math.floor(i / 3) * 400];
    return [
      { ...base, id: `box${i}`, type: 'rectangle', x: x + 700, y, width: 600, height: 260, boundElements: [{ id: `label${i}`, type: 'text' }] },
      textIn(`label${i}`, words, { x: x + 720, y: y + 20, containerId: `box${i}`, textAlign: 'center', verticalAlign: 'middle' }),
      textIn(`text${i}`, words, { x, y }),
    ];
  });
  const file = { type: 'excalidraw', version: 2, source: 'elsewhere', elements: [...elements, textIn('other', WORDS['several lines'], { y: 1_300 })], appState: { viewBackgroundColor: '#ffffff', gridSize: 20 }, files: {} };
  const ids = elements.filter(({ type }) => type === 'text').map(({ id }) => id);
  const { after, missed } = await typeInto(file, ids);
  assert.deepEqual(missed, []);
  assertOnly(file, after, ids);
});

test('words are typed as the board draws them, without gaps beside Chinese, in a text, a label and a note', async () => {
  const words = '使用GPU渲染';
  const holder = (id, type, x, more) => ({ ...base, id, type, x, y: 200, width: 200, height: 120, boundElements: [{ id: `${id}-words`, type: 'text' }], ...more });
  const arrow = { points: [[0, 0], [200, 120]], startBinding: null, endBinding: null, startArrowhead: null, endArrowhead: 'arrow', elbowed: false };
  const elements = [
    textIn('text', words),
    ...[holder('shape', 'rectangle', 0), holder('note', 'stickynote', 300), holder('arrow', 'arrow', 600, arrow)]
      .flatMap(each => [each, textIn(`${each.id}-words`, words, { x: each.x + 20, y: 245, width: 160, containerId: each.id, textAlign: 'center', verticalAlign: 'middle' })]),
  ];
  const source = createHuapingSource({ key: 'k', load: async () => ({ text: JSON.stringify({ type: 'excalidraw', version: 2, elements }), version: '1' }), save: async () => ({ status: 'saved', version: '2' }) });
  await source.open();
  const screen = await open(source, wide);
  for (const id of ['text', 'shape', 'note', 'arrow']) {
    tap(screen, middleOf(screen, id), 2);
    await screen.settle();
    const [field] = screen.queryAll(node => node.tag === 'textarea');
    assert.equal(field?.props.inputValue, words, id);
    assert.equal(field.props.textAutospace, 'no-autospace', id);
    screen.key(field, 'Escape');
    screen.key(screen.getByTestId('board-keys'), 'Escape');
    await screen.settle();
  }
  source.close();
});
