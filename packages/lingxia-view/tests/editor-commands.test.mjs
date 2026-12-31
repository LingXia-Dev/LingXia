import { test } from 'node:test';
import assert from 'node:assert/strict';
import { mkdtemp, writeFile, rm } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { h, prepare, commit, dispatch, reset, setLoudFailures, takeActionErrors, useLocal } from '../src/internal.js';
import { audit } from '../compiler/index.mjs';
import { render as renderPage } from '@lingxia/view/testing/wire';
import { decode } from './support/wire.mjs';

const render = view => { const out = decode(prepare(view, { env: {} })); commit(); return out; };
const field = nodes => nodes.find(node => node.testId === 'f');
const asked = (start, end = start) => JSON.stringify({ selection: [start, end] });
const editor = props => h('textarea', { value: 'abc', 'aria-label': 'A', 'data-testid': 'f', ...props });
const none = () => {};

async function withPage(source, run) {
  const root = await mkdtemp(join(tmpdir(), 'lingxia-view-commands-'));
  try {
    await writeFile(join(root, 'lxapp.json'), '{}');
    await writeFile(join(root, 'page.tsx'), source);
    await run(await renderPage(join(root, 'page.tsx')));
  } finally { await rm(root, { recursive: true, force: true }); }
}

test('undo and redo reach their handlers with the selection, and the page test hears what they prevented', () => withPage(`import { useLocal } from '@lingxia/view';
export function render() {
  const text = useLocal('two'), steps = useLocal(['one']), at = useLocal('');
  return <view>
    <textarea data-testid="f" bind={text} aria-label="A" canUndo={steps.value.length > 0}
      onUndo={event => { event.preventDefault(); at.set(event.selection.start + '-' + event.selection.end); const last = steps.value.at(-1); if (last) { text.set(last); steps.set([]); } }}
      onRedo={() => {}} />
    <text data-testid="at">{at.value}</text>
  </view>;
}
`, screen => {
  const f = () => screen.getByTestId('f');
  assert.equal(f().props.canUndo, 1);
  assert.deepEqual(screen.undo(f(), { selection: { start: 1, end: 2 } }), { prevented: true });
  assert.equal(f().props.inputValue, 'one');
  assert.equal(f().props.canUndo, 0, 'the menus follow the page');
  const at = screen.getByTestId('at');
  assert.equal(at.children[0]?.text ?? at.text, '1-2');
  assert.deepEqual(screen.redo(f()), { prevented: false });
}));

test('a handler that throws leaves nothing for the field to undo', () => {
  reset();
  setLoudFailures(false);
  try {
    const f = field(render(() => h('page', {}, editor({ onUndo() { throw new Error('half done'); }, onRedo: none }))));
    assert.equal(dispatch(f.props.onUndo, asked(0)), 'prevented');
    assert.equal(takeActionErrors().length, 1);
    assert.equal(dispatch(f.props.onRedo, asked(0)), true);
  } finally { setLoudFailures(true); }
});

test('an async handler that fails comes too late to stop the field, unless it prevented first', async () => {
  reset();
  setLoudFailures(false);
  try {
    const f = field(render(() => h('page', {}, editor({
      async onUndo() { throw new Error('late'); },
      async onRedo(event) { event.preventDefault(); throw new Error('late'); },
    }))));
    assert.equal(dispatch(f.props.onUndo, asked(0)), true);
    assert.equal(dispatch(f.props.onRedo, asked(0)), 'prevented');
    await new Promise(setImmediate);
    assert.equal(takeActionErrors().length, 2);
  } finally { setLoudFailures(true); }
});

test('a handler that changes the page and lets the field undo as well is warned of', () => {
  reset();
  const warned = [];
  globalThis.__lingxiaWarn = message => warned.push(message);
  try {
    const page = () => {
      const steps = useLocal(3);
      return h('page', {}, editor({ onUndo: () => steps.set(steps.value - 1), onRedo(event) { event.preventDefault(); steps.set(9); } }));
    };
    const f = field(render(page));
    dispatch(f.props.onRedo, asked(0));
    assert.deepEqual(warned, []);
    dispatch(f.props.onUndo, asked(0));
    assert.deepEqual(warned, ['VIEW_INPUT: onUndo changed the page and the field undoes as well; call event.preventDefault()']);
  } finally { delete globalThis.__lingxiaWarn; }
});

test('a page test plays copy and cut as the field does, with what the handler leaves to it', () => withPage(`import { copy, useLocal } from '@lingxia/view';
export function render() {
  const text = useLocal('abcd'), mode = useLocal('');
  const heard = event => {
    if (mode.value.includes('prevent')) event.preventDefault();
    if (mode.value.includes('copy')) copy({ text: 'mine', html: '<b>mine</b>' });
    if (mode.value.includes('empty')) copy('').catch(() => {});
    if (mode.value.includes('rewrite')) text.set('xyz!');
  };
  return <view>
    <textarea data-testid="f" bind={text} aria-label="A" onCopy={heard} onCut={heard} />
    <textarea data-testid="own" bind={text} aria-label="B" />
    <input data-testid="mode" bind={mode} aria-label="Mode" />
    <input data-testid="pin" type="password" value="1234" aria-label="PIN" onCopy={heard} />
  </view>;
}
`, screen => {
  const at = { selection: { start: 1, end: 3 } };
  const cases = [['', { text: 'bc' }, 'ad'], ['copy', { text: 'mine', html: '<b>mine</b>' }, 'ad'],
    ['prevent copy', { text: 'mine', html: '<b>mine</b>' }, 'abcd'], ['prevent', null, 'abcd'], ['empty', null, 'abcd']];
  for (const [mode, clipboard, left] of cases) {
    screen.type(screen.getByTestId('f'), 'abcd');
    screen.type(screen.getByTestId('mode'), mode);
    const before = screen.clipboard.length, prevented = mode.includes('prevent');
    assert.deepEqual(screen.copy(screen.getByTestId('f'), at), { prevented }, mode);
    assert.equal(screen.getByTestId('f').props.inputValue, 'abcd');
    assert.deepEqual(screen.cut(screen.getByTestId('f'), at), { prevented }, mode);
    assert.equal(screen.getByTestId('f').props.inputValue, left, mode);
    assert.deepEqual(screen.clipboard.slice(before), clipboard ? [clipboard, clipboard] : [], mode);
  }
  screen.type(screen.getByTestId('f'), 'abcd');
  screen.type(screen.getByTestId('mode'), 'rewrite');
  screen.cut(screen.getByTestId('f'), at);
  assert.equal(screen.getByTestId('f').props.inputValue, 'xyz!', 'only what was copied goes');
  screen.type(screen.getByTestId('own'), 'xyz');
  screen.cut(screen.getByTestId('own'), at);
  assert.deepEqual(screen.clipboard.at(-1), { text: 'yz' });
  assert.equal(screen.getByTestId('own').props.inputValue, 'x');
  assert.throws(() => screen.copy(screen.getByTestId('pin'), at), /password field/);
}));

test('a page test plays select all: the page may take it, else the whole text is selected', () => withPage(`import { useLocal } from '@lingxia/view';
export function render() {
  const text = useLocal('abcd'), take = useLocal(false), seen = useLocal('');
  return <view>
    <input data-testid="f" bind={text} aria-label="A" onSelectAll={event => { if (take.value) event.preventDefault(); }}
      onSelectionChange={({ start, end }) => seen.set(start + '-' + end)} />
    <switch data-testid="take" bind={take} aria-label="Take" />
    <text data-testid="seen">{seen.value}</text>
  </view>;
}
`, screen => {
  const f = () => screen.getByTestId('f');
  screen.selectText(f(), 1);
  screen.toggle(screen.getByTestId('take'));
  assert.deepEqual(screen.selectAll(f()), { prevented: true });
  assert.equal(screen.getByTestId('seen').text, '1-1');
  screen.toggle(screen.getByTestId('take'));
  assert.deepEqual(screen.selectAll(f()), { prevented: false });
  assert.equal(screen.getByTestId('seen').text, '0-4');
  screen.cut(f());
  assert.equal(f().props.inputValue, '', 'what comes next acts on the whole text');
}));

test('a page test finds a field again by its key and its place in the code', () => withPage(`import { useLocal } from '@lingxia/view';
export function render() {
  const text = useLocal('a'), noticed = useLocal(false), rows = useLocal(['x', 'y']);
  return <view>
    {noticed.value && <text>Attachment</text>}
    <textarea data-testid="f" bind={text} aria-label="A" onPaste={() => noticed.set(true)} />
    {rows.value.map(name => <Row key={name} name={name} />)}
    <button data-testid="first" aria-label="First" onClick={() => rows.set(['w', 'x', 'y'])} />
  </view>;
}
function Row({ name }) {
  const text = useLocal('ab');
  return <input data-testid={name} bind={text} aria-label={name} onSelectionChange={() => {}} />;
}
`, screen => {
  screen.paste(screen.getByTestId('f'), { text: 'b' });
  assert.equal(screen.getByTestId('f').props.inputValue, 'ab', 'the notice above took nothing from it');
  screen.selectText(screen.getByTestId('y'), 1);
  screen.press(screen.getByTestId('first'));
  screen.paste(screen.getByTestId('y'), { text: '!' });
  assert.equal(screen.getByTestId('y').props.inputValue, 'a!b', 'the caret is the row\'s own');
}));

test('a page test plays an undo while an input method composes', () => withPage(`import { useLocal } from '@lingxia/view';
export function render() {
  const text = useLocal('Meet '), log = useLocal('');
  return <view>
    <textarea data-testid="f" value={text.value} aria-label="A"
      onChange={(next, { composing }) => { text.set(next); log.set(log.value + (composing ? 'c' : 'd')); }}
      onUndo={event => { event.preventDefault(); log.set(log.value + 'u'); }} onRedo={event => event.preventDefault()} />
    <text data-testid="log">{log.value}</text>
  </view>;
}
`, screen => {
  const f = () => screen.getByTestId('f'), log = () => screen.getByTestId('log').text;
  screen.type(f(), 'Meet a', { composing: true });
  screen.type(f(), 'Meet an', { composing: true });
  assert.deepEqual(screen.undo(f()), { prevented: false });
  assert.equal(f().props.inputValue, 'Meet ');
  assert.equal(log(), 'ccd', 'the page hears the text, not the undo');
  screen.undo(f());
  assert.equal(log(), 'ccdu');
  screen.type(f(), 'Meet A', { composing: true });
  screen.type(f(), 'Meet A', { composing: false });
  screen.undo(f());
  assert.equal(log(), 'ccducdu', 'a finished word is the page\'s to take back');
}));

test('a copy whose handler throws goes on, a cut does not', () => {
  reset();
  setLoudFailures(false);
  try {
    const onCopy = () => { throw new Error('half done'); };
    const f = field(render(() => h('page', {}, editor({ onCopy, onCut: onCopy }))));
    assert.equal(dispatch(f.props.onCopy, asked(0)), true);
    assert.equal(dispatch(f.props.onCut, asked(0)), 'prevented');
    takeActionErrors();
  } finally { setLoudFailures(true); }
});

test('a disabled or read-only field hears no undo', () => {
  for (const props of [{ disabled: true }, { readOnly: true }]) {
    reset();
    const f = field(render(() => h('page', {}, editor({ ...props, onUndo: none, onRedo: none }))));
    assert.equal(f.props.onUndo, undefined);
    assert.equal(f.props.onRedo, undefined);
  }
});

const refused = [
  [{ keys: { Space: none } }, 'keys={{ Space() {} }}', 'Space belongs in heldKeys. Use heldKeys={{ Space: ({ held }) => {} }}'],
  [{ heldKeys: { Enter: none } }, 'heldKeys={{ Enter() {} }}', 'heldKeys maps Space to a function'],
  [{ heldKeys: { Space: true } }, 'heldKeys={{ Space: true }}', 'heldKeys maps Space to a function'],
  [{ onUndo: none }, 'onUndo={() => {}}', 'onUndo needs onRedo: who takes undo takes redo'],
  [{ onRedo: none }, 'onRedo={() => {}}', 'onRedo needs onUndo: who takes redo takes undo'],
  [{ canUndo: false }, 'canUndo={false}', 'canUndo needs onUndo; without it the field knows its own steps'],
  [{ canRedo: true }, 'canRedo', 'canRedo needs onRedo; without it the field knows its own steps'],
  [{ canCopy: true }, 'canCopy', 'canCopy needs onCopy or onCut'],
  [{ keys: { 'Mod+C': none } }, "keys={{ 'Mod+C': () => {} }}", 'Mod+C is not a key of the field; use onCopy'],
  [{ keys: { 'Mod+X': none } }, "keys={{ 'Mod+X': () => {} }}", 'Mod+X is not a key of the field; use onCut'],
  [{ keys: { 'Mod+A': none } }, "keys={{ 'Mod+A': () => {} }}", 'Mod+A is not a key of the field; use onSelectAll'],
  [{ keys: { 'Mod+Z': none } }, "keys={{ 'Mod+Z': () => {} }}", 'Mod+Z is not a key of the field; use onUndo (Mod+Shift+Z: onRedo)'],
];
test('half of an undo, and an editing chord as a key, are refused where they are written and where they are forwarded', () => {
  for (const [props, written, message] of refused) {
    reset();
    assert.throws(() => prepare(() => h('page', {}, editor(props)), { env: {} }), error => error.message.split('\n')[0] === `VIEW_INPUT: ${message}`, message);
    const found = audit(`export const F = () => <textarea value="" aria-label="A" ${written} />;`, 'page.tsx');
    assert.equal(found.length, 1, written);
    assert.ok(found[0].endsWith(`VIEW_INPUT: ${message}`), found[0]);
  }
});
