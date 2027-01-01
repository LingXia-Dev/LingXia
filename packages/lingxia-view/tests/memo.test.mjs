import { test, beforeEach } from 'node:test';
import assert from 'node:assert/strict';
import { decode } from './support/wire.mjs';
import { h, List, describe, prepare, commit, discard, reset, dispatch, useLocal, useView, useEnv, createView, configureClasses } from '../src/internal.js';
import { stableClosure } from '../src/runtime/memo.js';
import { envReads } from '../src/runtime/hooks.js';

beforeEach(() => reset());

const texts = buffer => decode(buffer).filter(node => node.tag === 'text').map(node => node.text);
const view = (data = {}, env = {}) => createView(data, env);

test('a component re-runs only when its props, place, state or environment change', () => {
  const runs = { Static: 0, Shown: 0 };
  function Static({ label }) { runs.Static++; return h('text', {}, label); }
  function Shown({ value }) { runs.Shown++; return h('text', {}, String(value)); }
  const render = ({ data }) => h('view', {}, h(Static, { label: 'fixed' }), h(Shown, { value: data.n }));
  describe(render, view({ n: 1 }));
  describe(render, view({ n: 2 }));
  assert.deepEqual(runs, { Static: 1, Shown: 2 });
  assert.deepEqual(texts(describe(render, view({ n: 3 }))), ['fixed', '3']);
  assert.deepEqual(runs, { Static: 1, Shown: 3 });
  describe(render, view({ n: 3 }, { appearance: 'dark' }));
  assert.deepEqual(runs, { Static: 1, Shown: 3 }, 'an environment field nothing read re-runs nothing');
});

test('comparing a View passed as a prop is not a read of its environment', () => {
  let runs = 0;
  function Body() { runs++; return h('text', {}, 'body'); }
  function Frame({ env, children }) { return h('view', {}, String(env.sizeClass), children); }
  const render = page => h('page', {}, h(Frame, { env: useEnv() }, h(Body, { view: page })));
  const env = { appearance: 'light', sizeClass: 'compact' };
  describe(render, view({ n: 1 }, env));
  describe(render, view({ n: 1 }, env));
  assert.equal(runs, 1, 'an equal View keeps the subtree');
  assert.equal(envReads() & 2, 0, 'the host still repaints an appearance change without running the View');
  describe(render, view({ n: 2 }, env));
  assert.equal(runs, 2, 'new data in the View re-runs it');
});

test('a recalled component keeps its state, and re-runs when a cell it declared or read changes', () => {
  let own, outer, runs = 0;
  function Counter({ shared }) { runs++; own = useLocal(0); return h('text', {}, `${own.value}/${shared.value}`); }
  const render = () => { outer = useLocal('a'); return h('view', {}, h(Counter, { shared: outer })); };
  describe(render, view());
  describe(render, view());
  assert.equal(runs, 1);
  own.set(1);
  assert.deepEqual(texts(describe(render, view())), ['1/a']);
  outer.set('b');
  assert.deepEqual(texts(describe(render, view())), ['1/b']);
  assert.equal(runs, 3);
  describe(render, view());
  assert.equal(runs, 3, 'state survives the recall');
  own.set(2);
  assert.deepEqual(texts(describe(render, view())), ['2/b']);
});

test('a local change re-runs the reader and its ancestors, and every View reader runs on each update', () => {
  let count;
  const runs = [];
  function Counter({ cell }) { runs.push('counter'); return h('text', {}, String(cell.value)); }
  function Panel({ cell }) { runs.push('panel'); return h('view', {}, h(Counter, { cell })); }
  function Label() { runs.push('label'); return h('text', {}, useView().data.label); }
  function Header() { runs.push('header'); return h('view', {}, h(Label)); }
  const render = () => { count = useLocal(0); return h('view', {}, h(Panel, { cell: count }), h(Header)); };
  describe(render, view({ label: 'same' }));
  runs.length = 0;
  describe(render, view({ label: 'same' }));
  assert.deepEqual(runs, ['header', 'label']);
  count.set(1);
  runs.length = 0;
  assert.deepEqual(texts(describe(render, view({ label: 'same' }))), ['1', 'same']);
  assert.deepEqual(runs, ['panel', 'counter', 'header', 'label']);
});

test('a component reading the View, or marked volatile, re-runs on every render', () => {
  let reads = 0, volatile = 0;
  function Reader() { reads++; return h('text', {}, String(useView().data.n)); }
  function Clock() { volatile++; return h('text', {}, 'now'); }
  Clock.__lxVolatile = true;
  const render = () => h('view', {}, h(Reader), h(Clock));
  describe(render, view({ n: 1 }));
  assert.deepEqual(texts(describe(render, view({ n: 2 }))), ['2', 'now']);
  assert.deepEqual([reads, volatile], [2, 2]);
});

test('a component reading only useEnv() is kept across data changes and re-runs on a new environment', () => {
  let runs = 0, seen;
  function Theme() { runs++; seen = useEnv(); return h('text', {}, seen.appearance); }
  const render = ({ data }) => h('view', {}, h(Theme), h('text', {}, String(data.n)));
  describe(render, view({ n: 1 }, { appearance: 'light' }));
  assert.deepEqual(texts(describe(render, view({ n: 2 }, { appearance: 'light' }))), ['light', '2']);
  assert.equal(runs, 1, 'a data change leaves it');
  assert.deepEqual(texts(describe(render, view({ n: 2 }, { appearance: 'dark' }))), ['dark', '2']);
  assert.equal(runs, 2);
  assert.ok(Object.isFrozen(seen));
  assert.throws(() => useEnv(), /VIEW_SCOPE/);
});

test('a useEnv() reader re-runs only when a field it read changes', () => {
  const runs = { Theme: 0, Spread: 0 };
  function Theme() { runs.Theme++; return h('text', {}, useEnv().appearance ?? 'light'); }
  function Spread() { runs.Spread++; return h('text', {}, String(Object.keys({ ...useEnv() }).length)); }
  const render = () => h('view', {}, h(Theme), h(Spread));
  describe(render, view({}, { appearance: 'light', keyboard: { height: 0 } }));
  describe(render, view({}, { appearance: 'light', keyboard: { height: 300 } }));
  assert.deepEqual(runs, { Theme: 1, Spread: 2 }, 'a keyboard change leaves the theme reader; a spread read every field');
  assert.equal(texts(describe(render, view({}, { appearance: 'dark', keyboard: { height: 300 } })))[0], 'dark');
  assert.deepEqual(runs, { Theme: 2, Spread: 3 });
});

test('a useEnv() reader and its parent are kept while the data readers around them re-run', () => {
  const runs = { Icon: 0, Row: 0, Data: 0, Whole: 0 };
  function Icon() { runs.Icon++; return h('text', {}, String(useEnv().textScale ?? 1)); }
  function Row({ label }) { runs.Row++; return h('view', {}, h(Icon), h('text', {}, label)); }
  function Data() { runs.Data++; return h('text', {}, String(useView().data.n)); }
  function Whole() { runs.Whole++; return h('text', {}, String(Object.keys(useView()).length)); }
  const render = () => h('view', {}, h(Row, { label: 'a' }), h(Data), h(Whole));
  describe(render, view({ n: 1 }, { textScale: 1 }));
  describe(render, view({ n: 2 }, { textScale: 1, keyboard: { height: 300 } }));
  assert.deepEqual(runs, { Icon: 1, Row: 1, Data: 2, Whole: 2 }, 'data and an unread field leave the env reader and its parent');
  assert.deepEqual(texts(describe(render, view({ n: 2 }, { textScale: 1.5 })))[0], '1.5');
  assert.deepEqual([runs.Icon, runs.Row], [2, 2], 'a field it read re-runs it');
});

test('a component re-runs when an environment field its classes lower against changes', () => {
  configureClasses([
    { name: 'card', when: {}, style: { backgroundColor: 'surface' } },
    { name: 'dark:card-dark', when: { appearance: 'dark' }, style: { borderWidth: 1 } },
    { name: 'md:wide', when: { minWidth: 768 }, style: { paddingTop: 8 } },
    { name: 'half', when: {}, style: { height: '50vh' } },
  ]);
  const runs = { Plain: 0, Themed: 0, Wide: 0, Half: 0 };
  const part = (name, className) => function () { runs[name]++; return h('view', { className, 'data-testid': name }); };
  const Plain = part('Plain', 'card'), Themed = part('Themed', 'card dark:card-dark'), Wide = part('Wide', 'md:wide'), Half = part('Half', 'half');
  const render = () => h('view', {}, h(Plain), h(Themed), h(Wide), h(Half));
  const env = { appearance: 'light', viewport: { width: 400, height: 800 }, insets: { top: 0, right: 0, bottom: 0, left: 0 }, keyboard: { height: 0 } };
  const node = (buffer, id) => decode(buffer).find(candidate => candidate.testId === id);
  describe(render, view({}, env));
  const dark = describe(render, view({}, { ...env, appearance: 'dark' }));
  assert.deepEqual(runs, { Plain: 1, Themed: 2, Wide: 1, Half: 1 });
  assert.equal(node(dark, 'Themed').props.borderTopWidth, 1);
  const keyboard = describe(render, view({}, { ...env, appearance: 'dark', keyboard: { height: 400 } }));
  assert.deepEqual(runs, { Plain: 1, Themed: 2, Wide: 1, Half: 2 }, 'a vh length lowers against the keyboard');
  assert.equal(node(keyboard, 'Half').props.height, 200);
  describe(render, view({}, { ...env, appearance: 'dark', keyboard: { height: 400 }, viewport: { width: 900, height: 800 } }));
  assert.deepEqual(runs, { Plain: 1, Themed: 2, Wide: 2, Half: 3 });
});

test('callbacks in a recalled subtree still dispatch, and a discarded render keeps the committed one', () => {
  let clicks = 0, runs = 0;
  const onClick = () => { clicks++; };
  function Button({ label }) { runs++; return h('button', { onClick }, label); }
  const render = ({ data }) => h('view', {}, h(Button, { label: 'Go' }), h('text', {}, String(data.n)));
  describe(render, view({ n: 1 }));
  prepare(render, view({ n: 2 })); discard();
  const output = decode(describe(render, view({ n: 3 })));
  assert.equal(runs, 1);
  assert.ok(dispatch(output.find(node => node.tag === 'button').props.onClick));
  assert.equal(clicks, 1);
});

test('equal JSX children and plain props compare by value', () => {
  let runs = 0;
  function Card({ style, children }) { runs++; return h('view', { style }, children); }
  const render = ({ data }) => h('view', {}, h(Card, { style: { padding: 4 } }, h('text', {}, 'body')), h('text', {}, String(data.n)));
  describe(render, view({ n: 1 }));
  describe(render, view({ n: 2 }));
  assert.equal(runs, 1);
  const changed = ({ data }) => h('view', {}, h(Card, { style: { padding: 4 } }, h('text', {}, `body ${data.n}`)));
  describe(changed, view({ n: 3 }));
  assert.equal(runs, 2);
});

test('a recalled list keeps rows that hold state rendering against their cells', () => {
  const items = Object.freeze(['a', 'b']), cells = new Map();
  const renderItem = item => { const cell = useLocal(false); cells.set(item, cell); return h('text', {}, `${item}:${cell.value}`); };
  function Rows() { return h(List, { items, getKey: String, renderItem }); }
  const render = ({ data }) => h('view', {}, h(Rows), h('text', {}, String(data.n)));
  const id = decode(describe(render, view({ n: 0 }))).find(node => node.tag === 'list').props.listId;
  const windows = { [id]: { start: 0, end: 2, leading: 0, trailing: 0 } };
  prepare(render, view({ n: 1 }), windows); commit();
  prepare(render, view({ n: 1 }), windows); commit();
  cells.get('b').set(true);
  const output = decode(prepare(render, view({ n: 2 }), windows)); discard();
  assert.deepEqual(output.filter(node => node.tag === 'text').map(node => node.text), ['a:false', 'b:true', '2']);
});

test('a closure keeps its identity while what it captured is unchanged', () => {
  const made = [];
  const render = ({ data }) => {
    const pick = stableClosure('site', () => data.k, [data.k]);
    made.push(pick);
    return h('text', {}, 'x');
  };
  describe(render, view({ k: 1 }));
  describe(render, view({ k: 1, other: 2 }));
  describe(render, view({ k: 2 }));
  assert.equal(made[0], made[1]);
  assert.notEqual(made[1], made[2]);
});

test('unchanged parts of new data keep their identity', () => {
  const first = view({ list: [{ id: 1 }], meta: { tick: 1 } }).data;
  const second = view({ list: [{ id: 1 }], meta: { tick: 2 } }).data;
  assert.equal(first.list, second.list);
  assert.notEqual(first.meta, second.meta);
  assert.ok(Object.isFrozen(second.meta));
});

test('a fragment a component returns keeps the checks its parent made: duplicate keys, and depth counted at the parent', () => {
  function Row({ id }) { return [h('text', { key: id }, id)]; }
  function Group() { return [h(Row, { key: 'same', id: 'a' }), h(Row, { key: 'same', id: 'b' })]; }
  assert.throws(() => describe(() => h('view', {}, h(Group)), view()), /VIEW_KEY: duplicate sibling key "same"/);
  function Node({ d }) { return [h('text', {}, `n${d}`), d < 126 ? h(Node, { d: d + 1 }) : null]; }
  assert.equal(texts(describe(() => h('view', {}, h(Node, { d: 1 })), view())).length, 126);
  function Loop() { return [h(Loop)]; }
  assert.throws(() => describe(() => h('view', {}, h(Loop)), view()), /VIEW_LIMIT: children too deep/);
});
