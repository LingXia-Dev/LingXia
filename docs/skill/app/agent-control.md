# Driving a shipped product

Let a command line or agent on the same machine drive a macOS/Windows host
app. The product declares the surface and owns user consent.

## Capabilities

```yaml
capabilities:
  appUse: true       # this product's windows
  computerUse: true  # the machine; implies appUse
  browserUse: true   # this product's in-app browser; requires browser
```

- `appUse` — screenshot, window list, mouse and keyboard on this product's
  windows; the executable becomes its own command line.
- `computerUse` — any window, synthetic input, the accessibility tree. macOS
  asks the user for Accessibility and Screen Recording for this product once it
  reaches another app's window or a web view's content; its own windows need neither.
- `browserUse` never reaches external browsers; those need `computerUse`.
- Declaring ships the ability; the endpoint stays closed until the user turns
  it on. A refused namespace is final. Do not route around it.

## Enable and disable

Return the user's saved choice from `HostAddon::local_control_at_launch` (default
`false`: closed); LingXia opens the endpoint at launch only when it says `true`.
Use `lingxia_control_runtime::local_control::set_enabled(bool)` for live changes and
`is_enabled()` for the live state. LingXia exposes no agent-callable toggle.

## Agent sessions

`local_control::subscribe` reports each request as a `ControlEvent`: session
start, one `Activity` per request (method, `Reads`/`Changes`/`Unclassified`),
and session end (20 s idle, `stop_current_session()`, or access switched off).
Host namespaces arrive `Unclassified`; the product classifies its own methods.
The shell shows its own in-control indicator with a Stop button that calls
`stop_current_session()`. Draw nothing for it.

## Product command line

Invoke the product executable as `<executable> --cli ...`. LingXia has no
launcher. The product owns its agent skill and locator: a prod build may write
`current_exe()` to `~/.<product>/path`; dev builds must not replace it (use
`lingxia::app::{env, AppEnv}`).

Register the command in `install_product_cli` (runs before arguments are
parsed) and its request namespace in `install_host_apis`. Write them without a
`#[cfg]`: a build without `appUse`, `computerUse` or `browserUse` never calls them.

```rust
impl lingxia::HostAddon for AppHostAddon {
    fn install_product_cli(&self, cli: &mut lingxia::product_cli::ProductCli) {
        cli.command("cloud", "Manage cloud workspaces", cloud_cli);
    }

    fn install_host_apis(&self) {
        lingxia_control_runtime::register_control_namespace("cloud", handle_cloud_control);
    }
}

fn cloud_cli(transport: &dyn lingxia::product_cli::Transport, args: &[std::ffi::OsString]) -> i32 {
    0 // exit code
}
```

`cloud_cli` gets the arguments after its command name. `handle_cloud_control` is a
`fn(&str, Option<serde_json::Value>) -> Option<Result<Option<Value>, String>>`
getting each `cloud.*` request; `None` means not its method. `start_services` is too
late for registration; framework names (`app`, `browser`, `desktop`, …) panic.

## When driving a shipped product

Rules for an agent using a product's command line, not building one:

- Read `<product> --help` and leaf `--help`; prefer `--json`.
- Exit codes: 2 usage, 3 not found, 4 ambiguous, 5 timeout, 6 permission or
  refusal, 7 unsupported, 8 unavailable, 9 stale handle, 10 resolved-target
  failure.
- Before `computerUse` on macOS, run `<product> computer permissions --json`.
  If a grant is missing, ask the user and stop retrying.
- Pass `--allow-destructive` only when the user asked for the destructive effect.
- Never hide or dismiss activity indicators or control disclosure.
