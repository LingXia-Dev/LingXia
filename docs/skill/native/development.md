# Native development

The Rust side of a host app: the `HostAddon`, `#[lingxia::native]` routes
(callable from Logic and WebView Views), synchronous routes, route state
(`PageState<T>`, `LxAppState<T>`, `Host<A>`), the generated `@lingxia/native`
client, and `lingxia::*` facades.

The host crate builds with Rust 1.100 or newer; an older `rustc` fails with a
"requires rustc 1.100" error from cargo.

## Host addon

A host library's `lib.rs` names its `HostAddon` once; `lingxia::host!` registers
it and every route in the crate, and exports the entrypoint each platform SDK
calls (Harmony's needs `napi-derive-ohos`, as scaffolded):

```rust
lingxia::host!(AppHostAddon);

struct AppHostAddon;

impl lingxia::HostAddon for AppHostAddon {
    fn install_product_cli(&self, cli: &mut lingxia::product_cli::ProductCli) {
        cli.command("workspace", "Manage workspaces", workspace_cli);
    }

    fn issue_app_resource_grants(
        &self,
        authority: &mut lingxia::NativeHostRuntimeAuthority<'_>,
    ) {
        // Issue the session grant only after this native product's policy
        // or consent flow approved it. `requested()` is the permission
        // provider's allow (or the default allow).
        if user_approved_downloads_for(authority.app_id()) {
            authority.grant(lingxia::host::AppResourceGrant::Downloads);
        }
    }
}
```

`host!` starts the `lingxia dev` session bridge in a development build and the declared agent control in a product; `start_services` is only for the product's own services. Its
leading name is the addon's type; pass a value after it when the addon has
fields: `lingxia::host!(AppHostAddon::new())`.

Every hook has a default; implement only what the product needs:

| Hook | Runs | Use for |
|---|---|---|
| `install_product_cli` | before arguments are parsed, no runtime (never without a declared control capability) | product commands; their request handler goes in `install_host_apis` ([Driving a shipped product](../app/agent-control.md)) |
| `before_init` | before LingXia initializes | process-wide setup the runtime reads |
| `configure_static_settings_targets` | before any lxapp or WebView exists | declaring Settings targets, e.g. a `nativeAction` id |
| `install_native_settings_actions` | after the targets are checked; sealed before runtime start | the callback for each declared `nativeAction` id |
| `install_navigation_routes` | sealed before runtime start | `{ kind: 'route' }` targets (native screens) a notification, menu item, or tray may name |
| `install_terminal_links` | sealed before runtime start (never without the terminal) | what a click on terminal text opens ([Terminal links](#terminal-links)) |
| `install_terminal_hooks` | sealed before runtime start (never without the terminal) | what new terminals run, and what their programs report ([Terminal hooks](#terminal-hooks)) |
| `install_logic_extensions` | before Logic starts | JS extensions for Logic |
| `install_host_apis` | before requests are served | native host APIs, control namespaces |
| `issue_app_resource_grants` | once per new session | privileged grants; decide from `authority` alone: never prompt, block, or open/close an lxapp ([Permissions](./permissions.md)) |
| `issue_devtools_app_resource_grants` | once per new session, development builds only | automation-only grants |
| `select_campaign` | once per cold start, after runtime start | the campaign screen, from assets already on disk ([Launch screen](./splash.md)) |
| `after_init` | after initialization succeeds | work that needs the runtime up |
| `start_services` | after the runtime warms up | the product's long-lived services |
| `local_control_at_launch` | when the declared agent control starts | the user's saved access choice (default `false`: closed) |

Type what a Logic extension adds to `lx` in a `.d.ts` that imports the package; without the import the block replaces `@lingxia/logic`:
`import type {} from '@lingxia/logic'; declare module '@lingxia/logic' { interface Lx { readonly acme: AcmeApi } }`.

## Terminal links

Cmd+Click (Ctrl+Click on Windows) in the built-in terminal opens only what the
host registers; everything else is plain text, so with no registration nothing
is clickable, `https` included.

```rust
fn install_terminal_links(&self, links: &mut lingxia::terminal::Links) -> Result<(), String> {
    links.scheme(["https", "http"], |link| {
        lingxia::spawn(async move {
            let _ = lingxia::app::open_url(link.url).await;
        });
    })?;
    links.file_type(["md", "markdown"], |link| open_markdown(link.path, link.line))?;
    links.directory(|link| open_folder(link.path))
}
```

- `file_type` takes extensions without the dot and matches existing local files
  by bare name (`ls` output), path, `path:line:column` or local `file://` URL.
  Files without an extension cannot be registered.
- Registering a scheme, type or `directory` twice, in one addon or two, fails
  startup.
- Openers run on their own thread and may block. A program chose the text:
  never execute a target.

## Terminal hooks

```rust
fn install_terminal_hooks(&self, hooks: &mut lingxia::terminal::Hooks) -> Result<(), String> {
    hooks.launch(|launch| {
        if launch.key.as_deref() == Some("agent") {
            launch.program = Some("claude".to_string());
        }
    })?;
    hooks.on_command_finished(|done| record(done.command, done.exit_code, done.duration))?;
    hooks.on_notification(|note| notify(note.session.key, note.title, note.body))
}
```

- `launch` runs for every new tab and pane. `key` is the one given to
  `lx.control.terminal.open`; `program`, `args`, `env` and `cwd` can be changed.
- `allow_clipboard_write` decides whether a program may replace the clipboard;
  without it, only one in the terminal the user is in may.
- `on_notification`, `on_program_status` and `on_command_finished` run on a
  thread of their own and may block. The other two must return at once.
- Commands are reported only by bash, zsh, fish and PowerShell with LingXia's
  shell integration, which a `launch` with `args` does not get.
- What a program sends is untrusted text: never execute it.
- Setting a hook twice, in one addon or two, fails startup.

## Native routes

`#[lingxia::native("namespace.method")]` exposes a Rust function to Logic and to
a WebView (React/HTML) View. A View page cannot call it (`E_PERMISSION_DENIED`);
call it from a Logic action.

```rust
use std::sync::Arc;

#[derive(serde::Deserialize)]
struct PickDocumentInput {
    title: String,
}

#[lingxia::native("editor.pickDocument")]
async fn pick_document(
    app: Arc<lingxia::LxApp>,
    input: PickDocumentInput,
) -> lingxia::Result<String> {
    Ok(lingxia::app::state_file_for(&app, &format!("{}.md", input.title))?
        .to_string_lossy()
        .into_owned())
}
```

Parameters are recognized by type, in any order, all optional:

- an authority: `Arc<lingxia::LxApp>`, or
  `lingxia::host::HostInvocationContext` to authorize app-owned or granted
  resources;
- `lingxia::host::HostCancel` (unary only);
- `lingxia::PageVisit`: the page that called through `page.native`
  ([Web flows](#web-flows)); any other call fails with `E_INVALID_ARG`;
- route state: `PageState<T>` (unary only), `lingxia::LxAppState<T>`,
  `lingxia::Host<A>` ([Route state](#route-state));
- `lingxia::Progress<E>` (required by `stream`) or `ChannelContext` (required by
  `channel`);
- anything else is the JSON payload (`serde::Deserialize`). Only one: a
  second is a compile error, so put multiple values in one struct.

Return `T: serde::Serialize`, or `Result<T, E>` for a route that can fail: `E` is
`lingxia::Error`, a `#[derive(lingxia::NativeError)]` enum, or `anyhow::Error`
(fails as `E_INTERNAL`).

A plain `fn` runs on a blocking thread, so blocking I/O is fine there; its
arguments and result must be `Send`, and a panic fails the call as `E_INTERNAL`.
An `async fn` runs on the async runtime and must not block.

`HostInvocationContext` comes from dispatch, never from JSON. Treat a payload
id only as a selector and authorize it against `app_scope()`:

```rust
#[lingxia::native("editor.openGrantedDocument")]
async fn open_granted_document(
    invocation: lingxia::host::HostInvocationContext,
    resource: String,
) -> lingxia::Result<String> {
    let scope = invocation
        .app_scope()
        .ok_or_else(|| lingxia::Error::permission_denied("lxapp scope required"))?;
    let path = scope.resolve_accessible_path(&resource)?;
    Ok(path.to_string_lossy().into_owned())
}
```

### Errors

A failure reaches Logic and a WebView as an `LxError` (`{ code, message, reason?, data? }`).
`lingxia::Error` carries the framework's `E_*` codes; for the app's own, derive
`lingxia::NativeError` on an enum tagged `code`:

```rust
#[derive(Debug, thiserror::Error, serde::Serialize, lingxia::NativeError)]
#[serde(tag = "code", rename_all = "SCREAMING_SNAKE_CASE")]
enum NotesError {
    #[error("note {id} not found")]
    NotFound { id: i64 },
    #[error(transparent)]
    #[serde(skip)]
    #[native_error(internal)]
    Io(#[from] std::io::Error),
}

#[lingxia::native("notes.delete")]
async fn delete_note(id: i64) -> Result<(), NotesError> {
    Err(NotesError::NotFound { id })
}
```

Fields arrive as `data`; a `#[native_error(internal)]` variant is sent as
`E_INTERNAL`; a code starting with `E_`, `BRIDGE_` or `VIEW_` is a compile error. The client exports `NotesError` as a
union, and its `isLxError(e, "NOT_FOUND")` narrows `e.data` to `{ id: number }`.
`message` is English for developers: show users text chosen by `code`.

### Registration

The scaffold's `build.rs` (`lingxia_native_codegen::build()`) registers every
`#[lingxia::native]` fn in `src/`, in any module, with its `#[cfg]`s; routes are
installed before `install_host_apis`. A route in a module the crate root cannot
reach (nested inside a private module) fails the build with the fix, as do a
duplicate route name, a route with no namespace, and a second `route_defaults!`.

### Routes in a library crate

A library crate with routes adds `lingxia::routes!()` at its root (and the same
`build.rs`); the host installs it by listing it:

```rust
lingxia::host!(AppHostAddon, routes = [notes_core]);
```

An unlisted route crate is neither installed nor in the client; `lingxia` warns.
A native extension crate links by being depended on, unlisted: [extensions.md](./extensions.md).

### Route names and defaults

`lingxia::route_defaults!` at the top of a file sets the namespace and audience
for the routes after it in that file (not in inline or child modules; one per
file). A route without a name is the prefix plus its fn name in camelCase
(`set_pinned` → `bookmarks.setPinned`); a name without a dot goes under the
prefix; a name with a dot is absolute. Two routes resolving to one name fail the
build with both locations:

```rust
lingxia::route_defaults!(prefix = "bookmarks", audience = "control-surface-only");

#[lingxia::native]                 // "bookmarks.setPinned"
fn set_pinned(input: PinInput) -> lingxia::Result<()> { Ok(()) }

#[lingxia::native("export_html")]  // "bookmarks.export_html"
fn export() -> lingxia::Result<String> { Ok(String::new()) }
```

### Route audience

`audience` restricts the caller class (see [Control app](../app/control-app.md));
omitted on the route and in `route_defaults!`, it is `app-session-only`:

```rust
#[lingxia::native("host.setAccount", audience = "control-app-only")]
fn set_account() -> lingxia::Result<()> { Ok(()) }
```

| String | Admits |
| --- | --- |
| `app-session-only` | any lxapp session (the default for `native`) |
| `control-app-only` | the ControlApp session only |
| `control-surface-only` | any host-bundled control surface session |
| `control-app-or-surface` | the ControlApp session and every control surface session |

`control-app-only` excludes control surfaces. An audience limits the caller,
not what the route may change. An unknown or duplicate `audience` is a compile
error; a route's own `audience` overrides the file default.

### Cancellation

```rust
#[lingxia::native("editor.loadDocument")]
async fn load_document(input: PickDocumentInput, mut cancel: lingxia::host::HostCancel) -> lingxia::Result<String> {
    // `load` returns `lingxia::Result<String>`; cancel drops it and fails `E_ABORT`.
    lingxia::host::await_or_cancel(&mut cancel, load(&input.title)).await
}
```

### Streams

```rust
#[derive(serde::Serialize)]
struct ExportProgress {
    progress: u32,
}

#[lingxia::native("editor.exportPdf", stream)]
async fn export_pdf(progress: lingxia::Progress<ExportProgress>) -> lingxia::Result<String> {
    for done in [25, 60] {
        tokio::time::sleep(std::time::Duration::from_millis(250)).await;
        progress.send(ExportProgress { progress: done })?;
    }
    Ok("/exports/report.pdf".to_string())
}
```

The client gets a `NativeTask<ExportProgress, string>`: `for await` the events,
`result` is the return value. On cancel an `async fn` is dropped at its next
`.await` and the call fails with `E_ABORT`; in a plain `fn`, `send` fails with
`E_ABORT`, so check `progress.is_canceled()` between steps that do not send.

### Watches

A `watch` route returns a stream whose first item is the current state:

```rust
#[lingxia::native("notes.watch", watch)]
fn watch_notes(
    app: Arc<lingxia::LxApp>,
) -> lingxia::Result<impl futures::Stream<Item = NotesEvent> + Send + 'static> {
    let changes = subscribe_notes(); // before the read, so no change is lost
    let state = NotesEvent::Snapshot { notes: load_notes(&app)? };
    Ok(futures::stream::once(async move { state }).chain(changes))
}
```

`page.native.notes.watch(onEvent, { signal: page.signal })` returns a stop
function. When the stream ends or fails, the client calls the route again
(after 1 s, doubling to 15 s), so end the stream to resync. `E_NOT_FOUND`,
`E_PERMISSION_DENIED`, `E_INVALID_ARG` and `E_NOT_SUPPORTED` stop it.

### Channels

```rust
#[lingxia::native("editor.session", channel)]
async fn editor_session(
    mut channel: lingxia::host::ChannelContext<EditorInput, EditorEvent>,
) -> lingxia::Result<()> {
    use lingxia::host::ChannelMessage;
    while let Some(message) = channel.recv().await? {
        match message {
            ChannelMessage::Data(input) => channel.send(EditorEvent::from(input))?,
            ChannelMessage::Close { .. } => break,
        }
    }
    Ok(())
}
```

End the route on `Close`: it arrives when the caller closes the channel, when
its page is removed (`page.native`) and when the lxapp's Logic ends.

## Generated native client

`lingxia build`, `check`, `dev` and `gen types` scan the routes and their DTOs
and write the lxapp's clients, imported as `@lingxia/native`:
`.lingxia/native.logic.ts` for Logic, and `.lingxia/native.view.ts` (React) or
`.lingxia/native.js` (HTML, copied into `dist/.lingxia/`) for a WebView View.
An lxapp listed in `lingxia.yaml` calls the `rustLibDir` crate; an lxapp inside
a Cargo package calls that package. The client also carries every `routes!()`
crate in that crate's dependency graph on any platform `lingxia.yaml` enables,
read from its `Cargo.lock` (a platform's missing crates are fetched once);
a route name or DTO name two crates both define fails with both places. Routes
whose audience excludes the lxapp's class are left out of its client.
Lxapps configure no Rust paths.
A View page (`.tsx`) cannot import `@lingxia/native`; call routes from a Logic
action or `setup(page)`.

```ts
import { definePage } from "@lingxia/logic";
import { native } from "@lingxia/native";

export default definePage({
  data: { path: "" },
  actions: (page) => ({
    async pick() {
      const path = await native.editor.pickDocument({ title: "meeting-notes" });
      page.update((d) => { d.path = path; });
    },
    async *exportPdf() {
      return yield* native.editor.exportPdf();
    },
  }),
});
```

### Synchronous routes

`#[lingxia::native("ns.method", sync)]` runs a plain `fn` on the Logic JS thread
and returns `T`, not `Promise<T>`, in Logic. Keep it short and I/O-free
(formatting, validation, parsing); dev builds warn above 8 ms. It cannot take
`HostCancel`.

### Route state

- Per page: `PageState<T>`, below.
- Per lxapp: `lingxia::LxAppState<T>` gives `&T`, opened by `T: lingxia::FromLxApp`
  on first use and dropped when the lxapp closes. Concurrent first calls share
  one `open`; a failed `open` fails that call and the next call retries. There
  is no lock, so `T` brings its own interior mutability. Not on `sync` routes.
  State that starts empty needs no `open`: `#[derive(Default, lingxia::FromLxApp)]`.
- Per host: `lingxia::Host<A>` gives `&A`, the addon passed to `host!`; naming
  another type is a compile error.

```rust
pub struct Notes { db: Pool }

impl lingxia::FromLxApp for Notes {
    async fn open(app: &lingxia::LxApp) -> lingxia::Result<Self> {
        Ok(Notes { db: Pool::open(app.app_data_dir().join("notes.db"))? })
    }
}

#[lingxia::native("notes.list")]
async fn list(notes: lingxia::LxAppState<Notes>) -> lingxia::Result<Vec<Note>> {
    notes.db.list().await
}
```

### Per-page Rust state (`PageState<T>`)

A unary route (`async fn`, plain `fn` or `sync`) may take
`mut state: lingxia::PageState<MyState>` (`MyState: Default + Send + 'static`):
one value per page instance, and calls on the same page for the same `T`
serialize; a `sync` route fails instead of waiting while an async call holds it.
Call such routes, and those that take a `PageVisit`, through `page.native` in `setup(page)`
or `actions`; module-level `native` does not have them. The build bundles the Logic client, so `page.native` needs no
import. Removing the page drops the state, cancels its in-flight calls
(`HostCancel`) and closes its channels; so does a throwing `setup`.

### Web flows

For sign-in, payment or consent, call `web_flow::embed` with a View page's
`PageVisit`. The page places its own `<webview>`. Keep the URLs and code in Rust.

An lxapp uses one renderer. If its pages are WebView pages, open a plugin's View page
page with [`plugin_page::open`](#plugin-pages) and pass its `.page()` to `web_flow::embed`.

```rust
use lingxia::web_flow::{self, WebFlowRequest};

#[derive(serde::Serialize)]
struct SignInPage {
    source: String,
}

#[lingxia::native("account.signIn", stream)]
async fn sign_in(
    page: lingxia::PageVisit,
    account: lingxia::Host<Account>,
    progress: lingxia::Progress<SignInPage>,
) -> lingxia::Result<Profile> {
    let flow = account.new_flow(); // `state` and PKCE stay here
    let request = WebFlowRequest::new(flow.authorize_url(), "my-app://signed-in");
    let web = web_flow::embed(&page, request)?;
    progress.send(SignInPage {
        source: web.source().to_owned(),
    })?;
    let callback = web.wait().await?; // `E_ABORT` once the page took it away
    account.finish(flow, &callback).await // checks `state`, exchanges the code
}
```

The page's action hands its signal on, so that Cancel ends the flow too:

```ts
async *signIn(_: void, { signal }: ActionContext) {
  return yield* page.native.account.signIn({ signal });
}
```

```tsx
const signIn = useAction(actions.signIn);
const web = useWebView();
useBackHandler(() => (web.canGoBack ? web.goBack() : signIn.cancel()), { enabled: signIn.pending });

if (signIn.status === 'done') return <Welcome name={signIn.result.name} />;
if (signIn.status !== 'streaming') return <SignInButton action={signIn} />; // busy, or `errorText(signIn.error)`
return (
  <view className="grow relative">
    <text>{web.host}</text>
    <webview webView={web} src={signIn.value.source} aria-label="Sign in" className="grow" />
    {web.status === 'pending' && <text role="status">Loading…</text>}
    {web.status === 'closed' && <text role="status">Signing in…</text>}
    {web.status === 'failed' && (
      <view role="alert">
        <text>{errorText(web.error)}</text>
        {web.error.recoverable && <button onClick={() => web.reload()}><text>Try again</text></button>}
      </view>
    )}
    {web.canGoBack && <button onClick={() => web.goBack()}><text>Back</text></button>}
    <button onClick={() => signIn.cancel()}><text>Cancel</text></button>
  </view>
);
```

- Mount the `<webview>` when the action has a `source`, not by `web.status`, which
  starts with it. `closed` while the action runs means Rust is finishing; the
  action's result or error says how it ended. The page gets no URL, title or message.
- `reload()` and `goBack()` resolve at once; watch `status` and `loading`.
- One source is one `<webview>`, once. Moving it takes the same `useWebView()` handle.
- The safest callback has a scheme of your app's own (`my-app://signed-in`): no web server ever
  sees it. On Android two ways inside a frame are not noticed, and the flow stays open: a
  redirect to an `http(s)` callback, which reaches its server, and a form sent to one of your
  own scheme.
- Read the callback with `Url::parse(&callback)?.query_pairs()`: it may end in the `#…` of
  the page before.
- Check `state`: any frame of the document can reach the callback. The site must get
  there by a link, a redirect or a script. A form sent there ends the flow too; you get
  the address, not the form's fields.
- The flow is not bound to the hosts granted to the lxapp, but every
  navigation is https (http too in a dev session). It has no camera, microphone, file picker
  (Windows, and iOS before 18.4, still show theirs), download or `window.opener`, and no location except on Apple's systems, which do
  not ask the host. Each tap or key in it lets one link open another app;
  with VoiceOver only a real link counts, so a button that goes there by script opens it once.
- It starts signed in nowhere and keeps no cookies, with two exceptions. On HarmonyOS
  the embedded documents of the app share one session: starting or ending a sign-in
  signs the others out, IndexedDB is kept, and none of them has a service worker or
  `caches`. An Android WebView before 119 shares its cookies with the app's other web
  views and keeps them.
- It takes any https address, so never one from an lxapp's payload. A sign-in that checks a face
  cannot finish in it.
- A web flow ends when its page leaves the stack or the lxapp terminates. Closing the lxapp
  can retain the first page and tabs, so set a time limit on `wait()`.
- A Logic restart keeps the `PageVisit` and ends its flows with `Closed`. Call `embed` again.

### Plugin pages

A sign-in or payment page of yours over every lxapp is a page of a plugin that the home lxapp
declares, opened from Rust. While it is open, the plugin may change the product's language
(`lx.control.preferences.language`):

```rust
use lingxia::plugin_page::{self, PluginPagePlacement, PluginPageRequest, PluginPageResult};

let request = PluginPageRequest::new("com.example.account").page("signin").params(&SignIn { attempt: 2 })?;
let mut sign_in = plugin_page::open(request, PluginPagePlacement::Cover).await?; // or `Sheet`, `Drawer`
match sign_in.wait().await {
    PluginPageResult::Ok(value) => finish(value), // `lx.plugin.close(value)`
    PluginPageResult::Canceled => {}
}
```

- `open` may be called during launch: it waits for the first lxapp on screen. When a link started the
  app in another lxapp, the page opens over that one; of home only `onLaunch` runs, no page and no `onShow`.
- Home's `onLaunch` finishes before the page opens: never wait for the page there, or `open` fails after 15 s.
- An error of `open` means the page never opened. Try again after `E_INVALID_STATE`, `E_NETWORK`
  or `E_INTERNAL`, and after `E_QUOTA` once an lxapp is closed. `E_ABORT` is a cancel while it opened;
  other codes stay.
- `Canceled` means it was open and ended without a value. A View that fails once the page is open
  shows its own "try again" and ends nothing.
- Back on a phone, and the iPhone's edge swipe, go to the page's `useBackHandler` first. Not taken, they
  close a `Sheet` or `Drawer`; a `Cover` stays, and Back sends the app to the background.
- For a plugin's View page, `let web = web_flow::embed(&sign_in.page(), request)?;`
  starts a web flow. Send `web.source()` to that page for its `<webview>`, then await `web.wait()` in Rust.
- Dropping `sign_in`, or `open` while it runs (a time limit), closes it, and the plugin sees a cancel, after a
  success too: let the page finish itself where it should know.

### DTO types

- TS names are serde's wire names: put `#[serde(rename_all = "camelCase")]` on
  multi-word DTOs. Common std, serde and `serde_json` types, enums of every
  serde tagging and the usual serde attributes map to TypeScript; an
  unsupported one (`&'static str`, `serde_json::Map`, a generic struct) fails
  codegen naming the type and its place.
- `Option`/`default` fields are optional on input; output fields only with
  `skip_serializing_if`. `u64`/`i64` warn: JS numbers are exact only to 2^53.
- A `#[cfg]`-gated route is typed everywhere and fails `E_NOT_FOUND` where it is
  compiled out; `#[cfg(test)]` items are skipped.

An HTML page loads the client as a script:

```html
<!-- pages/<name>/index.html -->
<script src="../../.lingxia/native.js"></script>
<script>
  window.native.editor.pickDocument({ title: "meeting-notes" }).then(console.log);
</script>
```

## Testing routes

With `lingxia = { features = ["testing"] }` under `[dev-dependencies]`, plain
`cargo test` calls routes as an lxapp would (no platform, no WebView):

```rust
#[tokio::test(flavor = "multi_thread")]
async fn adds_a_note() {
    let host = lingxia::test_host!(); // `test_host!(my_lib)` from tests/ or a library crate
    let note: Note = host.call("notes.add", serde_json::json!({ "title": "a" })).await.unwrap();
    let mut export = host.stream::<Progress, Summary>("notes.export", ());
    while let Some(step) = export.next().await { step.unwrap(); }
    let summary = export.result().await.unwrap();
}
```

Each `test_host!()` is a fresh session: new `LxAppState<T>` values. `.with_addon(a)`
supplies `Host<A>`; `.as_class(AppSessionClass::ControlApp)` applies that class's
audiences. Dropping a stream cancels it. `host.channel::<Send, Recv>(route, input)?`
opens a channel (`send`, `recv`; dropping closes it). `call_as::<T, MyError>` returns
`RouteError::Route(MyError)` for the route's error enum (add `Deserialize`) and
`RouteError::Framework` otherwise. `lingxia build` fails if `testing` reaches the app's
own dependency graph.

A route that takes a `PageVisit` is called from `host.page()`, and the test plays
the web flow's outcome.

```rust
let page = host.page();
let mut call = page.stream::<SignInPage, Profile>("account.signIn", ());
let source = call.next().await.unwrap().unwrap().source;
page.web_flow(&source).finish("my-app://signed-in?code=c&state=s"); // or `.close()`, `.crash()`
let profile = call.result().await.unwrap();
```

## Facades

Reach SDK services through `lingxia::*` facades (such as `lingxia::app`,
`lingxia::file`, `lingxia::media`, `lingxia::task`, `lingxia::update`,
`lingxia::provider`), never internal crates such as `lingxia_logic` or `rong`.
Signatures: `cargo doc -p lingxia --open`.

Values the host follows at run time share one shape in `lingxia::app`: a getter,
`watch_*` (a callback with the current value, then each change; keep the
`Subscription` or `.detach()` it) and `*_changes()` (an async stream).

| Value | Read |
|---|---|
| foreground (the process, not an lxapp) | `is_foreground()` |
| [display language](../lxapp/core.md#product-settings) / its preference | `display_language()` / `display_language_preference()` |
| [light/dark](../lxapp/guide.md#appearance) / its preference | `appearance()` / `appearance_preference()` |

```rust
let subscription = lingxia::app::watch_foreground({
    let engine = engine.clone();
    move |foreground| engine.set_power_saving(!foreground)
});
lingxia::app::set_appearance_preference(lingxia::app::AppearancePreference::Dark)?;
```

Callbacks run one at a time per area on a LingXia thread, never the main thread
and with no LingXia lock held, so they may call any `lingxia` API; keep them
short. On iOS and HarmonyOS a `false` foreground callback runs inside an OS
background grace period that lasts until it returns, so flush there;
`*_changes()` streams get none. Switching lxapps fires their `onShow`/`onHide`,
not this.

`lingxia::app::banner::show` is the Rust form of the desktop banner
(`lx.host.banner`); `.await` it from an `async` route or task, and it resolves
when the card does. `lingxia::app::notification::{show, cancel, cancel_all}`
are `async` too.

## Pitfalls

- Importing `lingxia_logic` or `rong` internals instead of `lingxia::*`
  facades.
- Registering routes or exporting platform entrypoints by hand next to
  `lingxia::host!`.
- Trusting an app id or path from the payload instead of `app_scope()`.
- Prompting or blocking inside `issue_app_resource_grants`.
