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

test('a disabled or read-only field hears no undo', () => {
  for (const props of [{ disabled: true }, { readOnly: true }]) {
    reset();
    const f = field(render(() => h('page', {}, editor({ ...props, onUndo: none, onRedo: none }))));
    assert.equal(f.props.onUndo, undefined);
    assert.equal(f.props.onRedo, undefined);
  }
});

const refused = [
  [{ onUndo: none }, 'onUndo={() => {}}', 'onUndo needs onRedo: who takes undo takes redo'],
  [{ onRedo: none }, 'onRedo={() => {}}', 'onRedo needs onUndo: who takes redo takes undo'],
  [{ canUndo: false }, 'canUndo={false}', 'canUndo needs onUndo; without it the field knows its own steps'],
  [{ canRedo: true }, 'canRedo', 'canRedo needs onRedo; without it the field knows its own steps'],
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
