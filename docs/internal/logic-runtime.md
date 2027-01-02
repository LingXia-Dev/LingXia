# Logic Runtime and Worker Pool

> **Audience**: framework developers and maintainers working on the Logic JS runtime, worker
> scheduling, teardown, extension registration, or cross-cutting Logic contracts. Authorization
> rules live in [`trusted-control-plane.md`](trusted-control-plane.md); page lifecycle lives in
> [`webview-lifecycle.md`](webview-lifecycle.md).

## 1. Mental Model

Every Logic-enabled lxapp runs its business logic inside an isolated JS context hosted on a
dedicated Rust worker pool, completely decoupled from UI rendering threads. Views never execute
Logic code directly; all state mutations, platform API calls, and lifecycle events cross a
message-passing boundary into the owning worker.

```mermaid
flowchart LR
  Host["Host / Bridge / UI"] -->|"Service messages\n(keyed by LxApp instance)"| Pool["Logic Worker Pool\n(dedicated executor thread)"]
  Pool -->|"1:1 assignment"| Worker["Rong JS Worker\n(single-threaded JS context)"]
  Worker -->|"Spawned async tasks\n(off the message pump)"| UserJS["App & Page Logic\n(App / Page / lx.*)"]
  UserJS -->|"setData / bridge replies"| Host
```

---

## 2. Engine Pinning and No-JS Builds

Each platform pins a single JS engine and TLS backend at compile time so behavior and binary
footprint stay predictable:

| Platform | JS Engine | Why |
| --- | --- | --- |
| Apple (`ios`, `macos`) | System JavaScriptCore | Zero engine binary size, native `Intl`, platform-tuned JIT/memory |
| HarmonyOS | JSVM | Platform-native JS runtime (V8 without ICU; rong supplies `Intl`) |
| Android / Windows / desktop fallback | QuickJS | Portable, small footprint, deterministic embedder control |

- **No-JS builds**: hosts compiled without JS app-service support still run bridge handshakes and
  state plumbing for `logic: false` pages; only Logic-enabled operations fail as unsupported.
- **Built-in Rong modules**: every requested built-in module must match a compiled Cargo feature
  (fail-fast at startup). Shell/command execution is never compiled or exposed, and
  `globalThis.Rong` is sealed and frozen **before** any extensions or app code run. `Rong` stays
  for host extensions; apps use `lx.network.sse`, which builds on `Rong.SSE`.
- **Network guard**. Before module initialization the worker installs `LxAppCtx` on its JS
  thread. Its `runtime_guard()` gives `fetch` and SSE the same instance guard as transfers.
  Guarded SSE skips the process-wide proxy.
  Logic enables no `worker`, `redis` or `s3` module. The host pool starts its own threads.

---

## 3. Worker Pool and Message Pump Discipline

Because JS contexts are single-threaded, the Logic worker pool runs on a dedicated executor OS
thread hosting a shared set of Rong workers.

- **Instance-keyed routing**: worker assignments key on live lxapp instance identity rather than
  `appid`. When an app restarts, the new instance gets a fresh assignment so late messages from the
  old session cannot land on the new one.
- **Creation ordering**: app-service creation is enqueued under the assignment lock before
  publishing the active mapping, preventing concurrent page creation from overtaking app bootstrap.
- **Never block the pump on user JS**: lifecycle hooks, bus events, native page handlers, and
  automation evals always spawn onto the context asynchronously rather than awaiting on the worker
  pump. Blocking the pump on user JS would starve View bridge handshakes, `setData` acks, and
  `page.flush()`.
- **Immediate microtask drain**: after handling each service message, the worker drains pending JS
  jobs immediately. Without this, non-JSCore engines wait for a periodic fallback tick and throttle
  `await page.flush()`.
- **Timer capture order**: real `setTimeout`/`clearTimeout` handles for `setData` batching are
  captured after the timer module initializes and **before** extensions or app code run, keeping
  `setData` delivery immune to fake test clocks.
- **Context drop order**: spawned JS futures must drop before their owning JS context handle,
  because JS values do not retain the context.
- **Held values**: a host object keeps a JS value as a rong `Held` owned by its own JS object
  (message ports, surfaces), never as a plain `JSValue`, which roots it and, on JavaScriptCore,
  its context. A closure the object keeps holds the object through a `Held` the closure owns. The
  exceptions are the page and app services, whose registry holds their JS values until
  `release_js` / context deactivation (§4).

---

## 4. Teardown and Worker Quarantine

Teardown must leave neither dangling JS roots nor wedged workers:

1. **Synchronous cut-off**: session cancellation immediately rejects new native API calls before
   the worker even dequeues its termination message.
2. **Ordered context shutdown**: termination cancels pending bridge work, marks the assignment as
   terminating under one lock, drains timers and context-owned tasks, releases native references to
   JS page/app objects, and performs one final microtask drain **while the context opaque state is
   still alive** (a callback firing after drop aborts across FFI).
   Native channels Logic opened close here too (`OpenChannels` in `native.rs`): the route
   receives `Close` with `E_ABORT`, whether or not the engine has collected the channel.
3. **Network cut-off**. Before releasing the worker, replace its thread guard with a deny-all
   guard. A request that already holds the instance guard still checks the original session
   on each URL and address, even after the instance reopens with a fresh shutdown signal.
4. **Quarantine on timeout**: if a worker fails to acknowledge termination within the timeout, it
   is **quarantined** (withheld from the free pool) until a late ACK arrives, preventing a wedged
   context from corrupting the next app.
5. **Reactivation race**: if a restart arrives while termination is still in flight, the new
   creation queues behind the pending termination and supersedes the old termination token so the
   old ACK cannot free an active worker.
6. **No context inside a JS-owned closure**: a Rust closure given to `JSFunc::new` (or stored by
   any JS object) never captures a `JSContext`. The function lives in that context, and the GC
   cannot see the Rust `Rc`, so the cycle keeps the whole closed app context alive for the
   worker's life. The closure takes the context as its first argument
   (`move |ctx: JSContext, …|`). A watch's unsubscribe holds `lxapp::app_handler_unsub`, a weak
   handle on the registering context's registry (`callback::unsubscriber`): the context it is
   called from need not be the one that registered. Futures are exempt: the context's task
   registry drains them at shutdown.

### A restart in place

`cold_restart` gives an open lxapp a new Logic under the pages it shows. **A page lives as long as
whoever opened it still waits for it**:

- A page on the page stack, and a page native code opened over the lxapp, is attached to the new
  Logic. It is the same visit: same instance and params, its hooks run once more from `onLoad`, a
  `PageVisit` stays good. Its embedded web flows end with `Closed`.
- A page the old Logic opened in a surface closes: the promise that waited for its result is gone.
  This comes after the new Logic is queued, so an opener that hears of it and opens again is
  served by the new one.

Native code decides which side it is on by where its opener runs: `ctx.spawn_task` ends with the
Logic context, and drops the `PluginPage` it holds; `rong::spawn_local` belongs to the worker
thread and goes on.

---

## 5. Extension Registration Boundary

Logic extensions are split into two audiences:

- **Standard-only**: initialized only in standard guest lxapps; never enters `ControlApp` or
  `ControlSurface`.
- **Host-assigned**: initialized in all contexts.

Public extension registration outside synchronous host bootstrap always registers standard-only.
Framework runtime and host-addon registration cross private internal link boundaries so downstream
crates cannot forge control-capable extensions. Host-bundled narrow control surfaces (such as
Terminal Settings) short-circuit standard runtime registration and expose only their own narrow
API surface.

---

## 6. Calls Into Another Lxapp's Logic

- **Context number**: every `CreateAppSvc` carries a runtime-wide context number, set as the app's
  live context when it is queued; termination, or a create that fails in the worker, sets it to
  0. Handles and leases bind to that number, not the session, so a restart or cold restart on the
  same `LxApp` ends them.
- **`LogicFunction`**: ids only (app, context, generational slot). The JS function stays in a
  per-context service cleared at shutdown. The documented way in is a host route's argument
  (`invoke`'s fourth argument), on async unary routes only, named `lingxia::LogicFunction` (a
  macro matches it by path; a bare name is refused): any other route shape fails to compile, and an extension crate's routes are refused at build and at run time. First-party
  Logic extensions use the hidden `LogicFunction::hold` in the owning context. Dropping the
  last clone frees its slot from any thread; after the context ended that is a no-op.
- **`call`**: queued as `CallInLogic` and spawned with `context_lifecycle::spawn`, never inline
  on the pump and not gated on `automation`. No worker, or another context there, drops the task
  and the caller gets `Gone`. Timeout and cancel run on the caller's side and abort the
  function's `AbortSignal`; a hung function blocks its own worker only. The Logic task still
  awaits an aborted call, so its rejection is never reported to `App.onError`.
- Only JSON crosses: args in, the settled value out (`undefined` as `null`; a value with no
  JSON form is `NotJson`).

---

## 7. Cross-Cutting Logic Contracts

- **Open gate**: page handles buffer `close`/`show`/`hide` calls issued before the page appears on
  screen; cancelling before settlement aborts `opened` and resolves `result` as user-canceled.
- **Dismissal vs failure**: user-dismissable APIs resolve to `{ status: 'canceled' }` rather than
  rejecting; rejections always mean real errors. Native platforms signal user dismissal with
  business code `2000`.
- **Authorization before decode**: unauthorized Logic routes reject with `E_PERMISSION_DENIED`
  (business code `3000`) *before* decoding JS arguments. Guest notifications and banners are
  namespaced by app id so guests cannot collide with or spoof product notifications.
- **Message ports**: unconstructable from JS; buffer incoming messages until the first subscriber
  attaches, then drain asynchronously *after* `onMessage` returns so the handler already holds its
  unsubscribe handle.
- **Task objects**: single-consumer async iterators (second iteration throws `E_INVALID_STATE`);
  normal completion yields `task.result`, and early `return()` cancels the underlying transfer.
- **State batching**: GPU pages coalesce writes within one JS task (`0 ms` delay); WebView pages
  coalesce within a `16 ms` window using the captured real timers.
- **Type extension points**: `Lx` and every registry (`LxAppMessages`, `LxAppMessageTags`,
  `LxAppPages`, `LxAppTabs`, `LxAppPageTypes`, `LxAppPlugins`, `LxStorageSchema`, `LxRuntimeScope`)
  are exports of `@lingxia/logic`. Extensions and the CLI's generated `.d.ts` augment them with
  `declare module '@lingxia/logic'` from a file that imports the package (a script's
  `declare module` replaces the package, and an augmentation alone does not load it). The
  registries are declared in `@lingxia/logic/internal/registry` because View's and WebView's own
  declarations read them and must not depend on the Logic root.
