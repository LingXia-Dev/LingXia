import { test } from 'node:test';
import assert from 'node:assert/strict';
import { h, prepare, commit, dispatch, reset, useLocal, useEditor } from '../src/internal.js';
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

test('setSelection and replaceRange reach the editor as a counted range, after the value', () => {
  reset();
  let editor, changes = [];
  const view = () => {
    const cell = useLocal('hello world');
    editor = useEditor();
    return h('page', {}, h('textarea', { bind: cell, ref: editor, 'aria-label': 'Body', 'data-testid': 'b', onSelectionChange: ({ timeStamp, ...range }) => changes.push(range) }));
  };
  let body = byId(render(view), 'b');
  assert.equal(body.props.selectionRequest, undefined);
  editor.setSelection(6, 11);
  body = byId(render(view), 'b');
  assert.deepEqual(body.props.selectionRequest.slice(1), [6, 11]);
  editor.replaceRange(6, 11, 'there');
  body = byId(render(view), 'b');
  assert.equal(body.props.inputValue, 'hello there');
  assert.deepEqual(body.props.selectionRequest.slice(1), [11, 11, 1], 'the caret after the new text, as one undo step');
  const caret = { x: 10, y: 20, width: 1.5, height: 18 };
  dispatch(body.props.onSelectionChange, JSON.stringify({ start: 2, end: 4, caret, rects: [{ x: 8, y: 20, width: 12, height: 18 }] }));
  assert.deepEqual(changes, [{ start: 2, end: 4, caret, rects: [{ x: 8, y: 20, width: 12, height: 18 }] }]);
});

test('replaceRange marks its value an undo step, with a setSelection after it; set() does not', () => {
  reset();
  let cell, editor;
  const view = () => { cell = useLocal('make bold'); editor = useEditor(); return h('page', {}, h('textarea', { bind: cell, ref: editor, 'aria-label': 'Body', 'data-testid': 'b' })); };
  render(view);
  // Mod+B: the word wrapped, then selected inside its delimiters.
  editor.replaceRange(5, 9, '**bold**');
  editor.setSelection(7, 11);
  let body = byId(render(view), 'b');
  assert.equal(body.props.inputValue, 'make **bold**');
  assert.deepEqual(body.props.selectionRequest.slice(1), [7, 11, 1]);
  // A later handler's selection alone is no edit.
  editor.setSelection(0, 0);
  assert.deepEqual(byId(render(view), 'b').props.selectionRequest.slice(1), [0, 0]);
  // A value set in the same handler is a value from elsewhere, before or after the replace.
  cell.set('other');
  editor.replaceRange(0, 0, '>');
  assert.deepEqual(byId(render(view), 'b').props.selectionRequest.slice(1), [1, 1]);
  editor.replaceRange(0, 1, '');
  cell.set(value => value + '!');
  body = byId(render(view), 'b');
  assert.equal(body.props.inputValue, 'other!');
  assert.deepEqual(body.props.selectionRequest.slice(1), [0, 0]);
});

test('the commands work alike on value with onChange and on defaultValue', () => {
  reset();
  let editor, draft, plain;
  const sent = [];
  const view = () => {
    draft = useLocal('ab'); editor = useEditor(); plain = useEditor();
    return h('page', {},
      h('input', { value: draft.value, onChange: value => { sent.push(value); draft.set(value); }, ref: editor, 'aria-label': 'Controlled', 'data-testid': 'c' }),
      h('textarea', { defaultValue: 'xy', ref: plain, 'aria-label': 'Default', 'data-testid': 'd' }));
  };
  render(view);
  editor.replaceRange(1, 1, '--');
  editor.replaceRange(0, 0, '>');
  assert.deepEqual(sent, ['a--b', '>a--b'], 'through onChange, each after the last');
  let nodes = render(view);
  assert.equal(byId(nodes, 'c').props.inputValue, '>a--b');
  assert.deepEqual(byId(nodes, 'c').props.selectionRequest.slice(1), [1, 1, 1], 'the caret once the value is back');
  plain.replaceRange(2, 2, 'z');
  plain.setSelection(0, 3);
  nodes = render(view);
  assert.equal(byId(nodes, 'd').props.inputValue, 'xyz');
  assert.deepEqual(byId(nodes, 'd').props.selectionRequest.slice(1), [0, 3, 1]);
});

test('a command checks its offsets against the text and keeps a surrogate pair whole; on no editor it does nothing', () => {
  reset();
  let editor, shown = true;
  const warnings = [];
  globalThis.__lingxiaWarn = message => warnings.push(message);
  try {
    const view = () => { const cell = useLocal('a\u{1f600}b'); editor = useEditor(); return h('page', {}, shown ? h('input', { bind: cell, ref: editor, 'aria-label': 'T' }) : null); };
    render(view);
    assert.throws(() => editor.setSelection(2, 1), /VIEW_INPUT: setSelection takes UTF-16 offsets/);
    assert.throws(() => editor.setSelection(0, 5), /0 <= start <= end <= 4/);
    assert.throws(() => editor.setSelection(2, 2), /split no character/);
    assert.throws(() => editor.replaceRange(0, 1, 7), /text a string/);
    editor.setSelection(1, 3);
    shown = false;
    render(view);
    editor.replaceRange(0, 0, 'x');
    editor.setSelection(0, 0);
    assert.deepEqual(warnings, ['VIEW_REF: replaceRange() on the useEditor handle "~1" did nothing: its element is not on the page'], 'once');
  } finally { delete globalThis.__lingxiaWarn; }
});

test('setSelection past a controlled text goes with the longer value the same handler sets', () => {
  reset();
  let editor, text;
  const view = () => {
    text = useLocal(''); editor = useEditor();
    return h('page', {}, h('input', { value: text.value, onChange: text.set, ref: editor, 'aria-label': 'T', 'data-testid': 't' }));
  };
  render(view);
  text.set('abc');
  editor.setSelection(3, 3);
  assert.deepEqual(byId(render(view), 't').props.selectionRequest.slice(1), [3, 3]);
  assert.throws(() => editor.setSelection(5, 4), /VIEW_INPUT: setSelection takes UTF-16 offsets/);
  editor.setSelection(9, 9);
  assert.throws(() => render(view), /0 <= start <= end <= 3/, 'no longer value came');
});

test('setSelection on an editor the same handler brings on takes the range when it comes; one that never comes lapses', () => {
  reset();
  let editor, open, mounts = true;
  const warnings = [];
  globalThis.__lingxiaWarn = message => warnings.push(message);
  try {
    const view = () => {
      const cell = useLocal('hello'); open = useLocal(false); editor = useEditor();
      return h('page', {}, open.value && mounts ? h('input', { bind: cell, ref: editor, 'aria-label': 'T', 'data-testid': 't' }) : null);
    };
    render(view);
    open.set(true);
    editor.setSelection(2, 4);
    assert.deepEqual(byId(render(view), 't').props.selectionRequest.slice(1), [2, 4]);
    open.set(false);
    render(view);
    open.set(true);
    editor.setSelection(0, 9);
    assert.throws(() => render(view), /VIEW_INPUT: setSelection takes UTF-16 offsets 0 <= start <= end <= 5/, 'checked against the text it lands on');
    reset();
    render(view);
    mounts = false;
    editor.setSelection(1, 1);
    render(view);
    assert.deepEqual(warnings, ['VIEW_REF: setSelection() on the useEditor handle "~2" did nothing: its element is not on the page']);
  } finally { delete globalThis.__lingxiaWarn; }
});

test('a useEditor handle attaches to an <input> or <textarea> only', () => {
  reset();
  assert.throws(() => prepare(() => h('page', {}, h('view', { ref: useEditor() })), { env: {} }), /VIEW_REF: a useEditor handle attaches to an <input> or <textarea>; a <view> takes useElement\(\)/);
  assert.throws(() => prepare(() => { const editor = useEditor(); return h('page', {}, h('input', { value: '', ref: editor, 'aria-label': 'A' }), h('input', { value: '', ref: editor, 'aria-label': 'B' })); }, { env: {} }), /VIEW_REF: a useEditor handle attaches to one element/);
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
  let cell, editor, rewrite = false;
  const view = () => {
    cell = useLocal('f');
    editor = useEditor();
    return h('page', {}, h('textarea', { bind: cell, ref: editor, 'aria-label': 'Body', 'data-testid': 'b', onChange: value => {
      if (rewrite) cell.set(value.toUpperCase());
      if (value.endsWith('(')) editor.replaceRange(value.length, value.length, ')');
    } }));
  };
  render(view);
  dispatch(byId(render(view), 'b').props.onInput, 'f(');
  let body = byId(render(view), 'b');
  assert.equal(body.props.inputValue, 'f()');
  assert.deepEqual(body.props.selectionRequest.slice(1), [3, 3, 1], 'the editor already shows the typed text');
  rewrite = true;
  dispatch(body.props.onInput, 'f()g(');
  body = byId(render(view), 'b');
  assert.equal(body.props.inputValue, 'F()G()');
  assert.deepEqual(body.props.selectionRequest.slice(1), [6, 6], 'the handler set a value from elsewhere');
});

test('a selection follows each input since its last request, including both edges of a range', () => {
  reset();
  const view = () => {
    const v = useLocal(''), e = useEditor();
    return h('page', {}, h('textarea', { bind: v, ref: e, 'aria-label': 'Body', 'data-testid': 'b', onChange(t) {
      if (t === 'abc') e.setSelection(0, 0);
      if (t === 'abcd') e.setSelection(1, 3);
    } }));
  };
  const input = byId(render(view), 'b').props.onInput;
  for (const value of ['abc', 'abcd', 'a😀bcd', 'a😀bc!d']) dispatch(input, value);
  assert.deepEqual(byId(render(view), 'b').props.selectionRequest.slice(1), [3, 5]);
});

test('selection requests are numbered page-wide, so a mounting editor can tell a new one from an old one', () => {
  let a, b;
  const view = () => { a = useEditor(); b = useEditor(); return h('page', {}, h('input', { defaultValue: 'one', ref: a, 'aria-label': 'A', 'data-testid': 'a' }), h('input', { defaultValue: 'two', ref: b, 'aria-label': 'B', 'data-testid': 'b' })); };
  render(view);
  a.setSelection(1, 1);
  b.setSelection(2, 2);
  const nodes = render(view);
  assert.ok(byId(nodes, 'b').props.selectionRequest[0] > byId(nodes, 'a').props.selectionRequest[0]);
});

test('controlled replaceRange during composition reports the replacement with the initiating event time', () => {
  reset();
  const changes = [];
  const view = () => {
    const editor = useEditor();
    const text = useLocal('');
    return h('page', {},
      h('textarea', { 'data-testid': 'note', ref: editor, value: text.value, onChange(value, event) {
        text.set(value);
        changes.push([value, event.composing, event.timeStamp]);
      } }),
      h('button', { 'data-testid': 'replace', onClick: () => editor.replaceRange(0, 2, '你') }, 'Replace'));
  };
  dispatch(byId(render(view), 'note').props.onInput, 'ni', 1, { composing: true });
  dispatch(byId(render(view), 'replace').props.onClick, undefined, 2);
  assert.equal(byId(render(view), 'note').props.inputValue, '你');
  assert.deepEqual(changes, [['ni', true, 1], ['你', false, 2]]);
});
