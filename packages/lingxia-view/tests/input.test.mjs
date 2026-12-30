import { test } from 'node:test';
import assert from 'node:assert/strict';
import { h, describe, prepare, discard, dispatch, useLocal, useEditor, reset } from '../src/internal.js';
import { decode, rendered } from './support/wire.mjs';
import { compileUtilities } from '../compiler/tailwind.mjs';
import { configureClasses } from '../src/style/classes.js';

test('editor labels are distinct from values and placeholder hints', () => {
  for (const [tag, kind] of [['input', {}], ['textarea', {}], ['input', { type: 'search' }]]) {
    const { props } = rendered(() => h(tag, { ...kind, value: 'Ada', placeholder: 'Your name', 'aria-label': 'Name' }));
    assert.deepEqual([props.ariaLabel, props.inputValue, props.placeholder], ['Name', 'Ada', 'Your name']);
    assert.equal(rendered(() => h(tag, { ...kind, 'aria-label': '  ' })).props.ariaLabel, undefined);
    assert.throws(() => describe(() => h(tag, { ...kind, 'aria-label': 7 }), {}), /VIEW_INPUT/);
  }
});

test('an unbound editor sends no value, so it keeps what is typed; a bound one sends its value, empty included', () => {
  reset();
  for (const [tag, kind] of [['input', {}], ['textarea', {}], ['input', { type: 'search' }]]) {
    assert.equal(Object.hasOwn(rendered(() => h(tag, { ...kind })).props, 'inputValue'), false, `${tag} unbound`);
    assert.equal(rendered(() => h(tag, { ...kind, value: '' })).props.inputValue, '', `${tag} value=""`);
    assert.equal(rendered(() => h(tag, { ...kind, bind: useLocal('') })).props.inputValue, '', `${tag} bound`);
  }
});

test('every input and textarea passes a frozen, time-stamped composition event', () => {
  for (const tag of ['input', 'textarea']) for (const binding of ['bind', 'value', 'defaultValue']) {
    reset();
    const changes = [];
    const field = () => {
      const text = useLocal('');
      return h(tag, { [binding]: binding === 'bind' ? text : text.value, onChange(value, event) {
        assert.ok(Object.isFrozen(event));
        changes.push([value, event]);
        if (binding === 'bind') assert.equal(text.value, value);
      } });
    };
    dispatch(rendered(field).props.onInput, 'ni', 123, { composing: true });
    dispatch(rendered(field).props.onInput, '你', 124);
    assert.deepEqual(changes, [['ni', { composing: true, timeStamp: 123 }], ['你', { composing: false, timeStamp: 124 }]]);
  }
  for (const [type, value] of [['number', '2'], ['date', '2026-12-01'], ['time', '09:30']]) {
    reset();
    const changes = [];
    const node = rendered(() => h('input', { type, onChange: (...args) => changes.push(args) }));
    dispatch(node.props.onInput, value, 125);
    assert.deepEqual(changes, [[value, { composing: false, timeStamp: 125 }]], type);
  }
  for (const [tag, props, handle, value] of [
    ['select', { options: [{ label: 'A', value: 'a' }] }, 'onSelect', 'a'],
    ['switch', {}, 'onCheckedChange', true], ['checkbox', {}, 'onCheckedChange', true],
    ['slider', {}, 'onSliderChange', 2],
  ]) {
    reset();
    const changes = [];
    const node = rendered(() => h(tag, { ...props, 'aria-label': 'A', onChange: (...args) => changes.push(args) }));
    dispatch(node.props[handle], value, 123, { composing: true });
    assert.deepEqual(changes, [[value]], tag);
  }
});

test('a cell setter takes the text directly through every composition update', () => {
  reset();
  const field = () => {
    const text = useLocal('');
    return h('input', { value: text.value, onChange: text.set });
  };
  dispatch(rendered(field).props.onInput, 'ni', 1, { composing: true });
  assert.equal(rendered(field).props.inputValue, 'ni');
  dispatch(rendered(field).props.onInput, '你');
  assert.equal(rendered(field).props.inputValue, '你');
});

test('local string bindings receive only valid text events', () => {
  reset();
  const render = () => { const draft = useLocal(''); return h('view', {}, h('input', { bind: draft }), h('text', {}, draft.value)); };
  const handle = rendered(render).children[0].props.onInput;
  assert.equal(dispatch(handle), false);
  assert.equal(dispatch(handle, 42), false);
  assert.equal(dispatch(handle, '你好😀\n"quoted"'), true);
  const [input, text] = rendered(render).children;
  assert.equal(input.props.inputValue, '你好😀\n"quoted"');
  assert.equal(text.text, '你好😀\n"quoted"');
  assert.equal(dispatch(handle, 'stale'), false);
});

test('beside bind, onChange hears each change after the cell took it, and may rewrite the cell', () => {
  reset(); const heard = [];
  const render = () => {
    const draft = useLocal('');
    return h('textarea', { bind: draft, onChange: value => { heard.push([value, draft.value]); if (value.startsWith('# ')) draft.set(value.slice(2)); } });
  };
  assert.equal(dispatch(rendered(render).props.onInput, 'Hi'), true);
  assert.deepEqual(heard, [['Hi', 'Hi']]);
  assert.equal(dispatch(rendered(render).props.onInput, '# Title'), '=Title', 'the host shows the rewritten text');
  assert.equal(rendered(render).props.inputValue, 'Title');
  assert.throws(() => describe(() => h('input', { bind: useLocal(''), onChange: 'x' }), {}), /VIEW_INPUT/);
  assert.throws(() => describe(() => h('input', { value: '', onInput() {} }), {}), /VIEW_PROP: onInput is not a property of <input>/);
});

test('a bound editor hears what onChange left in the cell, letter by letter in one turn', () => {
  reset();
  const render = () => { const code = useLocal('1'); return h('input', { bind: code, onChange: text => { if (/\D/.test(text)) code.set('1'); else if (!text) code.set(''); } }); };
  const handle = rendered(render).props.onInput;
  assert.equal(dispatch(handle, '1a'), '=1');
  assert.equal(dispatch(handle, '12'), true, 'taken as typed');
  assert.equal(dispatch(handle, '12b'), '=1');
  assert.equal(dispatch(handle, ''), true, 'set to the very text typed');
  reset();
  const clear = () => { const code = useLocal(''); return h('textarea', { bind: code, onChange: () => code.set('') }); };
  assert.equal(dispatch(rendered(clear).props.onInput, 'a'), '=', 'an empty cell is an answer too');
});

test('an editor with a value, a picker and a page edit are not answered with the cell', () => {
  reset();
  const value = () => { const text = useLocal(''); return h('input', { value: text.value, onChange: () => 'returned' }); };
  assert.equal(dispatch(rendered(value).props.onInput, 'a'), true);
  reset();
  const start = () => h('input', { defaultValue: '', onChange: () => 'returned' });
  assert.equal(dispatch(rendered(start).props.onInput, 'a'), true);
  reset();
  const page = () => {
    const text = useLocal(''), editor = useEditor();
    return h('textarea', { bind: text, ref: editor, onChange: typed => { if (typed.endsWith(':)')) editor.replaceRange(typed.length - 2, typed.length, '\u{1f642}'); } });
  };
  assert.equal(dispatch(rendered(page).props.onInput, 'a:)'), true, 'replaceRange arrives as an edit of its own');
  assert.equal(rendered(page).props.inputValue, 'a\u{1f642}');
});

test('input callbacks survive discarded candidates and disabled inputs register none', () => {
  reset(); let received = '';
  const render = () => h('textarea', { value: 'a', onSubmit: ({ value }) => received = value });
  const old = rendered(render).props.onSubmit;
  const pending = decode(prepare(render, {}))[0].props.onSubmit; discard();
  assert.equal(dispatch(pending, 'bad'), false); assert.equal(dispatch(old, 'ok'), true); assert.equal(received, 'ok');
  const disabled = rendered(() => h('input', { disabled: true, onChange() {}, onSubmit() {} }));
  assert.equal(disabled.props.onInput, undefined); assert.equal(disabled.props.onSubmit, undefined);
  assert.equal(disabled.props.enabled, 0);
});

test('input descriptions validate text, bindings, children and props', () => {
  for (const props of [{ value: null }, { value: 1 }, { value: '中'.repeat(22000) }, { value: '\uD800' }, { placeholder: false }, { type: 'url' },
    { autoFocus: 1 }, { inputMode: 'url' }, { inputMode: 'search' }, { type: 'number', inputMode: 'tel' }, { onChange: 1 }, { bind: { value: 'x', set() {} } }])
    assert.throws(() => describe(() => h('input', props), {}), /VIEW_INPUT/);
  assert.throws(() => describe(() => h('textarea', {}, 'child'), {}), /VIEW_PROP: runs on <textarea> describe its value/);
  assert.throws(() => describe(() => h('input', { onClick() {} }), {}), /VIEW_PROP/);
  assert.throws(() => describe(() => h('input', { bind: useLocal(42) }), {}), /VIEW_INPUT/);
  assert.throws(() => describe(() => h('input', { bind: useLocal(''), value: 'x' }), {}), /VIEW_INPUT/);
});

test('text event validation rejects oversized and malformed UTF-16 payloads', () => {
  reset(); let count = 0;
  const handle = rendered(() => h('input', { onChange() { count++; } })).props.onInput;
  assert.equal(dispatch(handle, '中'.repeat(22000)), false);
  assert.equal(dispatch(handle, '\uDFFF'), false);
  assert.equal(count, 0);
  assert.equal(dispatch(handle, 'valid'), true); assert.equal(count, 1);
});

test('bind rejects cells removed from the current candidate', () => {
  reset(); let saved;
  describe(() => { saved = useLocal('old'); return h('text', {}, saved.value); }, {});
  describe(() => h('text', {}, 'removed'), {});
  assert.throws(() => describe(() => h('input', { bind: saved }), {}), /VIEW_INPUT/);
});

test('ASCII fast validation preserves the exact UTF-8 byte limit', () => {
  reset(); let received = '';
  const handle = rendered(() => h('input', { onChange: value => received = value })).props.onInput;
  assert.equal(dispatch(handle, 'x'.repeat(65536)), true); assert.equal(received.length, 65536);
  assert.equal(dispatch(handle, 'x'.repeat(65537)), false); assert.equal(received.length, 65536);
});

test('search binds committed text and submits through a search keyboard', () => {
  reset(); let submitted = '';
  const render = () => h('input', { type: 'search', bind: useLocal(''), onSubmit: ({ value }) => submitted = value });
  const first = rendered(render);
  assert.equal(first.tag, 'input'); assert.equal(first.props.keyboard, 'search');
  assert.equal(dispatch(first.props.onInput, 'coffee'), true);
  const next = rendered(render); assert.equal(next.props.inputValue, 'coffee');
  assert.equal(dispatch(next.props.onSubmit, 'coffee'), true); assert.equal(submitted, 'coffee');
  assert.throws(() => describe(() => h('search', {}), {}), /VIEW_TAG/);
  assert.throws(() => describe(() => h('input', { type: 'search', inputMode: 'text' }), {}), /picks its own keyboard/);
  assert.throws(() => describe(() => h('input', { type: 'search' }, 'child'), {}), /VIEW_PROP: runs on <input> describe its value/);
  const disabled = rendered(() => h('input', { type: 'search', disabled: true, onChange() {}, onSubmit() {} }));
  assert.equal(disabled.props.onInput, undefined); assert.equal(disabled.props.onSubmit, undefined);
});

test('auto height is explicit, while unsupported auto dimensions are rejected', () => {
  reset();
  assert.equal(rendered(() => h('textarea', { style: { height: 'auto' } })).props.heightAuto, 1);
  assert.throws(() => describe(() => h('textarea', { style: { maxHeight: 'auto' } }), {}), /VIEW_STYLE_VALUE/);
});

test('type and inputMode pick the keyboard; password is secure', () => {
  const kind = props => rendered(() => h('input', { value: '', ...props })).props;
  assert.deepEqual([kind({ type: 'password' }).secure, kind({ type: 'password' }).keyboard], [1, 'text']);
  assert.equal(kind({ type: 'tel' }).keyboard, 'phone');
  assert.equal(kind({ type: 'password', inputMode: 'numeric' }).keyboard, 'number');
  assert.equal(kind({ inputMode: 'decimal' }).keyboard, 'decimal');
  assert.deepEqual([kind({ type: 'number' }).keyboard, kind({ type: 'number', inputMode: 'numeric' }).keyboard], ['decimal', 'number']);
  // A decimal keyboard is still a number field: its range is checked as numbers.
  const decimal = kind({ type: 'number', inputMode: 'decimal', min: 0, max: 9.5, step: 0.5 });
  assert.deepEqual([decimal.keyboard, decimal.inputMax, decimal.inputStep], ['decimal', 9.5, 0.5]);
  assert.throws(() => describe(() => h('input', { value: '', type: 'number', inputMode: 'decimal', min: '1' }), {}), /VIEW_INPUT: min must be a number/);
  assert.equal(kind({}).secure, undefined);
  assert.equal(rendered(() => h('textarea', { inputMode: 'email' })).props.keyboard, 'email');
  assert.throws(() => describe(() => h('textarea', { type: 'email' }), {}), /VIEW_PROP/);
  for (const prop of ['secure', 'keyboard', 'submitOnEnter'])
    assert.throws(() => describe(() => h('textarea', { [prop]: true }), {}), /VIEW_PROP/);
});

test('a textarea whose Return key names an action submits on Return', () => {
  reset(); let sent;
  const textarea = rendered(() => h('textarea', { enterKeyHint: 'send', onSubmit: ({ value }) => sent = value }));
  assert.equal(textarea.props.submitOnEnter, 1);
  assert.equal(dispatch(textarea.props.onSubmit, 'message'), true);
  assert.equal(sent, 'message');
  for (const enterKeyHint of [undefined, 'enter', 'next']) assert.equal(rendered(() => h('textarea', { enterKeyHint })).props.submitOnEnter, undefined);
  assert.equal(rendered(() => h('input', { enterKeyHint: 'send' })).props.submitOnEnter, undefined);
});

test('focus styles lower to paint deltas on editors and are rejected elsewhere', async () => {
  const { configureClasses } = await import('../src/internal.js');
  configureClasses([
    { name: 'focus:bg-surface', when: { state: 'focus' }, style: { backgroundColor: 'surface' } },
    { name: 'focus:p-4', when: { state: 'focus' }, style: { paddingTop: 16 } },
  ]);
  assert.deepEqual(rendered(() => h('input', { className: 'focus:bg-surface' })).props.stateStyles.focus, { background: 'surface' });
  assert.throws(() => describe(() => h('view', { className: 'focus:bg-surface' }), {}), /VIEW_STYLE: focus: requires an editor/);
  assert.throws(() => describe(() => h('input', { className: 'focus:p-4' }), {}), /VIEW_STYLE: focus: supports paint properties only/);
  configureClasses([]);
});

test('editor attributes are validated, normalized and wired for the platform input connection', () => {
  const props = rendered(() => h('input', { value: '', maxLength: 6, autoComplete: 'one-time-code', enterKeyHint: 'go', autoCapitalize: 'off', spellCheck: false })).props;
  assert.deepEqual([props.maxLength, props.autoComplete, props.enterKeyHint, props.autoCapitalize, props.spellCheck], [6, 'one-time-code', 'go', 'none', 0]);
  const number = rendered(() => h('input', { value: '', type: 'number', min: 0, max: 9.5, step: 0.5 })).props;
  assert.deepEqual([number.inputMin, number.inputMax, number.inputStep], [0, 9.5, 0.5]);
  const date = rendered(() => h('input', { value: '', type: 'date', min: '2024-01-01' })).props;
  assert.deepEqual([date.keyboard, date.inputMin], ['date', '2024-01-01']);
  for (const [tag, props, message] of [
    ['input', { maxLength: 0 }, /maxLength/], ['input', { autoComplete: 'password' }, /autoComplete must be one of/],
    ['input', { min: 1 }, /need type="number", "date" or "time"/], ['input', { inputMode: 'numeric', min: 1 }, /need type/],
    ['input', { type: 'number', min: 5, max: 1 }, /min exceeds max/], ['input', { type: 'date', min: '01/02/2024' }, /ISO form/],
    ['input', { type: 'date', step: 1 }, /step is a positive number/], ['input', { type: 'url' }, /type "url"/],
    ['input', { type: 'search', spellCheck: 'no' }, /spellCheck/]])
    assert.throws(() => describe(() => h(tag, { value: '', ...props }), {}), message);
});

test('disabled editors and selects read as disabled without authoring', async () => {
  configureClasses(await compileUtilities(new Set(['bg-surface', 'border', 'border-line-strong'])));
  const props = make => rendered(make).props;
  const plain = props(() => h('input', { disabled: true, className: 'bg-surface border border-line-strong' }));
  assert.deepEqual([plain.color, plain.background, plain.borderColor, plain.enabled], ['text-muted', 'surface-sunken', 'line', 0]);
  const select = props(() => h('select', { disabled: true, 'aria-label': 'Plan', options: [{ value: 'a', label: 'A' }] }));
  assert.equal(select.background, 'surface-sunken');
  assert.equal(props(() => h('input', { disabled: true, style: { backgroundColor: 'canvas' } })).background, 'canvas');
  assert.equal(props(() => h('input', { className: 'bg-surface' })).background, 'surface');
});

test('a select takes focus: classes like the editors it sits beside', async () => {
  configureClasses(await compileUtilities(new Set(['border', 'border-line-strong', 'focus:border-focus'])));
  const props = rendered(() => h('select', { 'aria-label': 'Plan', options: [{ value: 'a', label: 'A' }], className: 'border border-line-strong focus:border-focus' })).props;
  assert.deepEqual(props.stateStyles.focus, { borderColor: 'focus' });
});

test('interleaved composition updates preserve each bound field across renders', () => {
  reset();
  const commits = [];
  const form = () => {
    const field = (name, text) => h('input', {
      bind: text,
      onChange(value, event) {
        if (!event.composing) commits.push([name, value]);
      },
    });
    return h('view', {}, field('first', useLocal('')), field('second', useLocal('')));
  };
  const fields = () => rendered(form).children.map(node => node.props);
  dispatch(fields()[0].onInput, 'ni', 1, { composing: true });
  assert.deepEqual(fields().map(field => field.inputValue), ['ni', '']);
  dispatch(fields()[1].onInput, 'hao', 2, { composing: true });
  assert.deepEqual(fields().map(field => field.inputValue), ['ni', 'hao']);
  assert.deepEqual(commits, []);
  dispatch(fields()[0].onInput, '你', 3);
  assert.deepEqual(fields().map(field => field.inputValue), ['你', 'hao']);
  dispatch(fields()[1].onInput, '好', 4);
  dispatch(fields()[0].onInput, '', 5);
  assert.deepEqual(commits, [['first', '你'], ['second', '好'], ['first', '']]);
  assert.deepEqual(fields().map(field => field.inputValue), ['', '好']);
});
