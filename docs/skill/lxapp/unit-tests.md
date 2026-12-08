# Unit tests in Node

[`lxdev test`](./testing.md) is for behaviour that needs the app running. Pure
helpers are plain TypeScript: test them with a Node runner (`node --test`,
vitest). A page's Logic and a GPU View component also run in Node; roles,
names, layout and real input need a device. Options and results are documented
on the `@lingxia/logic/testing` and `@lingxia/view/testing` declarations.

Name tests `*.test.ts`: `node --experimental-strip-types --test` runs them on
Node 22.6 or later (a scaffold's `engines.node`). Node strips types but runs no
JSX, so render a page by path rather than writing `.test.tsx`; for JSX in a
test, use tsx or Vitest.

## Logic: `mount`

```ts
import { mount, createLxMock } from '@lingxia/logic/testing';
import page from '../pages/notes/index';

const lx = createLxMock({ pick: { file: async () => ({ status: 'ok', file }) } });
const notes = await mount(page, { params: { id: '1' }, lx });
await notes.actions.add({ title: 'Groceries' });
assert.equal(notes.data.items.length, 1);
await notes.unmount();
```

- An `lx` member you did not give rejects `E_NOT_SUPPORTED`. A mock fails as
  the host does: `throw new LxError('denied', { code: 'E_PERMISSION_DENIED' })`.
  Pages mounted at once share one `lx`.
- `unmount()` aborts `page.signal` and runs `onUnload`. A timer the page left
  running rejects it, naming where it started: use `page.every`/`page.after`,
  or stop it when `page.signal` aborts.
- Page timers run on the mount's clock: `await notes.advance(ms)` runs what is
  due; `hide()`/`show()` pause and resume `every`.
- A hook or page timer that fails unhandled lands in `notes.failures` and makes
  `unmount` reject; pass `unhandled: 'allow'` to assert them.
- `liveValue(initial)` is a `Live` to give `createLxMock`; its `set` plays the
  host reporting a change. `notes.env` is one for `page.env`: start it with
  `mount(page, { env })`, change it with `notes.env.set(...)`.
- `await notes.refresh()` is a pull to refresh. `await using notes = await mount(…)`
  unmounts at the end of the scope.

## GPU View: `render`

```js
import { render, textOf } from '@lingxia/view/testing';

const screen = await render('tests/counter.page.tsx', { data: { label: 'Taps' } });
screen.press(screen.getByTestId('inc'));   // fires onClick, re-renders
assert.equal(textOf(screen.getByTestId('value')), 'Taps: 1');
```

`render(page, view)` compiles the page and runs it on the real View runtime,
with a phone `env` you can override. Query by test id, text or the props you
wrote; every element event has a screen method (`press`, `type`, `toggle`,
`select`, `slide`, `escape`, `pointer`, `pinch`, `wheel`, …), which calls the
handler directly: gesture arbitration is native. Event fields are the handler's:
`press(node, { detail: 2, shiftKey: true })`, `wheel(node, { …, deltaY })`, `pinch(node, { …, panX })`.

- Theme steps (`p-4`, `text-sm`) reach the wire as `[slot, times, plus]`;
  `points(props)`, or `render(page, view, { points: true })` for every node,
  resolves them to numbers under the built-in pack.
- Compiled pages are cached in `.lingxia/cache/view-test`, rebuilt when a file they read
  changes; `LINGXIA_VIEW_TEST_CACHE=off` builds every time.
- A page using `t` reads the project's `.lingxia/i18n/build`; run `lingxia gen` first
  (a project with `i18n/` and no build fails `render`).
- `render(page, { now })` pins the clock `useNow` and event `timeStamp`s read; only
  `screen.advance(ms)` moves it, running each `useTimer`/`useEvery` at its own
  time.
- `render(page, { actions: { load: async params => … }, channels: { feed(channel, params) { … } } })`
  serves the page's actions (`async function*` streams) and `useChannel`; `await screen.settle()`
  after a step lets the answers and frames run.
- `screen.lastRender()` gives `{ nodes, components }`: wire nodes sent and
  component functions called, reused subtrees not counted; bound it to pin a
  list's cost.
- `screen.hold(node, ms)` holds a `<button repeat>`: a press, one every 100 ms
  for `ms` on the same clock, then the release.

## WebView View: `mockView`

Test a React or HTML page's View with Testing Library in jsdom: `mockView` makes
`useView`/`getView` return your data and actions that record each call.

```tsx
// @vitest-environment jsdom
import { render, screen, fireEvent } from '@testing-library/react';
import { afterEach, expect, test } from 'vitest';
import { mockView } from '@lingxia/webview/testing';
import type page from '../pages/cart/index.ts';
import { Cart } from '../pages/cart/index.tsx'; // its button calls actions.checkout({ total })

let view: ReturnType<typeof mockView>;
afterEach(() => view.restore());

test('checkout sends the cart once', async () => {
  view = mockView<typeof page>({
    data: { items: [{ id: 'a', title: 'Milk' }], total: 3 },
    actions: { checkout: async () => ({ orderId: '42' }) },
  });
  render(<Cart />);
  fireEvent.click(screen.getByRole('button', { name: 'Checkout' }));
  expect(view.calls).toEqual([{ action: 'checkout', payload: { total: 3 } }]);
  view.set({ items: [] });               // as Logic's page.set; the View re-renders
  expect(await screen.findByText('Your cart is empty')).toBeTruthy();
});
```

An action with no stand-in resolves `undefined`; call `restore()` after each test.
