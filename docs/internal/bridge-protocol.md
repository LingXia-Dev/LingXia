# LingXia Bridge Protocol

> **Audience**: framework developers and maintainers working on the Logic/Host ↔ View bridge.
> App-author usage (`setData`, streams, channels) lives in
> [`docs/skill/lxapp/bridge.md`](../skill/lxapp/bridge.md).

This document is the normative protocol specification for everything that crosses the bridge.
When a comment or implementation disagrees with it, this document wins. `MUST`, `MUST NOT`,
`SHOULD`, and `MAY` are normative.

## 1. Roles

```mermaid
flowchart LR
  View["View<br/>WebView document · or GPU View session"]
  Bridge["Bridge<br/>Rust protocol endpoint"]
  Host["Host<br/>Rust native handlers"]
  Logic["Logic<br/>JS runtime"]
  View <-->|messages| Bridge
  Bridge -->|"host.*"| Host
  Bridge <-->|everything else| Logic
```

| Role | Owns |
| --- | --- |
| **Host** | native capabilities, platform integration, process boundaries |
| **Bridge** | validation, routing, lifecycle, capability checks, direct View calls |
| **Logic** | page state, subscriptions, channels, JS-owned methods |
| **View** | rendering, user interaction, stream consumption |

Bridge is authoritative for validation and routing. State, subscriptions, and channels are
produced by Logic. View is authoritative for user input. Host handlers MAY answer requests and
produce streams directly; JS is not required between Host and View. A GPU View reaches Host
directly only for the navigation allowlist in section 4.

---

## 2. One Protocol, Two Transports

Every View speaks the same message families, routing rules, capability checks, and error codes
(sections 3 to 7), except that a GPU View's direct `host.*` calls are limited to an allowlist
(section 4). Otherwise only the transport encoding differs:

| Transport | View | Encoding | Trust Boundary |
| --- | --- | --- | --- |
| **WebView** | HTML document in a platform WebView | JSON frames over WebView messaging | Native page ownership + platform document provenance (section 8) |
| **GPU** | In-process GPU View session | Typed in-process messages (no JSON frames) | Same process; endpoint identity + connection generation (section 9) |

The renderer is fixed per lxapp at build time; a page cannot choose or negotiate its transport.

---

## 3. Message Families

| Family | Started by | Pattern | Data pushed by | Ended by |
| --- | --- | --- | --- | --- |
| **Notification** | View | `notify` | — | — |
| **Unary request** | View | `req → res` | Bridge | Bridge (`res`) |
| **Streaming request** | View | `req → event* → res` | Bridge (`event`) | Bridge (`res`) |
| **Channel** | View | `ch.open → ch.ack → ch.data* / ch.close` | both | either (`ch.close`) |
| **State replication** | Logic, via Bridge | `state.snapshot` / `state.patch` / `state.ack` | Bridge | — (lives with the page) |

Only the View sends `req`. Use state replication for durable, recoverable UI state; use `event`
and `ch.data` for transient or high-frequency payloads.

---

## 4. Routing and Capabilities

- `host.*` methods → Host registry (unary and streaming `req`, `notify`, and `ch.open`). From a
  GPU View only `host.navigation.setLeaveGuard`, `host.navigation.leave`, and
  `host.navigation.setTitle` go to Host directly; every other `host.*` call is rejected with
  `E_PERMISSION_DENIED` and must go through a Logic action.
- `surface.openPage` / `surface.openUrl` `req` → Logic's `lx.nav.go` with a `{ page }` (its
  `options.params` moved into the target) or `{ url }` target, resolving `null`. Any other
  `surface.*` name returns `BRIDGE_METHOD_NOT_FOUND`, never a page method.
- `nav.go` `req` → Logic's navigation for the calling page, resolving `null`; a target that is not
  an object fails with `BRIDGE_MALFORMED_MESSAGE`.
- A GPU page without Logic (`logic: false`) never connects (section 9). Its host answers in
  Logic's place:
  - `nav.go` to a `page`, `tab` or `back` target is followed natively, read as Logic reads it
    (one shared table of cases, `crates/lingxia-lxapp/src/host/link_targets.json`, runs against
    both) and moved through the same stack rules and navigation queue. `app`, `url` and
    `declared` targets need Logic's caller identity and are answered `E_NOT_SUPPORTED`; the View
    compiler already refuses them as literals in a `logic: false` lxapp (`VIEW_LINK`).
  - The three page-owned `host.navigation.*` routes above go through the Host registry exactly
    as from a page with Logic: the same allowlist, audience and calling-page admission, with the
    caller derived natively (the endpoint's page, the lxapp's session class). Any other `host.*`
    is `E_PERMISSION_DENIED`.
  - Page actions, other `req`s and `ch.open` are answered `E_NOT_SUPPORTED`, so nothing waits
    unsettled.
- Every other `req`, `notify`, and `ch.open` → Logic.

Every View-originated `req`, `notify`, and `ch.open` MUST carry `cap`, derived from the target
name (`method`, or `topic` for channels):

| Target name | `cap` |
| --- | --- |
| `host.*` | `host` |
| `state.*` | `state` |
| `xxx.yyy` | `xxx` |
| no dot | `page` |

A mismatch MUST be rejected. `cap` is a routing-consistency check, **not** authentication: a
correct `cap` MUST NOT satisfy a `CallerClass`, `RouteAudience`, or `AppScope` check. Native
derives caller identity exclusively from the owning lxapp session; `appid`, URL, `role`, `cap`, and
payload fields MUST NOT raise it.

---

## 5. Session Handshake (WebView)

Application traffic on WebView pages begins only after the v2 handshake (GPU Views connect
in-process as described in section 9):

| Step | Direction | Purpose |
| --- | --- | --- |
| `hello` | View → Bridge | advertise supported version (`[2]`) |
| `helloAck` | Bridge → View | confirm version `2` and session id |
| `ready` | Bridge → View | open application traffic |

```json
{ "v": 2, "kind": "hello", "nonce": "<nonce>", "role": "view", "protocolsSupported": [2] }
{ "v": 2, "kind": "helloAck", "nonce": "<nonce>", "protocol": 2, "sessionId": "<session-id>" }
{ "v": 2, "kind": "ready", "sessionId": "<session-id>" }
```

Normative rules:

- `hello` MUST advertise `[2]`; any other version fails closed before typed decoding.
- `helloAck` MUST match the nonce and version `2`; `ready` is ignored until a valid `helloAck` is
  accepted.
- View MUST queue application frames until `ready` (operation timeouts start on actual send);
  Bridge MUST reject premature frames with `BRIDGE_NOT_READY`.
- Handshake retries at most 3 times (10 s each); after failure, queued work rejects with
  `BRIDGE_HANDSHAKE_FAILED`.
- Unsupported versions, stale generations, subframes, and unproven transports fail closed and MUST
  NOT install a connection or reach dispatch.
- Navigation, reload, renderer loss, WebView replacement, and teardown MUST revoke the connection
  and its in-flight work; stale completions MUST NOT be delivered to a successor session.

---

## 6. Wire Frames (WebView, `v: 2`)

Every frame is a JSON object carrying `v: 2` and `kind`. `id` is opaque, unique among active
operations of the sender, and MUST NOT be reused before terminal completion. `seq` starts at `0`
and is monotonic per stream or channel direction; receivers MUST tolerate in-flight frames arriving
after `cancel` or `ch.close`.

### Requests
```json
{ "v": 2, "kind": "req", "id": "<req-id>", "method": "<method>", "params": {}, "cap": "page" }
{ "v": 2, "kind": "res", "id": "<id>", "ok": true, "result": {} }
{ "v": 2, "kind": "res", "id": "<id>", "ok": false, "error": { "code": "E_NOT_FOUND", "message": "...", "reason": "optional", "data": {} } }
{ "v": 2, "kind": "notify", "method": "<method>", "params": {}, "cap": "page" }
{ "v": 2, "kind": "cancel", "id": "<req-id>" }
{ "v": 2, "kind": "event", "id": "<req-or-sub-id>", "seq": 0, "payload": {} }
```
- `res` is terminal for unary/streaming requests (no `event` may follow). For subscriptions, `res`
  confirms establishment and events follow until close.
- `cancel` is best-effort; the initiator SHOULD still expect a terminal `res` (commonly
  `E_ABORT`). For a page action the host answers `E_ABORT` at once and aborts the `signal` of the
  `{ signal }` context the action took as its second argument; an `async *` action also gets
  `return()`. Logic work that ignores the signal runs on, and its result is dropped.
- A failed `res` carries `{ code, message, reason?, data? }`: `code` is always a string, `message`
  is English for a log, `reason` names the business case. Numeric codes never reach the wire.

### Channels
```json
{ "v": 2, "kind": "ch.open", "id": "<channel-id>", "topic": "<topic>", "params": {}, "cap": "page" }
{ "v": 2, "kind": "ch.ack", "id": "<channel-id>", "ok": true }
{ "v": 2, "kind": "ch.ack", "id": "<channel-id>", "ok": false, "error": { "code": "BRIDGE_TOPIC_NOT_FOUND", "message": "..." } }
{ "v": 2, "kind": "ch.data", "id": "<channel-id>", "seq": 0, "payload": {} }
{ "v": 2, "kind": "ch.close", "id": "<channel-id>" }
{ "v": 2, "kind": "ch.close", "id": "<channel-id>", "error": { "code": "E_ABORT", "message": "...", "reason": "optional", "data": {} } }
```
- After `ch.ack` with `ok: false`, no `ch.data` or `ch.close` is valid for that id.
- After sending `ch.close`, the sender MUST stop sending `ch.data` on that id.
- `ch.close` without `error` is a clean end; with `error` (the failed-`res` shape) the channel
  ended in failure. Every close event, in each runtime, is `{ error? }` carrying that object.

### State (WebView only)
```json
{ "v": 2, "kind": "state.snapshot", "scope": "page", "rev": 1, "state": {} }
{ "v": 2, "kind": "state.patch", "scope": "page", "baseRev": 1, "rev": 2, "ops": [], "ack": true }
{ "v": 2, "kind": "state.ack", "scope": "page", "rev": 2 }
```

---

## 7. State Replication Semantics

Logic owns page `data`. Writes produce monotonic revisions delivered as JSON Patches or full
snapshots. View applies in order and acknowledges; acknowledgement resolves `await page.flush()`
in Logic for all writes up to that revision.

- **WebView transport**: View subscribes once and receives `state.snapshot` followed by
  `state.patch`. A `baseRev` gap triggers a snapshot request (`state.getSnapshot`) while patches are
  discarded. `state.ack` is sent after DOM apply; Logic batches writes in a 16 ms window.
- **GPU transport**: State crosses in-process as typed snapshots or patch operations without JSON
  frames, `baseRev`, or a batch timer (writes within one Logic task coalesce at task end). The View
  replica signals either `Acked(rev)` (once the frame is committed for vsync, immediately if
  off-stack, or after a 250 ms fallback if no frame can render it) or `Resync` (prompting a full
  snapshot while dropping intervening patches). Platform render adapters carry no page state.

---

## 8. WebView Transport Security Contract

### Fail-closed ingress bounds

| Bound | Limit | On violation |
| --- | ---: | --- |
| Single WebView message | 64 KiB | Rejected before materializing payload (sender rejects with `BRIDGE_MESSAGE_TOO_LARGE`) |
| Native ingress queue | 1,024 frames, 1 MiB | New frames rejected; accepted frames preserve FIFO order |
| Document pre-ready outbox | 256 frames | Operation rejected with `BRIDGE_OUTBOX_FULL` |

- Ingress MUST use a bounded FIFO dispatcher (never a thread per message). After close, new frames
  are rejected and unadmitted queued frames are discarded.
- Ingress diagnostics MUST NOT log frame bodies, URLs, or session ids.

### Provenance, BFCache, and renderer loss
- Native MUST bind each WebView message to the owning page's committed document generation and
  top-level frame proof wherever the platform supports it; subframes and stale generations MUST NOT
  bind. Generation-bound outbound delivery MUST NOT degrade to an unguarded script-eval fallback.
- History/BFCache restoration without a fresh navigation commit MUST clear the committed
  generation so restored documents stay unbound until a fresh commit.
- Renderer termination, navigation, reload, and teardown MUST clear the committed generation and
  revoke old message ports before notifying upper layers.

---

## 9. GPU In-Process Transport

- The View session runs in the host process; nothing crosses a WebView, so JSON framing, message
  size caps, and WebView provenance proofs do not apply.
- **Connection**: Logic binds a connection generation and initiates an in-process connect; the View
  worker resets, arms its actions, and replies `Connected` to mark the bridge ready. Every
  subsequent message in both directions is admitted only for the active endpoint and generation,
  re-checked at delivery.
- **No Logic**: a page whose lxapp has `logic: false` never connects. Its View and host talk on
  generation 0 (`GpuViewGeneration::UNCONNECTED`), which no connection is ever issued. The
  endpoint records at creation that its page has no Logic and admits generation 0 only then,
  only while it never connected and is not disposed; the lxapp admits it only for the attached
  endpoint. Host work for that View is held by a bridge connection of the host's own, cancelled
  on page departure and endpoint teardown and ticketed afresh when the View is reloaded. Because
  generation 0 never changes and a View runtime numbers its request ids from the start again
  after a reload or hot swap, the View host stamps every id it hands over with its isolate,
  a process-unique number, and drops an answer stamped for another isolate: a late answer
  settles nothing in the runtime that replaced the asker.
- **Ordering**: Logic → View replies, stream events, channel frames, and requests apply on the View
  worker in order with state writes. View → Logic requests, cancels, and channel frames enqueue
  directly onto Logic (where each action runs as its own context task, never blocking the worker
  message pump).
- **Handler failures**: a View event handler that throws or rejects also sends `HandlerFailure`
  (`prop`, `testId`, `action`, error `name` and `message`). It is fire-and-forget, admitted like
  any View → Logic message, and Logic hands it to the page, which reports it to `App.onError` as a
  `viewHandler` source. WebView documents have no equivalent.

---

## 10. Error Codes

A call's own failure carries an `E_*` code from `lingxia-error` (`E_TIMEOUT` when it timed out,
`E_ABORT` when canceled, `E_INTERNAL` for an unexpected failure). A Logic handler's throw keeps
its `code`, `reason` and `data` only when it is an instance of the runtime's `LxError` class. A
rethrown Web abort (an error named `AbortError` or `TimeoutError`, as `fetch` rejects with) crosses
as `E_ABORT` or `E_TIMEOUT`. Any other value, an object with its own `code` field included, crosses
as `E_INTERNAL`. The `BRIDGE_*`
codes are transport-only and MUST NOT be removed or redefined:

| Code | Meaning |
| --- | --- |
| `BRIDGE_NOT_READY` | handshake not complete |
| `BRIDGE_PROTOCOL_MISMATCH` | unsupported protocol version |
| `BRIDGE_HANDSHAKE_FAILED` | handshake failed |
| `BRIDGE_MALFORMED_MESSAGE` | invalid frame |
| `BRIDGE_MESSAGE_TOO_LARGE` | frame exceeds 64 KiB bound |
| `BRIDGE_METHOD_NOT_FOUND` | request method missing |
| `BRIDGE_TOPIC_NOT_FOUND` | channel topic missing |
| `BRIDGE_CAPABILITY_DENIED` | capability check failed |
| `BRIDGE_OUTBOX_FULL` | sender pre-ready outbox overflow |
| `BRIDGE_STREAM_OVERFLOW` | stream buffer overflow |
| `BRIDGE_STREAM_CLOSED` | operation on a closed stream or channel |

---

## 11. Page Action Mapping

Generated View action bindings map Logic page methods to protocol families:
- Returning a value or `Promise` → unary `req` (no bridge deadline; settles when Logic settles or
  rejects on transport reset).
- Returning an `AsyncIterable` / `AsyncGenerator` → streaming `req`.
- Calls made before the page's first state are held; calls rejected with `BRIDGE_NOT_READY` after
  the document's session ends are dropped unsettled.
