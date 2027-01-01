# Unit tests in Node

[`lxdev test`](./testing.md) is for behaviour that needs the app running. Pure
helpers are plain TypeScript: test them with a Node runner (`node --test`,
vitest). A page's Logic and a View page's component also run in Node; layout
and real input need a device. Options and results are documented
on the `@lingxia/logic/testing` and `@lingxia/view/testing` declarations.

Name tests `*.test.ts`: `node --experimental-strip-types --test` runs them on
Node 22.12 or later (a scaffold's `engines.node`). Node strips types but runs no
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
- `mount(page, { visible: false })` is a preloaded tab: only `setup` runs, and
  the first `show()` runs `onLoad`, `onShow`, `onReady`. `focused: false` opens
  it in an unfocused window; `setFocused` changes it.
- `await notes.giveParams({ id: '2' })` plays a tab switch, a `reuse` or a
  notification with params: `onParams` runs.
- A hook or page timer that fails unhandled lands in `notes.failures` and makes
  `unmount` reject; pass `unhandled: 'allow'` to assert them.
- `liveValue(initial)` is a `Live` to give `createLxMock`; its `set` plays the
  host reporting a change. `notes.env` is one for `page.env`: start it with
  `mount(page, { env })`, change it with `notes.env.set(...)`.
- An action gets `{ signal }` second unless the test passes one: `notes.actions.search('tea', { signal })`
  then `controller.abort()` plays the View canceling it.
- `await notes.refresh()` is a pull to refresh; it rejects `E_INVALID_STATE` on a page without `onRefresh`. `await using notes = await mount(…)`
  unmounts at the end of the scope.

## View pages: `render`

```js
import { render } from '@lingxia/view/testing';

const screen = await render('tests/counter.page.tsx', { data: { label: 'Taps' } });
screen.click(screen.getByRole('button', { name: 'Add' }));   // onClick, draws what it set
assert.equal(screen.getByTestId('value').text, 'Taps: 1');
screen.fill(screen.getByRole('textbox', { name: 'Note' }), 'hi');
```

`render(page, view)` compiles the page and runs it on the real View runtime,
with a phone `env` you can override. Find elements with `getByRole(role, { name, selected })`,
`getByText`, `getByTestId` (`queryBy*` → null, `getAllBy*`): roles and names are the
screen reader's, as `t.app.view.getByRole` sees them. An element reads `role`, `name`, `text`,
`value`, `checked`, `disabled`, `expanded`, `selected` from the current render.
Verbs are the device tests': `click`, `fill` (replace), `type` (per character), `press(el, key)`,
`selectOption`; plus `toggle`, `slide`, `submit`, `focus`, `paste`, `pointer`, `pinch`, `wheel`,
`escape`, …, which call the handler directly: gesture arbitration is native. Event fields are the
handler's: `click(el, { detail: 2, shiftKey: true })`, `wheel(el, { …, deltaY })`, `pinch(el, { …, panX })`.
A step whose handler sets no cell draws nothing, as on a device.

- Compiled pages are cached in `.lingxia/cache/view-test`, rebuilt when a file they read
  changes; `LINGXIA_VIEW_TEST_CACHE=off` builds every time.
- A page using `t` reads the project's `.lingxia/i18n/build`; run `lingxia gen` first
  (a project with `i18n/` and no build fails `render`).
- `render(page, { now })` pins the clock `useNow` and event `timeStamp`s read; only
  `screen.advance(ms)` moves it, running each `useTimer`/`useEvery` at its own
  time.
- `render(page, { actions: { load: async params => … }, channels: { feed(params, channel) { … } } })`
  serves the page's actions (`async function*` streams; each also gets `{ signal }`, aborted when the
  page cancels) and `useChannel`; `await screen.settle()`
  after a step lets the answers and frames run.
- `screen.hold(el, ms)` holds a `<button repeat>`: a press, one every 100 ms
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
