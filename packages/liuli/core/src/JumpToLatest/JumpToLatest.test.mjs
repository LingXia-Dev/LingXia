import { test } from 'node:test';
import assert from 'node:assert/strict';
import { textOf } from '@lingxia/view/testing/wire';
import { renderExample, renderPage } from '../testing/harness.mjs';
// Wire props arrive decoded since ABI 2, built in the page's realm; this copies them into the test's.
const wire = value => value === undefined ? undefined : JSON.parse(JSON.stringify(value));

const edge = (screen, at, reason = 'scroll', which = 'end') =>
  screen.fire(screen.getByTestId('messages'), 'scrollEdgeAction', JSON.stringify({ edge: which, at, reason }));
const anchor = screen => wire(screen.getByTestId('messages').props.listAnchor);
const latest = screen => screen.queryAll(node => node.testId === 'latest')[0] ?? null;

test('Follow: the List follows by its own anchor="end"; at the end there is no button', async () => {
  const screen = await renderExample('JumpToLatest/JumpToLatest', 'Follow');
  assert.equal(anchor(screen), 'end');
  assert.equal(latest(screen), null);
  screen.press(screen.getByTestId('arrive'));
  assert.equal(anchor(screen), 'end');
  assert.equal(latest(screen), null);
});

test('Follow: away from the end the button counts arrivals; pressing it goes to the end', async () => {
  const screen = await renderExample('JumpToLatest/JumpToLatest', 'Follow');
  edge(screen, false);
  assert.equal(screen.getByTestId('latest').props.ariaLabel, 'Jump to the latest message');
  screen.press(screen.getByTestId('arrive'));
  screen.press(screen.getByTestId('arrive'));
  assert.equal(anchor(screen), 'end', 'the anchor never changes, so the reader stays where they are');
  assert.equal(screen.getByTestId('latest').props.ariaLabel, 'Jump to the latest message, 2 new');
  assert.equal(textOf(screen.getByTestId('latest')), '2');
  screen.press(screen.getByTestId('latest'));
  const { seq, ...request } = wire(screen.getByTestId('messages').props.listScroll);
  assert.deepEqual(request, { end: true }, 'it asks the List for its end');
  assert.ok(Number.isSafeInteger(seq));
  edge(screen, true, 'layout');
  assert.equal(latest(screen), null);
});

test('Follow: the end edge decides, whatever its reason', async () => {
  const screen = await renderExample('JumpToLatest/JumpToLatest', 'Follow');
  edge(screen, false, 'layout');
  assert.ok(latest(screen), 'away from the end by layout shows the button');
  edge(screen, true, 'layout');
  assert.equal(latest(screen), null, 'back at the end by layout hides it');
});

// A conversation page over the hook, with buttons for what its tests do. `unread` is JumpToLatest's `count`.
const conversation = (start, { unread } = {}) => renderPage(`
  import { List, useLocal } from '@lingxia/view';
  import { JumpToLatest, useFollowLatest } from '@liulidesign/core/JumpToLatest';
  const loading = Promise.resolve('older rows');
  function Page() {
    const rows = useLocal(${JSON.stringify(start)});
    const heard = useLocal([]);
    const received = useLocal(null);
    const scroll = useFollowLatest(rows.value, row => row, {
      scrollEdgeAction: event => { heard.set([...heard.value, event.edge + ':' + event.at]); return loading; },
    });
    return <view>
      {rows.value.length > 0 && <List {...scroll.list} data-testid="messages" renderItem={row => <text>{row}</text>} />}
      <JumpToLatest scroll={scroll} count={${unread}} data-testid="latest" />
      <button data-testid="arrive" onClick={() => rows.set([...rows.value, 'n' + rows.value.length])}>Arrive</button>
      <button data-testid="older" onClick={() => rows.set(['o' + rows.value.length, ...rows.value])}>Older</button>
      <button data-testid="evict" onClick={() => rows.set(rows.value.slice(3))}>Evict</button>
      <button data-testid="clear" onClick={() => rows.set([])}>Clear</button>
      <button data-testid="load" onClick={() => received.set(scroll.list.scrollEdgeAction({ edge: 'start', at: true, reason: 'scroll' }) === loading)}>Load</button>
      <text data-testid="state">{JSON.stringify({ count: rows.value.length, atEnd: scroll.atEnd, unseen: scroll.unseen, anchor: scroll.list.anchor, heard: heard.value, received: received.value })}</text>
    </view>;
  }
  export function render() { return <page><Page /></page>; }
`);
const stateOf = screen => JSON.parse(screen.getByTestId('state').text);

test('older rows above and the oldest dropped leave the anchor "end" and the count of new rows', async () => {
  const screen = await conversation(['a', 'b', 'c', 'd', 'e']);
  edge(screen, false);
  screen.press(screen.getByTestId('arrive'));
  screen.press(screen.getByTestId('older'));
  screen.press(screen.getByTestId('evict'));
  const { atEnd, unseen, anchor: held } = stateOf(screen);
  assert.deepEqual([atEnd, unseen, held, anchor(screen)], [false, 1, 'end', 'end']);
});

test('the row the reader saw gone from the start, every row counts as new', async () => {
  const screen = await conversation(['a', 'b', 'c']);
  edge(screen, false);
  screen.press(screen.getByTestId('arrive'));
  screen.press(screen.getByTestId('arrive'));
  screen.press(screen.getByTestId('evict'));
  assert.deepEqual([stateOf(screen).unseen, stateOf(screen).count], [2, 2], 'c is gone: every row left is new');
});

test('emptied while the reader is further up, it is at its end and shows no button', async () => {
  const screen = await conversation(['a', 'b', 'c']);
  edge(screen, false);
  assert.ok(latest(screen));
  screen.press(screen.getByTestId('clear'));
  assert.deepEqual([stateOf(screen).atEnd, stateOf(screen).unseen], [true, 0]);
  assert.equal(latest(screen), null);
});

test('the option hears start and end edges, and what it returns is what the List gets', async () => {
  const screen = await conversation(['a', 'b', 'c']);
  edge(screen, true, 'layout', 'start');
  edge(screen, false);
  assert.deepEqual(stateOf(screen).heard, ['start:true', 'end:false']);
  screen.press(screen.getByTestId('load'));
  assert.equal(stateOf(screen).received, true);
});

test('JumpToLatest count stands for the unseen rows on the badge and in the name', async () => {
  const screen = await conversation(['a', 'b', 'c'], { unread: 7 });
  edge(screen, false);
  screen.press(screen.getByTestId('arrive'));
  assert.equal(stateOf(screen).unseen, 1);
  assert.equal(screen.getByTestId('latest').props.ariaLabel, 'Jump to the latest message, 7 new');
  assert.equal(textOf(screen.getByTestId('latest')), '7');
});

test('jumpToLatest passes its glide to scrollToEnd', async () => {
  const screen = await renderPage(`
    import { List } from '@lingxia/view';
    import { useFollowLatest } from '@liulidesign/core/JumpToLatest';
    function Page() {
      const scroll = useFollowLatest(['a', 'b', 'c'], row => row);
      return <view>
        <List {...scroll.list} data-testid="messages" renderItem={row => <text>{row}</text>} />
        <button data-testid="jump" onClick={() => scroll.jumpToLatest({ durationMs: 240 })}>Jump</button>
      </view>;
    }
    export function render() { return <page><Page /></page>; }
  `);
  screen.press(screen.getByTestId('jump'));
  const { seq, ...request } = wire(screen.getByTestId('messages').props.listScroll);
  assert.deepEqual(request, { end: true, durationMs: 240 });
});

test('shown, the button lies over the List out of the flow, so showing it never moves the List', async () => {
  const screen = await renderPage(`
    import { List } from '@lingxia/view';
    import { JumpToLatest, useFollowLatest } from '@liulidesign/core/JumpToLatest';
    function Page() {
      const scroll = useFollowLatest(['a', 'b', 'c'], row => row);
      return <view className="min-h-0 grow basis-0" data-testid="box">
        <List {...scroll.list} className="min-h-0 grow basis-0 py-2" data-testid="messages" renderItem={row => <text>{row}</text>} />
        <JumpToLatest scroll={scroll} data-testid="latest" />
      </view>;
    }
    export function render() { return <page><Page /></page>; }
  `);
  // Its props but the handler handles, renumbered each render.
  const list = () => Object.fromEntries(Object.entries(wire(screen.getByTestId('messages').props)).filter(([key]) => !/^on[A-Z]|scrollEdgeAction/.test(key)));
  const pinned = list();
  edge(screen, false, 'layout');
  assert.equal(latest(screen).props.position, 'absolute');
  assert.deepEqual(list(), pinned, 'the List is laid out as before');
  edge(screen, true, 'layout');
  assert.equal(latest(screen), null);
  assert.deepEqual(list(), pinned);
});
