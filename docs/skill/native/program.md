# Local programs on desktop

**Name only trusted apps.** Each can run anything the user can.

## Host setup

Link this [extension](./extensions.md) directly in the host crate, at the version of its `lingxia`.

```toml
[target.'cfg(any(target_os = "macos", target_os = "windows", all(target_os = "linux", not(target_env = "ohos"))))'.dependencies]
lingxia-program = "0.40"

[package.metadata.lingxia.extension-apps]
"app.lingxia.program" = ["com.acme.editor"]
```

Declare it in the named app's `lxapp.json` and call the routes only from
desktop Logic, never from Views.

```json
"nativeExtensions": { "app.lingxia.program": { "version": "0.40", "on": ["desktop"] } }
```

Call `lingxia::spawn(async { let _ = lingxia_program::warm_up().await; });` in
`HostAddon::start_services` so the first `detect` and `run` do not wait for the login shell. A host that also builds for
phones puts the `cfg` above on every use of `lingxia_program`.

## Logic

Each `native.program.run` channel is one program. Attach `onData` at once. This runs a tool until its first output:

```ts
import { native } from "@lingxia/native";

const cwd = await native.program.directory({ path: "~/" });
const run = await native.program.run({ program: { name: "tool" }, args: [], cwd });
let failure: Error | undefined = new Error("Closed before exit");
run.onData(m => {
  if (m.type === "output") {
    run.send({ type: "ack", seq: m.seq });
    if (m.seq === 1) run.send({ type: "kill" });
  } else if (m.type === "startFailed") failure = new Error(m.code);
  else if (m.type === "exit") failure = undefined;
});
const { error } = await run.closed;
if (error || failure) throw error ?? failure;
```

The generated types list every message, event and error code. What they do not say:

- **Folder**: `cwd` takes only an absolute path; `directory` turns `~/` and `lx://` ones into it.
- **Find**: describe a program once and pass the same spec to `detect` and `run`; a changed one is searched anew.
  `dirs`, `releases` and `appBundles` name places beyond PATH and the usual install folders.
  `version` and `nodeVersion` stay null until `warm_up` or a `refresh: true` read them; a refresh can take seconds.
- **Environment**: of the user's shell the program gets only PATH and the proxy settings. Name others it needs in `loginEnv`;
  `detect` answers which exist, never their values.
- **Ack** each `output` promptly. At 4 MiB without one, reading pauses and the program blocks.
- **Lines** hold up to 16 MiB, without the newline. A longer one arrives as `lineDropped`.
  `write` and `writeRelay` add the newline and refuse a line that has one.
- **Stop** with `kill` and keep listening until `exit`; its fields are null when the end could not be confirmed. Closing the
  channel also stops the process tree but drops what it still prints. On Unix a program that exits by itself may leave a daemon.
- **Files**: `files` are written to a private folder for the run; `{files}` in `args` is its path.
- Up to 8 programs run at once across apps; the next one fails with `TOO_MANY_PROCESSES`.

## Relay for stdio helpers

Some programs take tools only as a stdio server they start themselves. With `relay: true`, `started.relay` is the command, arguments
and environment of such a server, and its lines arrive as `relayLine` and are answered with `writeRelay`. Never log it: it holds the token.

- The host needs a [product CLI](../app/agent-control.md) and calls `lingxia_program::install_relay(cli);` in `HostAddon::install_product_cli`.
- For several servers, set the variable `channelVariable` names to a different channel for each
  (letters, digits, `.`, `_`, `-`; up to 64). A new connection on a channel replaces
  the old one: after `relayConnection`, do not answer requests that came before it.
