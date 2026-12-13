import { test, beforeEach } from 'node:test';
import assert from 'node:assert/strict';
import { decode } from './support/wire.mjs';
import { h, prepare, commit, reset, dispatch, useLocal, useRef, useId, hookIn, hookOut } from '../src/internal.js';
import { stampHooks, audit } from '../compiler/index.mjs';

beforeEach(() => reset());

const render = view => { const out = decode(prepare(view, { env: {} })); commit(); return out; };
const byId = (nodes, id) => nodes.find(node => node.testId === id);
// A page source as the compiler keys it, run against the runtime.
const compile = (source, names) => new Function('h', '__lxIn', '__lxOut', 'useLocal', 'useRef', 'useId', `${stampHooks(source, 'page.tsx')}\nreturn { ${names} };`)(h, hookIn, hookOut, useLocal, useRef, useId);

test('the compiler keys a hook by its unique variable or pattern, else by its ordinal in the function', () => {
  const out = stampHooks('function A(){ const open = useLocal(false); const [x] = useThing(); const id = useId(); useBackHandler(f); useContext(C); return useNow("second"); }\n'
    + 'function B(){ const a = useLocal(1); if (x) { const a = useLocal(2); } }\n'
    + 'function C(){ const { run, pending: busy, ...rest } = useAction(save); const [, { y }] = usePair(); const { [k]: v } = useThing(); }', 'page.tsx');
  assert.match(out, /const open = \(__lxIn\("open"\), __lxOut\(useLocal\(false\)\)\)/);
  assert.match(out, /const \[x\] = \(__lxIn\("\[x\]"\), __lxOut\(useThing\(\)\)\)/);
  assert.match(out, /\(__lxIn\("\{\.\.\.rest,pending,run\}"\), __lxOut\(useAction\(save\)\)\)/, 'by the keys it takes, in any order');
  assert.match(out, /\(__lxIn\("\[,\{y\}\]"\), __lxOut\(usePair\(\)\)\)/);
  assert.match(out, /\(__lxIn\("#2"\), __lxOut\(useThing\(\)\)\)/, 'a computed key has no name');
  assert.match(out, /\(__lxIn\("id"\), __lxOut\(useId\(\)\)\)/);
  assert.match(out, /\(__lxIn\("#3"\), __lxOut\(useBackHandler\(f\)\)\)/);
  assert.match(out, /useContext\(C\); return useNow/, 'hooks that hold nothing per site take no key');
  assert.match(out, /const a = \(__lxIn\("#0"\), __lxOut\(useLocal\(1\)\)\).*const a = \(__lxIn\("#1"\), __lxOut\(useLocal\(2\)\)\)/s, 'a name used twice falls back to ordinals');
});

test('a hook under a condition keeps the others\' state, and its own is dropped while it is skipped', () => {
  const { Page } = compile(`function Page() {
    const shown = useLocal(true);
    const extra = shown.value ? useLocal(0) : null;
    const count = useLocal(0);
    return h('page', {}, h('button', { 'data-testid': 'toggle', onClick: () => shown.set(v => !v) }, 'toggle'),
      h('button', { 'data-testid': 'inc', onClick: () => { count.set(n => n + 1); extra?.set(n => n + 10); } }, 'inc'),
      h('text', { 'data-testid': 'out' }, String(count.value) + '/' + String(extra?.value ?? '-')));
  }`, 'Page');
  let nodes = render(Page);
  dispatch(byId(nodes, 'inc').props.onClick); nodes = render(Page);
  assert.equal(byId(nodes, 'out').text, '1/10');
  dispatch(byId(nodes, 'toggle').props.onClick); nodes = render(Page);
  assert.equal(byId(nodes, 'out').text, '1/-', 'count keeps its state though a call before it was skipped');
  dispatch(byId(nodes, 'toggle').props.onClick); nodes = render(Page);
  assert.equal(byId(nodes, 'out').text, '1/0', 'the skipped cell starts again');
});

test('keys compose through custom hooks, so two calls of one hook keep their own state', () => {
  const { Page } = compile(`function useDraft(initial) { const text = useLocal(initial); return text; }
  function Page() {
    const title = useDraft('a'), body = useDraft('b');
    return h('page', {}, h('button', { 'data-testid': 'edit', onClick: () => body.set('c') }, 'edit'),
      h('text', { 'data-testid': 'out' }, title.value + body.value));
  }`, 'Page');
  let nodes = render(Page);
  dispatch(byId(nodes, 'edit').props.onClick); nodes = render(Page);
  assert.equal(byId(nodes, 'out').text, 'ac');
});

test('one hook site running twice in a render is refused with VIEW_HOOK', () => {
  const { Page } = compile(`function Page() { const field = () => useLocal(''); field(); field(); return h('page', {}); }`, 'Page');
  assert.throws(() => render(Page), /VIEW_HOOK: useLocal at "#0" ran twice/);
});

test('a hook in a loop or an iteration callback is a build error; a row factory is not', () => {
  const problems = audit(`import { useLocal } from '@lingxia/view';
const makeBadge = (n: number) => { const open = useLocal(n); return <text>{String(open.value)}</text>; };
export function render() {
  for (const x of [1]) { useLocal(x); }
  [1, 2].map(n => { const open = useLocal(n); return open; });
  [1, 2].map(n => makeBadge(n));
  [1, 2].map(makeBadge);
  return <List count={2} row={i => { const open = useLocal(i); return <text>{String(open.value)}</text>; }} />;
}`, 'page.tsx');
  const hooks = problems.filter(problem => problem.includes('VIEW_HOOK'));
  assert.equal(hooks.length, 4, problems.join('\n'));
  assert.match(hooks[0], /page\.tsx:4:\d+: VIEW_HOOK: useLocal runs in a loop/);
  assert.match(hooks[1], /page\.tsx:5:\d+: VIEW_HOOK: useLocal runs in a loop/);
  assert.match(hooks[2], /page\.tsx:6:\d+: VIEW_HOOK: makeBadge calls useLocal in a loop/);
  assert.match(hooks[3], /page\.tsx:7:\d+: VIEW_HOOK: makeBadge calls useLocal in a loop/);
});

test('repeated calls to a non-hook helper in the same render are diagnosed by audit; single calls, use* hooks, and exclusive branches are allowed', () => {
  const repeated = audit(`import { useLocal } from '@lingxia/view';
function makeField() { return useLocal(''); }
export function render() {
  const a = makeField();
  const b = makeField();
  return <text>{a.value + b.value}</text>;
}`, 'page.tsx').filter(p => p.includes('VIEW_HOOK'));
  assert.equal(repeated.length, 1, repeated.join('\n'));
  assert.match(repeated[0], /page\.tsx:5:\d+: VIEW_HOOK: makeField calls useLocal and runs again in the same render \(first at 4:\d+\)/);
  assert.match(repeated[0], /rename it to useMakeField/);

  // Allowed: renamed to use*, single call, mutually exclusive if/else, ternary, switch, early return
  const allowed = audit(`import { useLocal } from '@lingxia/view';
function useField() { return useLocal(''); }
function makeSingle() { return useLocal(''); }
function makeBranched() { return useLocal(''); }
function makeTernary() { return useLocal(''); }
function makeEarly() { return useLocal(''); }
export function render({ data }: { data: { mode: string; flag: boolean } }) {
  const u1 = useField();
  const u2 = useField();
  const s = makeSingle();
  let b;
  if (data.flag) { b = makeBranched(); } else { b = makeBranched(); }
  const t = data.flag ? makeTernary() : makeTernary();
  if (data.mode === 'early') {
    const e1 = makeEarly();
    return <text>{u1.value + u2.value + s.value + b.value + t.value + e1.value}</text>;
  }
  const e2 = makeEarly();
  return <text>{e2.value}</text>;
}`, 'page.tsx').filter(p => p.includes('VIEW_HOOK'));
  assert.deepEqual(allowed, []);
});

test('uncompiled code is keyed by call order, so the runtime tests keep working without the compiler', () => {
  let a, b;
  render(() => { a = useLocal(1); b = useLocal(2); return h('page', {}); });
  assert.deepEqual([a.value, b.value], [1, 2]);
  assert.throws(() => render(() => { useLocal('name', 0); return h('page', {}); }), /VIEW_LOCAL: useLocal takes \(initial\)/);
});

test('a keyed component that another component returns starts fresh state when its key changes', () => {
  let n = 1000, shown;
  function Long({ count }) { shown = useLocal(Math.min(count, 2000)); return h('text', {}, String(shown.value)); }
  function Scene({ count }) { return h(Long, { key: String(count), count }); }
  render(() => h('page', {}, h(Scene, { count: n })));
  assert.equal(shown.value, 1000);
  n = 20000; render(() => h('page', {}, h(Scene, { count: n })));
  assert.equal(shown.value, 2000);
});

test('a value set between two prepares, before any commit, reaches the second render through its cell', () => {
  let seen, cell;
  const view = () => { cell = useLocal(1); seen = cell.value; return h('page', {}); };
  prepare(view, { env: {} });
  cell.set(2);
  prepare(view, { env: {} });
  assert.equal(seen, 2);
  commit();
  prepare(view, { env: {} });
  assert.equal(seen, 2);
});
