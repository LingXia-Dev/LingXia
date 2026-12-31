import { test } from 'node:test';
import assert from 'node:assert/strict';
import { h, prepare, commit, dispatch, reset, setLoudFailures, takeActionErrors } from '../src/internal.js';
import { mkdtemp, writeFile, rm } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { render as renderPage } from '@lingxia/view/testing/wire';
import { decode } from './support/wire.mjs';

const render = view => { const out = decode(prepare(view, { env: {} })); commit(); return out; };
const byId = (nodes, id) => nodes.find(node => node.testId === id);
const key = (name, start = 0, end = start) => JSON.stringify({ key: name, selection: [start, end] });

test('a late Space down reaches the last listed handler and pins it until release', () => {
  reset();
  const seen = [];
  const view = heldKeys => () => h('page', {}, h('input', { value: '', 'aria-label': 'A', 'data-testid': 'a', heldKeys }));
  const handle = byId(render(view({ Space: event => seen.push(event) })), 'a').props.onHeldSpace;
  render(view({ Space: event => seen.push({ ...event, last: true }) }));
  render(view({}));
  assert.equal(dispatch(handle, true, 10, { previous: true }), true);
  render(view({}));
  render(view({}));
  assert.equal(dispatch(handle, false, 20), false);
  dispatch(handle, false, 20, { previous: true });
  assert.deepEqual(seen, [{ key: 'Space', held: true, timeStamp: 10, last: true }, { key: 'Space', held: false, timeStamp: 20, last: true }]);
  render(view(undefined));
  assert.equal(dispatch(handle, false, 30, { previous: true }), false);
});

test('an editor that came back during a hold does not hear the end; the one that heard the begin does', () => {
  reset();
  const seen = [];
  const view = name => () => h('page', {}, name && h('input', { value: '', 'aria-label': 'A', 'data-testid': 'a',
    heldKeys: { Space: event => seen.push([name, event.held]) } }));
  const show = name => byId(render(view(name)), 'a')?.props.onHeldSpace;
  dispatch(show('first'), true, 10, { previous: true });
  show(null);
  show('second');
  const handle = show('second');
  assert.equal(dispatch(handle, false, 20, { previous: true }), true);
  assert.equal(dispatch(handle, false, 30, { previous: true }), false, 'nothing has begun');
  dispatch(handle, true, 40, { previous: true });
  dispatch(handle, false, 50, { previous: true });
  assert.deepEqual(seen, [['first', true], ['first', false], ['second', true], ['second', false]]);
});

test('keys sends its keys as the capture set and calls the handler of the key delivered', () => {
  reset();
  const seen = [];
  const nodes = render(() => h('page', {},
    h('input', { value: '', 'aria-label': 'Search', 'data-testid': 'q',
      keys: { ArrowDown: () => seen.push('down'), Enter: () => seen.push('enter'), Home: () => seen.push('home') } }),
    h('input', { value: '', 'aria-label': 'Plain', 'data-testid': 'plain' })));
  const q = byId(nodes, 'q');
  assert.equal(q.props.keyMap, 'ArrowDown Enter Home');
  dispatch(q.props.onKeyDown, key('Enter'));
  dispatch(q.props.onKeyDown, key('ArrowDown'));
  dispatch(q.props.onKeyDown, key('ArrowUp'));
  assert.deepEqual(seen, ['enter', 'down'], 'a key the map does not list calls nothing');
  assert.equal(byId(nodes, 'plain').props.keyMap, undefined);
  assert.equal(byId(nodes, 'plain').props.onKeyDown, undefined);
});

test('keys takes only the supported keys mapped to functions; a disabled editor gets no map', () => {
  reset();
  const page = props => () => prepare(() => h('page', {}, h('input', { value: '', 'aria-label': 'A', ...props })), { env: {} });
  assert.throws(page({ keys: { F1() {} } }), /VIEW_INPUT: keys maps ArrowUp, ArrowDown, ArrowLeft, ArrowRight, Shift\+ArrowUp, Shift\+ArrowDown, Enter, Shift\+Enter, Escape, Home, End, PageUp, PageDown, Backspace, Delete, Tab, Shift\+Tab, Mod\+Shift\+<A-Y> or a useKeyCommand chord to functions/);
  for (const [key, use] of [['Mod+Z', 'Mod+Z is not a key of the field; use onUndo (Mod+Shift+Z: onRedo)'], ['Mod+Shift+Z', 'Mod+Z is not a key of the field; use onUndo (Mod+Shift+Z: onRedo)'],
    ['Mod+Y', 'Mod+Y is not a key of the field; use onRedo'], ['Mod+C', 'Mod+C is not a key of the field; use onCopy'], ['Mod+X', 'Mod+X is not a key of the field; use onCut'], ['Mod+V', 'Mod+V is not a key of the field; use onPaste'],
    ['Mod+A', 'Mod+A is not a key of the field; use onSelectAll']])
    assert.throws(page({ keys: { [key]() {} } }), error => error.message.split('\n')[0] === `VIEW_INPUT: ${use}`, key);
  for (const key of ['Mod+Shift+v', 'Mod+ArrowUp', 'Alt+ArrowLeft', 'Shift+ArrowLeft', 'Shift+Delete', 'Alt+Enter'])
    assert.throws(page({ keys: { [key]() {} } }), /VIEW_INPUT: keys maps/, key);
  assert.throws(page({ keys: { Enter: true } }), /VIEW_INPUT: keys maps/);
  assert.throws(page({ keys: {} }), /VIEW_INPUT: keys maps/);
  assert.throws(page({ keys() {} }), /VIEW_INPUT: keys maps/);
  const extended = byId(render(() => h('page', {}, h('input', { value: '', 'aria-label': 'A', 'data-testid': 'ext',
    keys: { Backspace() {}, Tab() {}, 'Shift+Tab'() {}, 'Mod+B'() {} } }))), 'ext');
  assert.equal(extended.props.keyMap, 'Backspace Tab Shift+Tab Mod+B');
  const chords = byId(render(() => h('page', {}, h('textarea', { value: '', 'aria-label': 'A', 'data-testid': 'chords',
    keys: { 'Mod+Shift+ArrowUp'() {}, 'Mod+Shift+ArrowDown'() {}, 'Alt+ArrowUp'() {}, 'Alt+ArrowDown'() {}, 'Mod+Shift+V'() {}, 'Mod+Shift+C'() {} } }))), 'chords');
  assert.equal(chords.props.keyMap, 'Mod+Shift+ArrowUp Mod+Shift+ArrowDown Alt+ArrowUp Alt+ArrowDown Mod+Shift+V Mod+Shift+C');
  // A chat composer: Enter sends, Shift+Enter breaks the line, Mod+Enter and a page's Mod+S bind as useKeyCommand's.
  const composer = byId(render(() => h('page', {}, h('textarea', { value: '', 'aria-label': 'A', 'data-testid': 'composer',
    keys: { Enter() {}, 'Shift+Enter'() {}, 'Mod+Enter'() {}, 'Mod+Shift+Enter'() {}, 'Mod+S'() {}, 'Mod+Shift+1'() {} } }))), 'composer');
  assert.equal(composer.props.keyMap, 'Enter Shift+Enter Mod+Enter Mod+Shift+Enter Mod+S Mod+Shift+1');
  const off = byId(render(() => h('page', {}, h('input', { value: '', disabled: true, 'aria-label': 'A', 'data-testid': 'a', keys: { Enter() {} } }))), 'a');
  assert.equal(off.props.keyMap, undefined);
});

test('a handler hears the key and its selection; the editor handles it unless the handler prevents it', () => {
  reset();
  const seen = [];
  const nodes = render(() => h('page', {}, h('textarea', { value: 'abc', 'aria-label': 'A', 'data-testid': 'a',
    keys: { Enter(event) { seen.push([event.key, event.selection.start, event.selection.end, event.timeStamp > 0]); event.preventDefault(); }, Backspace() {} } })));
  const a = byId(nodes, 'a');
  assert.equal(dispatch(a.props.onKeyDown, key('Enter', 1, 2)), 'prevented');
  assert.deepEqual(seen, [['Enter', 1, 2, true]]);
  assert.equal(dispatch(a.props.onKeyDown, key('Backspace')), true, 'not prevented: the editor deletes');
});

test('a key prevented before its handler throws stays prevented', () => {
  reset();
  setLoudFailures(false);
  const nodes = render(() => h('page', {}, h('textarea', { value: '', 'aria-label': 'A', 'data-testid': 'a',
    keys: { Enter(event) { event.preventDefault(); throw new Error('late'); }, Tab() { throw new Error('early'); } } })));
  const a = byId(nodes, 'a');
  try {
    assert.equal(dispatch(a.props.onKeyDown, key('Enter')), 'prevented');
    assert.equal(dispatch(a.props.onKeyDown, key('Tab')), true);
    assert.equal(takeActionErrors().length, 2);
  } finally { setLoudFailures(true); }
});

async function withPage(source, run) {
  const root = await mkdtemp(join(tmpdir(), 'lingxia-view-keys-'));
  try {
    await writeFile(join(root, 'lxapp.json'), '{}');
    await writeFile(join(root, 'page.tsx'), source);
    await run(await renderPage(join(root, 'page.tsx')));
  } finally { await rm(root, { recursive: true, force: true }); }
}

const textOf = node => node.children[0]?.text ?? node.text;
const composer = `import { useLocal } from '@lingxia/view';
export function render() {
  const body = useLocal('hi'), line = useLocal('go'), sent = useLocal(''), take = useLocal(true);
  const send = (what: string) => sent.set(sent.value + what + ';');
  return <view>
    <textarea data-testid="body" bind={body} aria-label="Body" onSelectionChange={() => {}} keys={{
      Enter: event => { if (take.value) { event.preventDefault(); send(body.value); } },
      Backspace: event => { if (take.value) event.preventDefault(); },
    }} />
    <input data-testid="line" bind={line} aria-label="Line" onSubmit={() => send('submit')} keys={{ Enter: () => send('enter') }} />
    <button data-testid="pass" onClick={() => take.set(false)}>Pass</button>
    <text data-testid="sent">{sent.value}</text>
  </view>;
}
`;

test('Enter breaks the line or submits unless prevented; Backspace deletes, and is heard where nothing is left to delete', () => withPage(composer, screen => {
  const body = () => screen.getByTestId('body');
  assert.deepEqual(screen.key(body(), 'Enter'), { prevented: true });
  assert.deepEqual(screen.key(body(), 'Backspace', { selection: { start: 0, end: 0 } }), { prevented: true });
  assert.equal(body().props.inputValue, 'hi', 'prevented: no line break');
  assert.deepEqual(screen.key(body(), 'Backspace', { selection: { start: 0, end: 1 } }), { prevented: false });
  assert.equal(body().props.inputValue, 'i', 'the selection goes first');
  screen.type(body(), 'abc');
  screen.selectText(body(), 2);
  for (const left of ['ac', 'c']) {
    screen.key(body(), 'Backspace');
    assert.equal(body().props.inputValue, left, 'from where the caret was left');
  }
  assert.deepEqual(screen.key(body(), 'Backspace'), { prevented: true }, 'at the start now');
  screen.type(body(), 'hi');
  screen.key(body(), 'Backspace');
  assert.equal(body().props.inputValue, 'h', 'another text: from its end');
  screen.type(body(), 'hi');
  assert.equal(textOf(screen.getByTestId('sent')), 'hi;');
  screen.press(screen.getByTestId('pass'));
  assert.deepEqual(screen.key(body(), 'Enter', { selection: { start: 1, end: 1 } }), { prevented: false });
  assert.equal(body().props.inputValue, 'h\ni', 'not prevented: the line breaks at the caret');
  screen.key(body(), 'Backspace', { selection: { start: 2, end: 2 } });
  assert.equal(body().props.inputValue, 'hi', 'the character before the caret goes');
  assert.deepEqual(screen.key(screen.getByTestId('line'), 'Enter'), { prevented: false });
  assert.equal(textOf(screen.getByTestId('sent')), 'hi;enter;submit;', 'a single-line editor submits after the handler');
}));

test('a page test hears a key with its edge, and what the field does by itself away from it', () => withPage(`import { useLocal } from '@lingxia/view';
export function render() {
  const text = useLocal('ab\\ncd'), heard = useLocal('');
  const say = (event: { key: string; edge?: string }) => heard.set(heard.value + event.key + ':' + event.edge + ' ');
  return <view>
    <textarea data-testid="f" bind={text} aria-label="A" onSelectionChange={() => {}} keys={{ ArrowUp: say, ArrowDown: say, ArrowLeft: say, ArrowRight: say, Delete: say, Backspace: say }} />
    <text data-testid="heard">{heard.value}</text>
  </view>;
}
`, screen => {
  const f = () => screen.getByTestId('f');
  screen.selectText(f(), 4);
  screen.key(f(), 'ArrowUp');
  screen.key(f(), 'ArrowDown');
  screen.key(f(), 'ArrowRight');
  assert.equal(textOf(screen.getByTestId('heard')), 'ArrowUp:undefined ArrowDown:end ', 'the caret moves on');
  screen.key(f(), 'ArrowRight');
  screen.key(f(), 'Delete');
  assert.equal(textOf(screen.getByTestId('heard')), 'ArrowUp:undefined ArrowDown:end ArrowRight:end Delete:end ');
  screen.selectText(f(), 0);
  screen.key(f(), 'Delete');
  assert.equal(f().props.inputValue, 'b\ncd');
  screen.key(f(), 'ArrowLeft');
  assert.equal(textOf(screen.getByTestId('heard')).split(' ').at(-2), 'ArrowLeft:start');
}));

test('a keys handler that returns a boolean fails: it returns nothing and keeps the key with preventDefault', () => withPage(`import { useLocal } from '@lingxia/view';
export function render() { const v = useLocal(''); return <input data-testid="f" aria-label="x" bind={v} keys={{ Enter: () => true as never }} />; }`, screen => {
  assert.throws(() => screen.key(screen.getByTestId('f'), 'Enter'), /VIEW_HANDLER: keys of <input data-testid="f"> returned true; it returns nothing: call event\.preventDefault\(\) to keep the key from the editor/);
}));
