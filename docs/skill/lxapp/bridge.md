# Bridge

How View and Logic exchange data: page state, streams, and channels. The page
model itself is in [Lxapp pages](./guide.md).

## Three primitives

| Primitive | Direction | Transport | Use for |
|---|---|---|---|
| **State** (`page.update`) | Logic → View | Diff, batched | Durable page state that outlives a stream or channel: lists, flags, final results |
| **Stream** (`yield`) | Logic → View | Payload as sent, immediate, ordered | One View-started operation with incremental output: tokens, progress |
| **Channel** (`ch.send`) | both | Payload as sent, immediate | Long-lived sessions: live sync, collaboration |

Never push per-chunk or per-event data with `page.update`. Logic subscribes to
external systems itself and surfaces results through `page.update`; View never
gets subscription APIs.

Payloads, params and results cross as JSON, by one rule for a call, `useRead`
and `useChannel`: an `undefined` field is left out, so `{ q: text || undefined }`
is `{}`. An action whose payload is not JSON (a `Date`, `Map`, class instance)
is a type error where the View calls it; send a timestamp. A missing result,
an `async *` return included, arrives as `null`.

## State

```ts
// pages/counter/index.ts
export default definePage({
  data: { count: 0, profile: { name: '' } },
  setup: page => ({
    actions: {
      increment() { page.update(d => { d.count += 1; }); },
      rename(name: string) { page.update(d => { d.profile.name = name; }); },
    },
  }),
});
```

- `page.data` is read-only. `page.update` runs the recipe on a copy and sends
  the View only what changed, at any depth.
- `page.set({ saving: false })` replaces whole keys. Omit unchanged keys.
  Assigning `undefined` throws. Remove an optional key with `page.update(d => { delete d.item })`.
  A helper in `logic/` takes `PageLike<Data>` (`data`, `set`, `update`) from `@lingxia/logic`.
- The call is synchronous; replication is asynchronous. `await page.flush()`
  waits until the View has everything written so far.

Resource hooks in a View page take the action itself, e.g. `useRead(actions.find, id ? { params: id } : { enabled: false })`.
Pass it through a component as `View['actions']['find']` or `CallAction<[id: string], User>`. A wrapper loses the action identity.

## Canceled calls

Pass cancellation options second in View calls and `run`: `actions.search(q, { signal })` or
`actions.refresh(undefined, { signal })`. Without options, use `actions.refresh()`.

Every action gets `{ signal }: ActionContext` after its payload; it aborts when the View cancels the
call (`useRead` re-reading, `useAction().cancel()`, the call's own `signal`, an unmount). The View's
call has already rejected, so the action's result goes nowhere: pass `signal` to `fetch` and `lx.*`,
and check it before writing to `page` or a store, or a stale answer overwrites a newer one.

```ts
async search(query: string, { signal }: ActionContext) {
  const res = await fetch(`${API}/search?q=${query}`, { signal });
  const hits = await res.json();
  if (!signal.aborted) page.set({ hits });
},
async clear(_: void, { signal }: ActionContext) {},  // no payload: the first parameter is `void`
```

## Stream

A View-started operation that yields chunks and ends: `request → events* →
done`.

### Generator form

An `async *` action is a stream; each `yield` is a chunk, `return` ends
it, and `finally` runs on cancel.

```ts
export default definePage({
  data: { messages: [] as Message[], isStreaming: false },
  setup: page => ({
    actions: {
      async *onSend(params: { text: string }) {
        page.update(d => { d.isStreaming = true; });
        let text = '';
        try {
          for await (const chunk of chatStream(params.text)) {
            if (chunk.type === 'token') text += chunk.token;
            yield chunk;
          }
        } finally {
          page.update(d => {
            d.messages.push({ role: 'assistant', content: text });
            d.isStreaming = false;
          });
        }
      },
    },
  }),
});
```

### Streaming with `useAction`

The same hook in a View page and in React (there `useState` holds `reply`):

```tsx
const reply = useLocal('');
const chat = useAction(actions.onSend, {
  onData: (chunk) => { if (chunk.type === 'token') reply.set((text) => text + chunk.token); },
});

await chat.run({ text: input }); // cancels a running one; resolves { ok, value: return } or { ok: false, error }
// chat.status: 'idle' | 'pending' | 'streaming' | 'done' | 'canceled' | 'failed'
// chat.result (once 'done'), chat.error (once 'failed'), chat.cancel()
```

Without `onData`, `chat.value` is the latest item (re-renders per item); with it there is no `value`.
A thrown generator ends with `status: 'failed'` and `error`; `cancel()` ends with `'canceled'`.
`useRead(actions.summary, { params })` starts a stream from render instead, for an action safe to call again.

## Channel

A long-lived, two-way session opened by the View. The handler receives a
`PageChannel` from `@lingxia/logic` as its second parameter:

```ts
actions: {
  syncSession(params: { sessionId: string }, ch: PageChannel) {
    const session = openSession(params.sessionId);
    ch.send({ type: 'init', state: session.state });
    session.onUpdate((update) => ch.send({ type: 'update', update }));
    ch.onData((msg) => {
      if (msg.type === 'op') ch.send({ type: 'ack', rev: session.apply(msg.op) });
    });
    ch.closed.then(() => session.release());
  },
},
```

`ch.closed` settles once, when either side closes, with `{ error? }`; it never rejects.
`send` after the close throws `BRIDGE_STREAM_CLOSED`.

Carry several message types over one channel as a discriminated union.

### `useChannel`

```tsx
const session = useChannel(actions.syncSession, {
  params: { sessionId: 'doc-123' },
  onData: (msg) => { if (msg.type === 'update') applyUpdate(msg.update); },
});

// session.send(msg), session.close(), session.connect(), session.error,
// session.status: 'closed' | 'connecting' | 'connected' | 'failed'
// session.value: latest message, only without onData
```

It opens on mount and reopens when `params` change; `connect()` opens it again
after `close()` or a failure. `send` throws `BRIDGE_STREAM_CLOSED` while disconnected. A handler whose
payload is required needs `params` (a type error otherwise). New `params` start a new session:
`value` and `error` read `null` until its own message. Only a `(params, channel)` action opens one;
a View component handed one types it `ChannelAction<Params, Receive, Send>` from `@lingxia/view`.

## Errors

Every call a page makes (an action, a stream, a channel, a native route) fails
with one shape, `LxError` (`{ code, message, reason?, data? }`), in a View or a WebView page; branch on
`code` and `reason`, never on `message` (English, for a log).

In an action, stream or channel handler, `throw new LxError(message, { code: 'E_NOT_FOUND', data })`
reaches the View with that `code` and `data`; a rethrown `AbortError`/`TimeoutError` (a `fetch` with a
`signal`) arrives as `E_ABORT`/`E_TIMEOUT`; any other throw arrives as `E_INTERNAL`.
A page narrows a caught rejection with `isLxError(e, 'E_NOT_FOUND')` (from `@lingxia/view`, or
`@lingxia/webview/react`), never `instanceof`.

An app's own code is upper snake case without an `E_`, `BRIDGE_` or `VIEW_` prefix (those are
LingXia's). Declare it, with its `data`, in `definePage`, and the hooks' `error` (and `run()`'s outcome)
carry it: `isLxError(error, code)` then types `data`, and a code the page cannot fail with is a type
error. A caught rejection stays untyped.

```ts
// index.ts
export default definePage({
  errors: type<{ OUT_OF_STOCK: { sku: string } }>(),
  actions: {
    async buy(sku: string) {
      throw new LxError('out of stock', { code: 'OUT_OF_STOCK', data: { sku } });
    },
  },
});
// View: useView<typeof page>() (WebView) or View<typeof page> (View page)
const buy = useAction(actions.buy);
if (buy.status === 'failed' && isLxError(buy.error, 'OUT_OF_STOCK')) buy.error.data.sku; // string
```

| Code | Meaning |
|---|---|
| `E_ABORT` | stream or request was canceled |
| `BRIDGE_METHOD_NOT_FOUND` | method name doesn't match any Logic handler |
| `BRIDGE_TOPIC_NOT_FOUND` | channel topic not registered |
| `E_TIMEOUT` | request timed out |
| `BRIDGE_MESSAGE_TOO_LARGE` | WebView pages: a message over 64 KiB — split it, or move the bulk through a file or a stream |
| `E_INTERNAL` | unexpected error in Logic or Bridge |
| any other code | the Logic handler's own failure, e.g. `E_NOT_FOUND` or a declared app code |

The hooks report the same shape in `error`: check `chat.error` once
`status` is `'failed'`, and `session.error` once its `status` is `'failed'`. In a View page, a hook
failure the View raised itself is `E_INTERNAL`, with its `VIEW_*` code in `data`.
