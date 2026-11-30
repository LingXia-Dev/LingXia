# native

Native library for your LingXia app. Re-exports LingXia SDK symbols and installs a host addon.

## Host Addon and routes

Implement `lingxia::HostAddon` for bootstrap behavior and providers. Logic reaches
native code through `#[lingxia::native]` routes, generated into `@lingxia/native`;
see [`src/notes.rs`](./src/notes.rs) for a call, a `sync` call, a stream and an app error.

```ts
import { native } from "@lingxia/native";

const title = native.notes.cleanTitle("  buy   milk "); // "buy milk", answered in place
const note = await native.notes.add({ title });
```

## Optional Native Features

This example keeps external providers out of its default dependency graph. Apps
that own a cloud or update provider should declare that provider as an optional
dependency in their host crate, then enable the corresponding Cargo feature with
`lingxia build --native-feature <feature>` or `LINGXIA_NATIVE_FEATURES`.
