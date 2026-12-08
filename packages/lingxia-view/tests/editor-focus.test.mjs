import { test } from 'node:test';
import assert from 'node:assert/strict';
import { h, prepare, commit, dispatch, reset, useLocal } from '../src/internal.js';
import { decode } from './support/wire.mjs';

const render = view => { const out = decode(prepare(view, { env: {} })); commit(); return out; };
const byId = (nodes, id) => nodes.find(node => node.testId === id);

test('onFocus and onBlur are handlers on an input and a textarea; an editor without them sends neither', () => {
  reset();
  const seen = [];
  const view = () => {
    const a = useLocal(''), b = useLocal('');
    return h('page', {},
      h('input', { bind: a, 'aria-label': 'A', 'data-testid': 'a', onFocus: () => seen.push('a+'), onBlur: () => seen.push('a-') }),
      h('textarea', { bind: b, 'aria-label': 'B', 'data-testid': 'b', onFocus: () => seen.push('b+') }),
      h('input', { value: '', 'aria-label': 'C', 'data-testid': 'c' }));
  };
  const nodes = render(view);
  dispatch(byId(nodes, 'a').props.onFocus);
  dispatch(byId(nodes, 'a').props.onBlur);
  dispatch(byId(nodes, 'b').props.onFocus);
  assert.deepEqual(seen, ['a+', 'a-', 'b+']);
  assert.equal(byId(nodes, 'b').props.onBlur, undefined);
  assert.equal(byId(nodes, 'c').props.onFocus, undefined);
});

test('a disabled editor gets no focus handlers; a value that is not a function is refused', () => {
  reset();
  const off = byId(render(() => h('page', {}, h('input', { value: '', disabled: true, onFocus() {}, 'aria-label': 'A', 'data-testid': 'a' }))), 'a');
  assert.equal(off.props.onFocus, undefined);
  assert.throws(() => prepare(() => h('page', {}, h('input', { value: '', onBlur: true, 'aria-label': 'A' })), { env: {} }), /VIEW_PROP: onBlur takes a function/);
});

test('readOnly travels as a flag only when true, and takes a boolean', () => {
  reset();
  const nodes = render(() => h('page', {},
    h('input', { value: 'kept', readOnly: true, 'aria-label': 'A', 'data-testid': 'a' }),
    h('textarea', { value: 'kept', readOnly: false, 'aria-label': 'B', 'data-testid': 'b' })));
  assert.equal(byId(nodes, 'a').props.readOnly, 1);
  assert.equal(byId(nodes, 'b').props.readOnly, undefined);
  assert.throws(() => prepare(() => h('page', {}, h('input', { value: '', readOnly: 'yes', 'aria-label': 'A' })), { env: {} }), /VIEW_INPUT: readOnly must be boolean/);
});

test('setSelection and replaceRange reach the bound editor as a counted range, after the value', () => {
  reset();
  let cell, changes = [];
  const view = () => {
    cell = useLocal('hello world');
    return h('page', {}, h('textarea', { bind: cell, 'aria-label': 'Body', 'data-testid': 'b', onSelectionChange: ({ timeStamp, ...range }) => changes.push(range) }));
  };
  let body = byId(render(view), 'b');
  assert.equal(body.props.selectionRequest, undefined);
  cell.setSelection(6, 11);
  body = byId(render(view), 'b');
  assert.deepEqual(body.props.selectionRequest, [1, 6, 11]);
  cell.replaceRange(6, 11, 'there');
  body = byId(render(view), 'b');
  assert.equal(body.props.inputValue, 'hello there');
  assert.deepEqual(body.props.selectionRequest, [2, 11, 11, 1], 'the caret after the new text, as one undo step');
  const caret = { x: 10, y: 20, width: 1.5, height: 18 };
  dispatch(body.props.onSelectionChange, JSON.stringify({ start: 2, end: 4, caret, rects: [{ x: 8, y: 20, width: 12, height: 18 }] }));
  assert.deepEqual(changes, [{ start: 2, end: 4, caret, rects: [{ x: 8, y: 20, width: 12, height: 18 }] }]);
});

test('replaceRange marks its value an undo step, with a setSelection after it; set() does not', () => {
  reset();
  let cell;
  const view = () => { cell = useLocal('make bold'); return h('page', {}, h('textarea', { bind: cell, 'aria-label': 'Body', 'data-testid': 'b' })); };
  render(view);
  // Mod+B: the word wrapped, then selected inside its delimiters.
  cell.replaceRange(5, 9, '**bold**');
  cell.setSelection(7, 11);
  let body = byId(render(view), 'b');
  assert.equal(body.props.inputValue, 'make **bold**');
  assert.deepEqual(body.props.selectionRequest, [2, 7, 11, 1]);
  // A later handler's selection alone is no edit.
  cell.setSelection(0, 0);
  assert.deepEqual(byId(render(view), 'b').props.selectionRequest, [3, 0, 0]);
  // A value set in the same handler is a value from elsewhere, before or after the replace.
  cell.set('other');
  cell.replaceRange(0, 0, '>');
  assert.deepEqual(byId(render(view), 'b').props.selectionRequest, [4, 1, 1]);
  cell.replaceRange(0, 1, '');
  cell.set(value => value + '!');
  body = byId(render(view), 'b');
  assert.equal(body.props.inputValue, 'other!');
  assert.deepEqual(body.props.selectionRequest, [5, 0, 0]);
});

test('a selection call checks its offsets against the value and keeps a surrogate pair whole', () => {
  reset();
  let cell;
  render(() => { cell = useLocal('a\u{1f600}b'); return h('page', {}, h('input', { bind: cell, 'aria-label': 'T' })); });
  assert.throws(() => cell.setSelection(2, 1), /VIEW_LOCAL: setSelection takes UTF-16 offsets/);
  assert.throws(() => cell.setSelection(0, 5), /0 <= start <= end <= 4/);
  assert.throws(() => cell.setSelection(2, 2), /split no character/);
  assert.throws(() => cell.replaceRange(0, 1, 7), /text a string/);
  cell.setSelection(1, 3);
});

test('a button and a link hear focus and blur with focusVisible; an editor\'s focus always shows', () => {
  reset();
  const seen = [];
  const say = name => event => seen.push(`${name}${event.focusVisible ? 'v' : 'p'}${typeof event.timeStamp === 'number' ? '' : '?'}`);
  const view = () => {
    const a = useLocal('');
    return h('page', {},
      h('button', { 'data-testid': 'save', onClick() {}, onFocus: say('save+'), onBlur: say('save-') }, 'Save'),
      h('text', {}, h('link', { 'data-testid': 'help', onClick() {}, onFocus: say('help+') }, 'Help')),
      h('button', { 'data-testid': 'off', disabled: true, onFocus() {} }, 'Off'),
      h('textarea', { bind: a, 'aria-label': 'A', 'data-testid': 'a', onFocus: say('a+'), 'aria-controls': 'list', 'aria-activedescendant': 'list-0' }));
  };
  const nodes = render(view);
  dispatch(byId(nodes, 'save').props.onFocus, true, 1);
  dispatch(byId(nodes, 'save').props.onBlur, true, 2);
  dispatch(byId(nodes, 'help').props.onFocus, false, 3);
  dispatch(byId(nodes, 'a').props.onFocus, true, 4);
  // A core that sends no modality reads as a pointer's.
  dispatch(byId(nodes, 'help').props.onFocus);
  assert.deepEqual(seen, ['save+v', 'save-v', 'help+p', 'a+v', 'help+p']);
  assert.equal(byId(nodes, 'off').props.onFocus, undefined, 'a disabled control takes no focus');
  assert.equal(dispatch(byId(nodes, 'save').props.onFocus, 'yes'), false, 'only a boolean modality');
  assert.deepEqual([byId(nodes, 'a').props.ariaControls, byId(nodes, 'a').props.ariaActiveDescendant], ['list', 'list-0']);
  assert.throws(() => prepare(() => h('page', {}, h('button', { onClick() {}, onFocus: 1 }, 'B')), { env: {} }), /VIEW_PROP: onFocus takes a function/);
});

test('replaceRange inside the onInput beside bind is still one undo step; a set() there is not', () => {
  reset();
  let cell, rewrite = false;
  const view = () => {
    cell = useLocal('f');
    return h('page', {}, h('textarea', { bind: cell, 'aria-label': 'Body', 'data-testid': 'b', onChange: value => {
      if (rewrite) cell.set(value.toUpperCase());
      if (value.endsWith('(')) cell.replaceRange(value.length, value.length, ')');
    } }));
  };
  render(view);
  dispatch(byId(render(view), 'b').props.onInput, 'f(');
  let body = byId(render(view), 'b');
  assert.equal(body.props.inputValue, 'f()');
  assert.deepEqual(body.props.selectionRequest, [1, 3, 3, 1], 'the editor already shows the typed text');
  rewrite = true;
  dispatch(body.props.onInput, 'f()g(');
  body = byId(render(view), 'b');
  assert.equal(body.props.inputValue, 'F()G()');
  assert.deepEqual(body.props.selectionRequest, [2, 6, 6], 'the handler set a value from elsewhere');
});
