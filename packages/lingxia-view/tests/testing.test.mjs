import { test } from 'node:test';
import assert from 'node:assert/strict';
import { mkdir, mkdtemp, readdir, readFile, writeFile, rm } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { render, textOf } from '@lingxia/view/testing/wire';

const counter = `import { useLocal } from '@lingxia/view';
export function Counter({ label }: { label: string }) {
  const count = useLocal(0);
  return <view className="flex-row gap-2">
    <text data-testid="value">{label}: {count.value}</text>
    <button data-testid="inc" onClick={() => count.set(count.value + 1)}>Add</button>
    <view className="gap-1"><text data-testid="note">Twice</text><text data-testid="note">Twice</text></view>
  </view>;
}
export function render(view: { data: { label?: string } }) { return <Counter label={view.data.label ?? 'Count'} />; }
`;

async function withPage(run) {
  const root = await mkdtemp(join(tmpdir(), 'lingxia-view-testing-entry-'));
  try {
    await writeFile(join(root, 'lxapp.json'), '{}');
    await writeFile(join(root, 'page.tsx'), counter);
    await run(join(root, 'page.tsx'));
  } finally { await rm(root, { recursive: true, force: true }); }
}

test('a compiled page renders, takes presses and re-renders with its local state', () => withPage(async page => {
  const screen = await render(page, { data: { label: 'Taps' } });
  assert.equal(textOf(screen.getByTestId('value')), 'Taps: 0');
  assert.equal(screen.root.props.flexDirection, 'row');
  screen.press(screen.getByTestId('inc'));
  screen.press(screen.getByText('Add'));
  assert.equal(textOf(screen.getByTestId('value')), 'Taps: 2');
  screen.rerender({ data: { label: 'Hits' } });
  assert.equal(textOf(screen.getByTestId('value')), 'Hits: 2');
  assert.ok(Array.isArray(screen.wire()));
}));

test('the screen draws only what the page marked: a value outside cells stays as it was drawn', async () => {
  const root = await mkdtemp(join(tmpdir(), 'lingxia-view-testing-marks-'));
  try {
    await writeFile(join(root, 'lxapp.json'), '{}');
    await writeFile(join(root, 'page.tsx'), `import { useAction, useEvery, useLocal, useView } from '@lingxia/view';
let presses = 0;
export function render() {
  const { actions } = useView();
  const shown = useLocal(0), running = useLocal(false);
  const load = useAction(actions.load);
  useEvery(100, () => { presses++; }, { enabled: running.value });
  return <view>
    <text data-testid="outside">{String(presses)}</text>
    <text data-testid="cell">{String(shown.value)}</text>
    <button data-testid="count" onClick={() => { presses++; }}>Count</button>
    <button data-testid="load" onClick={() => { load.run().then(settled => { presses++; if (settled.value) shown.set(settled.value as number); }); }}>Load</button>
    <button data-testid="run" onClick={() => running.set(true)}>Run</button>
  </view>;
}
`);
    let answer = 0;
    const screen = await render(join(root, 'page.tsx'), { actions: { load: async () => answer } });
    const at = id => textOf(screen.getByTestId(id));
    screen.press(screen.getByTestId('count'));
    await screen.settle();
    assert.equal(at('outside'), '0');
    screen.press(screen.getByTestId('run'));
    assert.equal(at('outside'), '1');
    screen.advance(100);
    assert.equal(at('outside'), '1');
    answer = 7;
    screen.press(screen.getByTestId('load'));
    await screen.settle();
    assert.equal(at('cell'), '7');
    assert.equal(at('outside'), '3');
  } finally { await rm(root, { recursive: true, force: true }); }
});

test('wire() is what the screen shows, and takes nothing from a later draw', () => withPage(async page => {
  const { decode } = await import('@lingxia/view/testing/wire');
  const screen = await render(page);
  const shown = () => textOf(screen.getByTestId('value'));
  const wired = () => decode(screen.wire()).find(node => node.testId === 'value');
  // As a test that calls the runtime itself: nothing is drawn yet.
  screen.host.__lingxiaDispatch(screen.getByTestId('inc').props.onClick);
  assert.equal(textOf(wired()), 'Count: 1');
  assert.equal(shown(), 'Count: 1');
  await screen.settle();
  assert.equal(shown(), 'Count: 1');
}));

test('the runtime and the engine name the same marks', async () => {
  const words = await import('../src/runtime/host-words.js');
  const engine = await readFile(new URL('../../../crates/lingxia-view/src/engine/words.rs', import.meta.url), 'utf8');
  const bits = {};
  for (const [, name, value] of engine.matchAll(/const ([A-Z_0-9]+): u32 = ([^;]+);/g))
    bits[name] = value.split('|').reduce((all, part) => all | (bits[part.trim()] ?? Number(part)), 0);
  delete bits.BRIDGE;
  assert.deepEqual(bits, Object.fromEntries(Object.entries(words).filter(([, value]) => typeof value === 'number')));
});

test('a page using t renders the catalogue text: the project\'s compiled messages by default, or the ones given', async () => {
  const root = await mkdtemp(join(tmpdir(), 'lingxia-view-testing-messages-'));
  try {
    await writeFile(join(root, 'lxapp.json'), '{}');
    await writeFile(join(root, 'page.tsx'), `import { t } from '@lingxia/view';
export function render() { return <text data-testid="title">{t('cart.title')}</text>; }
`);
    // As `lingxia build` leaves it: a content-named copy and the `current` file naming it.
    const build = join(root, '.lingxia/i18n/build');
    await mkdir(join(build, 'c0ffee'), { recursive: true });
    await writeFile(join(build, 'current'), 'c0ffee');
    await writeFile(join(build, 'c0ffee/index.js'), `export const source = 'en-US';
export const languages = { 'en-US': { 'cart.title': () => 'Your cart' } };
export const formatter = () => ({ j: parts => parts.join('') });
`);
    for (const messages of [undefined, '.lingxia/i18n/build', '.lingxia/i18n/build/c0ffee/index.js']) {
      const screen = await render(join(root, 'page.tsx'), {}, { messages });
      assert.equal(textOf(screen.getByTestId('title')), 'Your cart', messages);
    }
    await assert.rejects(render(join(root, 'page.tsx'), {}, { messages: null }), /VIEW_I18N/);
    await rm(join(root, '.lingxia'), { recursive: true });
    await mkdir(join(root, 'i18n'));
    await assert.rejects(render(join(root, 'page.tsx')), /has i18n\/ but no compiled catalogue; run lingxia gen first/);
  } finally { await rm(root, { recursive: true, force: true }); }
});

test('a channels double serves the page\'s useChannel through its own bridge, both ways', async () => {
  const root = await mkdtemp(join(tmpdir(), 'lingxia-view-testing-channels-'));
  try {
    await writeFile(join(root, 'lxapp.json'), '{}');
    await writeFile(join(root, 'page.tsx'), `import { useChannel, useLocal, useView } from '@lingxia/view';
export function render() {
  const { actions } = useView();
  const lines = useLocal<string[]>([]);
  const feed = useChannel(actions.feed, { params: { room: 'a' }, onData: line => lines.set(latest => [...latest, String(line)]) });
  return <view>
    <text data-testid="state">{feed.status === 'connected' ? 'open' : 'closed'}: {lines.value.join(',')}</text>
    <button data-testid="say" onClick={() => feed.send('hi')}>Say</button>
    <button data-testid="away" to={{ page: 'other' }}><text>Away</text></button>
  </view>;
}
`);
    const heard = [], opened = [];
    let logic;
    const screen = await render(join(root, 'page.tsx'), { channels: { feed(params, channel) {
      logic = channel; opened.push(params);
      channel.onData(payload => { heard.push(payload); channel.send(`echo ${payload}`); });
      channel.send('welcome');
    } } });
    await screen.settle();
    assert.deepEqual(opened, [{ room: 'a' }]);
    assert.equal(textOf(screen.getByTestId('state')), 'open: welcome');
    screen.press(screen.getByTestId('say'));
    await screen.settle();
    assert.deepEqual(heard, ['hi']);
    assert.equal(textOf(screen.getByTestId('state')), 'open: welcome,echo hi');
    logic.close();
    await screen.settle();
    assert.equal(textOf(screen.getByTestId('state')), 'closed: welcome,echo hi');
    screen.press(screen.getByTestId('away'));
    assert.deepEqual(screen.takeRequests().map(message => message.method), ['nav.go']);
    assert.throws(() => screen.rerender({ channels: {} }), /served from the first render/);
  } finally { await rm(root, { recursive: true, force: true }); }
});

test('a channel served as an action names where to serve it', async () => {
  const root = await mkdtemp(join(tmpdir(), 'lingxia-view-testing-channel-as-action-'));
  try {
    await writeFile(join(root, 'lxapp.json'), '{}');
    await writeFile(join(root, 'page.tsx'), `import { useChannel, useView } from '@lingxia/view';
export function render() {
  const { actions } = useView();
  const feed = useChannel(actions.feed);
  return <text>{feed.status}</text>;
}
`);
    await assert.rejects(async () => {
      const screen = await render(join(root, 'page.tsx'), { actions: { feed() {} } });
      await screen.settle();
    }, /opens feed as a channel; serve it under channels/);
  } finally { await rm(root, { recursive: true, force: true }); }
});

test('actions are served through the page bridge: useRead loads, useAction runs, a stream yields', async () => {
  const root = await mkdtemp(join(tmpdir(), 'lingxia-view-testing-actions-'));
  try {
    await writeFile(join(root, 'lxapp.json'), '{}');
    await writeFile(join(root, 'page.tsx'), `import { useAction, useRead, useView } from '@lingxia/view';
export function render() {
  const { actions } = useView();
  const load = useRead(actions.load, { params: { id: 7 } });
  const save = useAction(actions.save);
  const ticks = useRead(actions.ticks);
  return <view>
    <text data-testid="load">{load.status === 'done' ? String(load.value.name) : load.status}</text>
    <text data-testid="save">{save.status === 'failed' ? save.error.code : save.status}</text>
    <text data-testid="ticks">{ticks.status}:{String(ticks.value ?? '')}:{String(ticks.status === 'done' ? ticks.result : '')}</text>
    <button data-testid="go" onClick={() => save.run({ text: 'x' })}>Save</button>
  </view>;
}
`);
    const saved = [];
    const screen = await render(join(root, 'page.tsx'), { actions: {
      load: async ({ id }) => ({ name: `item ${id}` }),
      save: params => { saved.push(params); throw Object.assign(Error('full'), { code: 'STORAGE_FULL' }); },
      async *ticks() { yield 1; yield 2; return 'end'; },
    } });
    await screen.settle();
    assert.equal(textOf(screen.getByTestId('load')), 'item 7');
    assert.equal(textOf(screen.getByTestId('ticks')), 'done:2:end');
    screen.press(screen.getByTestId('go'));
    await screen.settle();
    assert.deepEqual(saved, [{ text: 'x' }], 'called as the request is taken, with a copy of the params');
    assert.equal(textOf(screen.getByTestId('save')), 'STORAGE_FULL');
    assert.throws(() => screen.rerender({ actions: {} }), /served from the first render/);
  } finally { await rm(root, { recursive: true, force: true }); }
});

test('a served action gets { signal } second, and the page canceling it aborts the signal', async () => {
  const root = await mkdtemp(join(tmpdir(), 'lingxia-view-testing-signal-'));
  try {
    await writeFile(join(root, 'lxapp.json'), '{}');
    await writeFile(join(root, 'page.tsx'), `import { useAction, useView } from '@lingxia/view';
export function render() {
  const { actions } = useView();
  const search = useAction(actions.search);
  return <view>
    <text data-testid="state">{search.status}</text>
    <button data-testid="go" onClick={() => search.run('tea')}>Go</button>
    <button data-testid="stop" onClick={() => search.cancel()}>Stop</button>
  </view>;
}
`);
    const heard = [];
    const screen = await render(join(root, 'page.tsx'), { actions: {
      search: (query, { signal }) => new Promise(resolve => {
        heard.push(query);
        signal.addEventListener('abort', () => { heard.push('aborted'); resolve(); });
      }),
    } });
    screen.press(screen.getByTestId('go'));
    await screen.settle();
    screen.press(screen.getByTestId('stop'));
    await screen.settle();
    assert.deepEqual(heard, ['tea', 'aborted']);
    assert.equal(textOf(screen.getByTestId('state')), 'canceled');
  } finally { await rm(root, { recursive: true, force: true }); }
});

test('a page\'s copy lands on screen.clipboard, and its promise settles as on a device', async () => {
  const root = await mkdtemp(join(tmpdir(), 'lingxia-view-testing-copy-'));
  try {
    await writeFile(join(root, 'lxapp.json'), '{}');
    await writeFile(join(root, 'page.tsx'), `import { copy, useLocal } from '@lingxia/view';
export function render() {
  const copied = useLocal(false);
  return <view><button data-testid="copy" onClick={async () => { await copy('ana@example.com'); copied.set(true); }}>Copy</button>
    <text data-testid="state">{copied.value ? 'Copied' : 'Not yet'}</text></view>;
}
`);
    const screen = await render(join(root, 'page.tsx'));
    screen.press(screen.getByTestId('copy'));
    await screen.settle();
    assert.deepEqual(screen.clipboard, [{ text: 'ana@example.com' }]);
    assert.equal(textOf(screen.getByTestId('state')), 'Copied');
    assert.deepEqual(screen.takeRequests(), [], 'the copy is answered, not left unanswered');
  } finally { await rm(root, { recursive: true, force: true }); }
});

test('a compiled page is kept on disk and built again once a file it read changes', async () => {
  const root = await mkdtemp(join(tmpdir(), 'lingxia-view-testing-cache-'));
  try {
    await writeFile(join(root, 'lxapp.json'), '{}');
    await writeFile(join(root, 'label.ts'), `export const label = 'one';`);
    await writeFile(join(root, 'page.tsx'), `import { label } from './label';\nexport function render() { return <text data-testid="t">{label}</text>; }\n`);
    assert.equal(textOf((await render(join(root, 'page.tsx'))).getByTestId('t')), 'one');
    // One directory per View package digest, one record per page in it.
    const [digest, ...others] = await readdir(join(root, '.lingxia/cache/view-test'));
    assert.deepEqual(others, []);
    const records = await readdir(join(root, '.lingxia/cache/view-test', digest));
    assert.equal(records.length, 1);
    const kept = JSON.parse(await readFile(join(root, '.lingxia/cache/view-test', digest, records[0]), 'utf8'));
    assert.ok(Object.keys(kept.inputs).includes('label.ts'), 'an imported file is an input');
    assert.equal(textOf((await render(join(root, 'page.tsx'))).getByTestId('t')), 'one');
    await writeFile(join(root, 'label.ts'), `export const label = 'two';`);
    assert.equal(textOf((await render(join(root, 'page.tsx'))).getByTestId('t')), 'two');
  } finally { await rm(root, { recursive: true, force: true }); }
});

test('each render has its own runtime', () => withPage(async page => {
  const first = await render(page), second = await render(page);
  first.press(first.getByTestId('inc'));
  assert.equal(textOf(first.getByTestId('value')), 'Count: 1');
  assert.equal(textOf(second.getByTestId('value')), 'Count: 0');
}));

test('a query that misses lists what is on screen; one that matches twice names both', () => withPage(async page => {
  const screen = await render(page);
  assert.throws(() => screen.getByTestId('save'), { message: 'no node has data-testid="save"; on screen: value, inc, note' });
  assert.throws(() => screen.getByTestId('note'), {
    message: '2 nodes have data-testid="note":\n  <text data-testid="note"> "Twice" at view > view[2] > text[0]\n  <text data-testid="note"> "Twice" at view > view[2] > text[1]',
  });
  assert.throws(() => screen.getByText('Remove'), /^Error: no node has text "Remove"; on screen: .*"Add"/);
  assert.throws(() => screen.press(screen.getByTestId('value')), { message: '<text data-testid="value"> "Count: 0" has no onClick' });
}));

const controls = `import { useLocal } from '@lingxia/view';
export function render() {
  const log = useLocal('');
  const on = useLocal(false), stuck = useLocal(false), size = useLocal('s'), seats = useLocal(1);
  const page = useLocal(0), at = useLocal(0), open = useLocal(true);
  const note = (entry: string) => log.set(log.value + entry + ';');
  return <page className="h-[50vh]">
    <text data-testid="log">{log.value}</text>
    <checkbox data-testid="on" value={on.value} onChange={(next: boolean) => on.set(next)} aria-label="On" />
    <checkbox data-testid="stuck" value={stuck.value} onChange={() => {}} aria-label="Stuck" />
    <select data-testid="size" value={size.value} onChange={(next: string) => size.set(next)} aria-label="Size"
      options={[{ value: 's', label: 'Small' }, { value: 'l', label: 'Large' }]} />
    <slider data-testid="seats" bind={seats} min={1} max={10} aria-label="Seats" />
    <input data-testid="name" aria-label="Name" onChange={(text: string) => note('input ' + text)} onSubmit={({ value }) => note('submit ' + value)} />
    <scroll data-testid="feed" className="snap-x" snapBind={page} scrollEdgeAction={event => { if (event.at) note(event.edge); }}>
      <view className="snap-start w-10 h-10" /><view className="snap-start w-10 h-10" />
    </scroll>
    <image data-testid="photo" src="images/a.png" alt="A" onLoad={() => note('loaded')} />
    <view data-testid="card" drag="x" dragSnapPoints={[0, 120]} snapBind={at} aria-label="Card" />
    <video data-testid="clip" src="https://example.com/a.mp4" onPlay={() => note('play')} />
    <text data-testid="state">{[on.value, size.value, seats.value, page.value, at.value].join(' ')}</text>
    <dialog bind={open} closedBy="any" aria-label="Hello"><text>Hi</text></dialog>
  </page>;
}
`;

test('every event the elements define is reachable from the screen, with a phone environment by default', async () => {
  const root = await mkdtemp(join(tmpdir(), 'lingxia-view-testing-entry-'));
  try {
    await writeFile(join(root, 'lxapp.json'), '{}');
    await writeFile(join(root, 'page.tsx'), controls);
    const screen = await render(join(root, 'page.tsx'));
    const get = id => screen.getByTestId(id);
    screen.toggle(get('on'), true);
    assert.throws(() => screen.toggle(get('on'), true), { message: '<checkbox data-testid="on"> is already checked' });
    assert.throws(() => screen.toggle(get('stuck'), true), { message: '<checkbox data-testid="stuck"> stayed unchecked: its onChange did not update value' });
    screen.select(get('size'), 'l');
    screen.slide(get('seats'), 4);
    screen.type(get('name'), 'Ada');
    screen.submit(get('name'), 'Ada');
    screen.snap(get('feed'), 1);
    screen.scrollEdge(get('feed'), 'end');
    screen.image(get('photo'), 'load');
    screen.drag(get('card'), { phase: 'settle', index: 1 });
    screen.video(get('clip'), {}, [{ type: 'play' }]);
    assert.equal(textOf(get('state')), 'true l 4 1 1');
    assert.equal(textOf(get('log')), 'input Ada;submit Ada;end;loaded;play;');
    assert.equal(screen.escape(), true);
    assert.equal(screen.escape(), false);
    assert.equal(typeof screen.host.__lingxiaDispatch, 'function');
    screen.rerender({ env: { viewport: { width: 800, height: 600 }, appearance: 'dark' } });
  } finally { await rm(root, { recursive: true, force: true }); }
});

test('screen.visible reports a List row by its key and a scroll child by its id, with the current one', async () => {
  const root = await mkdtemp(join(tmpdir(), 'lingxia-view-testing-visible-'));
  try {
    await writeFile(join(root, 'lxapp.json'), '{}');
    await writeFile(join(root, 'page.tsx'), `import { List, useLocal } from '@lingxia/view';
const rows = Object.freeze(['a', 'b', 'c']);
export function render() {
  const seen = useLocal('');
  const say = (event: { items: readonly { id: string }[]; current?: string; timeStamp: number }) =>
    seen.set(event.items.map(item => item.id).join(',') + ' @' + (event.current ?? '-') + (event.timeStamp > 0 ? '' : ' no time'));
  return <view>
    <List data-testid="list" items={rows} getKey={row => 'row-' + row} renderItem={row => <text>{row}</text>} onVisibleChange={say} />
    <scroll data-testid="scroll" onVisibleChange={say}><view id="intro" /></scroll>
    <text data-testid="seen">{seen.value}</text>
  </view>;
}
`);
    const screen = await render(join(root, 'page.tsx'));
    screen.visible(screen.getByTestId('list'), [{ index: 1, ratio: 0.5, top: -10 }, { index: 2, ratio: 1, top: 40 }]);
    assert.equal(textOf(screen.getByTestId('seen')), 'row-b,row-c @row-b');
    screen.visible(screen.getByTestId('scroll'), [{ id: 'intro', ratio: 1, top: 8 }]);
    assert.equal(textOf(screen.getByTestId('seen')), 'intro @intro');
    screen.visible(screen.getByTestId('scroll'), []);
    assert.equal(textOf(screen.getByTestId('seen')), ' @-');
  } finally { await rm(root, { recursive: true, force: true }); }
});

test('lastRender counts the components a render called: a reused one is not, a closed popover\'s are not', async () => {
  const root = await mkdtemp(join(tmpdir(), 'lingxia-view-testing-last-'));
  try {
    await writeFile(join(root, 'lxapp.json'), '{}');
    await writeFile(join(root, 'page.tsx'), `import { useLocal } from '@lingxia/view';
function Row({ n }: { n: number }) { return <text>Row {n}</text>; }
function Panel() { return <view><Row n={1} /><Row n={2} /></view>; }
export function render() {
  const count = useLocal(0);
  return <page>
    <button data-testid="inc" onClick={() => count.set(count.value + 1)}>Add</button>
    <Row n={count.value} />
    <button data-testid="open" popoverTarget="p">Open</button>
    <popover id="p"><Panel /></popover>
  </page>;
}
`);
    const screen = await render(join(root, 'page.tsx'));
    assert.deepEqual(screen.lastRender(), { nodes: screen.nodes.length, components: 1 }, 'the visible Row only: the closed panel builds nothing');
    screen.rerender({});
    assert.equal(screen.lastRender().components, 0, 'the same Row is reused');
    screen.press(screen.getByTestId('inc'));
    assert.equal(screen.lastRender().components, 1, 'its props changed');
    screen.press(screen.getByTestId('open'));
    assert.equal(screen.lastRender().components, 3, 'the panel and its two rows, in the frame it opens');
    assert.equal(textOf(screen.getByText('Row 2')), 'Row 2');
  } finally { await rm(root, { recursive: true, force: true }); }
});

test('a component whose result is a fragment is reused, and a Provider around it scopes each of its children', async () => {
  const root = await mkdtemp(join(tmpdir(), 'lingxia-view-testing-fragment-'));
  try {
    await writeFile(join(root, 'lxapp.json'), '{}');
    await writeFile(join(root, 'page.tsx'), `import { useLocal, createContext, useContext } from '@lingxia/view';
const Tone = createContext('plain');
function Toned({ children }: { children: string }) { return <text>{useContext(Tone)} {children}</text>; }
function Hinted({ name }: { name: string }) {
  return <>
    <button data-testid={name} popoverTarget={name + '-hint'}><Toned>{name}</Toned></button>
    <popover id={name + '-hint'}><Toned>{name + ' hint'}</Toned></popover>
  </>;
}
export function render() {
  const count = useLocal(0);
  return <page>
    <button data-testid="inc" onClick={() => count.set(count.value + 1)}>{'Add ' + count.value}</button>
    <Hinted name="a" />
    <Tone.Provider value="loud"><Hinted name="b" /></Tone.Provider>
  </page>;
}
`);
    const screen = await render(join(root, 'page.tsx'));
    assert.equal(textOf(screen.getByTestId('a')), 'plain a');
    assert.equal(textOf(screen.getByTestId('b')), 'loud b', 'the Provider reaches the trigger');
    screen.press(screen.getByTestId('inc'));
    assert.equal(screen.lastRender().components, 1, 'only the Provider, which is never remembered: neither Hinted nor what it holds runs again');
    screen.press(screen.getByTestId('b'));
    assert.equal(textOf(screen.getByText('loud b hint')), 'loud b hint', 'the reused popover opens, scoped by the Provider');
  } finally { await rm(root, { recursive: true, force: true }); }
});

test('a component holding a closed popover or a popover trigger is reused, and its trigger still says when that popover opens', async () => {
  const root = await mkdtemp(join(tmpdir(), 'lingxia-view-testing-layer-'));
  try {
    await writeFile(join(root, 'lxapp.json'), '{}');
    await writeFile(join(root, 'page.tsx'), `
function Own({ n }: { n: number }) {
  return <view><button data-testid={'own-' + n} popoverTarget={'own-p-' + n}>Own {n}</button><popover id={'own-p-' + n}><text>Panel {n}</text></popover></view>;
}
function Opener() { return <view><button data-testid="opener" popoverTarget="shared">Shared</button></view>; }
export function render() {
  return <page><Own n={1} /><Own n={2} /><Opener /><popover id="shared"><text>Shared panel</text></popover></page>;
}
`);
    const screen = await render(join(root, 'page.tsx'));
    screen.rerender({});
    assert.equal(screen.lastRender().components, 0, 'closed popovers and triggers do not keep a component from being reused');
    screen.press(screen.getByTestId('opener'));
    assert.equal(screen.lastRender().components, 0, 'the trigger is reused; the popover it opens sits outside it');
    assert.equal(screen.getByTestId('opener').props.ariaExpanded, 1, 'and it says the popover is open');
    assert.equal(textOf(screen.getByText('Shared panel')), 'Shared panel');
    screen.press(screen.getByTestId('own-2'));
    assert.equal(screen.lastRender().components, 1, 'the one whose own popover opened runs again; the other stands');
    assert.equal(screen.getByTestId('opener').props.ariaExpanded, 0, 'an auto popover opening closes the other');
    assert.equal(screen.getByTestId('own-2').props.ariaExpanded, 1);
    assert.equal(screen.getByTestId('own-1').props.ariaExpanded, 0);
    screen.press(screen.getByTestId('own-2'));
    assert.equal(screen.getByTestId('own-2').props.ariaExpanded, 0);
    assert.throws(() => screen.getByText('Panel 2'));
  } finally { await rm(root, { recursive: true, force: true }); }
});

test('a page renders with the app\'s own colors, those of the file its theme extends too', async () => {
  const root = await mkdtemp(join(tmpdir(), 'lingxia-view-testing-colors-'));
  try {
    await mkdir(join(root, 'shared'));
    await writeFile(join(root, 'lxapp.json'), '{}');
    await writeFile(join(root, 'shared/brand.json'), '{ "colors": { "band": { "light": "#1d4ed8", "use": "fill" } } }');
    await writeFile(join(root, 'theme.json'), '{ "extends": "./shared/brand.json", "colors": { "danger": "#be2440", "route": { "light": "#0f766e", "use": "graphic" } } }');
    await writeFile(join(root, 'page.tsx'), `export function render() {
      return <page><view data-testid="a" className="bg-band border border-route"><text data-testid="b" className="text-on-band">Hi</text></view></page>;
    }`);
    const screen = await render(join(root, 'page.tsx'));
    assert.equal(screen.getByTestId('a').props.background, 'app.band');
    assert.equal(screen.getByTestId('b').props.color, 'app.on-band');

    // The looks the CLI wrote before a color was added do not hide it.
    await mkdir(join(root, '.lingxia/theme'), { recursive: true });
    await writeFile(join(root, '.lingxia/theme/looks.json'), '{ "light": { "canvas": "#ffffff", "app.route": "#0f766e" } }');
    await writeFile(join(root, 'new.tsx'), `export function render() {
      return <page><view data-testid="a" className="bg-coral" /></page>;
    }`);
    await writeFile(join(root, 'theme.json'), '{ "colors": { "coral": { "light": "#ff7a59", "use": "fill" } } }');
    assert.equal((await render(join(root, 'new.tsx'))).getByTestId('a').props.background, 'app.coral');
    await writeFile(join(root, 'theme.json'), '{}');
    await assert.rejects(render(join(root, 'new.tsx')), /coral/);
  } finally { await rm(root, { recursive: true, force: true }); }
});
