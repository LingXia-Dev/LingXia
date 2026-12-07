import { test } from 'node:test';
import assert from 'node:assert/strict';
import { h, prepare, commit, dispatch, reset } from '../src/internal.js';
import { decode } from './support/wire.mjs';

const render = view => { const out = decode(prepare(view, { env: {} })); commit(); return out; };
const byId = (nodes, id) => nodes.find(node => node.testId === id);

test('keys sends its keys as the capture set and calls the handler of the key delivered', () => {
  reset();
  const seen = [];
  const nodes = render(() => h('page', {},
    h('input', { value: '', 'aria-label': 'Search', 'data-testid': 'q',
      keys: { ArrowDown: () => seen.push('down'), Enter: () => seen.push('enter'), Home: () => seen.push('home') } }),
    h('input', { value: '', 'aria-label': 'Plain', 'data-testid': 'plain' })));
  const q = byId(nodes, 'q');
  assert.equal(q.props.keyMap, 'ArrowDown Enter Home');
  dispatch(q.props.onKeyDown, 'Enter');
  dispatch(q.props.onKeyDown, 'ArrowDown');
  dispatch(q.props.onKeyDown, 'ArrowUp');
  assert.deepEqual(seen, ['enter', 'down'], 'a key the map does not list calls nothing');
  assert.equal(byId(nodes, 'plain').props.keyMap, undefined);
  assert.equal(byId(nodes, 'plain').props.onKeyDown, undefined);
});

test('keys takes only the supported keys mapped to functions; a disabled editor gets no map', () => {
  reset();
  const page = props => () => prepare(() => h('page', {}, h('input', { value: '', 'aria-label': 'A', ...props })), { env: {} });
  assert.throws(page({ keys: { F1() {} } }), /VIEW_INPUT: keys maps ArrowUp, ArrowDown, Enter, Shift\+Enter, Escape, Home, End, PageUp, PageDown, Backspace, Tab, Shift\+Tab, Mod\+Shift\+<A-Z> or a useKeyCommand chord to functions/);
  for (const key of ['Mod+C', 'Mod+Shift+v', 'Mod+ArrowUp', 'Alt+ArrowLeft', 'Shift+ArrowUp', 'Alt+Enter'])
    assert.throws(page({ keys: { [key]() {} } }), /VIEW_INPUT: keys maps/, key);
  assert.throws(page({ keys: { Enter: true } }), /VIEW_INPUT: keys maps/);
  assert.throws(page({ keys: {} }), /VIEW_INPUT: keys maps/);
  assert.throws(page({ keys() {} }), /VIEW_INPUT: keys maps/);
  const extended = byId(render(() => h('page', {}, h('input', { value: '', 'aria-label': 'A', 'data-testid': 'ext',
    keys: { Backspace() { return false; }, Tab() {}, 'Shift+Tab'() {}, 'Mod+B'() {} } }))), 'ext');
  assert.equal(extended.props.keyMap, 'Backspace Tab Shift+Tab Mod+B');
  const chords = byId(render(() => h('page', {}, h('textarea', { value: '', 'aria-label': 'A', 'data-testid': 'chords',
    keys: { 'Mod+Shift+ArrowUp'() {}, 'Mod+Shift+ArrowDown'() {}, 'Alt+ArrowUp'() {}, 'Alt+ArrowDown'() {}, 'Mod+Shift+V'() {}, 'Mod+Shift+C'() {} } }))), 'chords');
  assert.equal(chords.props.keyMap, 'Mod+Shift+ArrowUp Mod+Shift+ArrowDown Alt+ArrowUp Alt+ArrowDown Mod+Shift+V Mod+Shift+C');
  // A chat composer: Enter sends, Shift+Enter breaks the line, Mod+Enter and a page's Mod+S bind as useKeyCommand's.
  const composer = byId(render(() => h('page', {}, h('textarea', { value: '', 'aria-label': 'A', 'data-testid': 'composer',
    keys: { Enter() {}, 'Shift+Enter'() { return false; }, 'Mod+Enter'() {}, 'Mod+Shift+Enter'() {}, 'Mod+S'() {}, 'Mod+Shift+1'() {} } }))), 'composer');
  assert.equal(composer.props.keyMap, 'Enter Shift+Enter Mod+Enter Mod+Shift+Enter Mod+S Mod+Shift+1');
  const off = byId(render(() => h('page', {}, h('input', { value: '', disabled: true, 'aria-label': 'A', 'data-testid': 'a', keys: { Enter() {} } }))), 'a');
  assert.equal(off.props.keyMap, undefined);
});
