import { test } from 'node:test';
import assert from 'node:assert/strict';
import { textOf } from '@lingxia/view/testing/wire';
import { renderExample, renderPage } from '../testing/harness.mjs';
// Wire props arrive decoded since ABI 2, built in the page's realm; this copies them into the test's.
const wire = value => JSON.parse(typeof value === 'string' ? value : JSON.stringify(value));

const edge = (screen, at) => screen.fire(screen.getByTestId('messages'), 'scrollEdgeAction', JSON.stringify({ edge: 'end', at }));
const anchor = screen => wire(screen.getByTestId('messages').props.listAnchor);
// The List moves whenever the anchor it is given changes.
const place = screen => JSON.stringify(anchor(screen));

test('Follow: at the newest message there is no button, and each new message moves the anchor', async () => {
  const screen = await renderExample('JumpToLatest/JumpToLatest', 'Follow');
  assert.throws(() => screen.getByTestId('latest'));
  const before = place(screen);
  screen.press(screen.getByTestId('arrive'));
  assert.notEqual(place(screen), before, 'the List follows');
});

test('Follow: reading further up shows the button and counts what arrives without moving; pressing it goes back', async () => {
  const screen = await renderExample('JumpToLatest/JumpToLatest', 'Follow');
  edge(screen, false);
  assert.equal(screen.getByTestId('latest').props.ariaLabel, 'Jump to the latest message');
  const [held, heldAt] = [place(screen), anchor(screen).index];
  screen.press(screen.getByTestId('arrive'));
  screen.press(screen.getByTestId('arrive'));
  assert.deepEqual([place(screen), anchor(screen).index], [held, heldAt], 'the reader stays where they are');
  assert.equal(screen.getByTestId('latest').props.ariaLabel, 'Jump to the latest message, 2 new');
  assert.equal(textOf(screen.getByTestId('latest')), '2');
  screen.press(screen.getByTestId('latest'));
  assert.notEqual(place(screen), held, 'the List goes to the newest message');
  assert.equal(anchor(screen).index, heldAt + 2);
  edge(screen, true);
  assert.throws(() => screen.getByTestId('latest'));
});

test('an empty conversation gives the List no anchor, and rows that shrink under a reader further up keep it on the last row', async () => {
  const screen = await renderPage(`
    import { useLocal } from '@lingxia/view';
    import { useFollowLatest } from '@liulidesign/core/JumpToLatest';
    function Page() {
      const rows = useLocal([]);
      const scroll = useFollowLatest(rows.value, row => row);
      return <view>
        <button data-testid="fill" onClick={() => rows.set(['a', 'b', 'c', 'd', 'e'])}>Fill</button>
        <button data-testid="up" onClick={() => scroll.scrollEdgeAction({ edge: 'end', at: false })}>Up</button>
        <button data-testid="swap" onClick={() => rows.set(['x', 'y'])}>Swap</button>
        <text data-testid="anchor">{JSON.stringify(scroll.anchor ?? null)}</text>
      </view>;
    }
    export function render() { return <page><Page /></page>; }
  `);
  const anchor = () => JSON.parse(screen.getByTestId('anchor').text);
  assert.equal(anchor(), null);
  screen.press(screen.getByTestId('fill'));
  assert.equal(anchor().index, 4);
  screen.press(screen.getByTestId('up'));
  screen.press(screen.getByTestId('swap'));
  assert.equal(anchor().index, 1);
});
