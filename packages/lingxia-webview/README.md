# `@lingxia/webview`

Runtime and bindings for LingXia WebView pages. GPU View pages don't use this package.

## Entry points

| Subpath | Purpose |
| --- | --- |
| `@lingxia/webview` | Page runtime: `pageReady`, `getView`/`subscribeView`, `<Canvas>`/`attachCanvas` |
| `@lingxia/webview/react` | React bindings for pages |
| `@lingxia/webview/react/entry` | React page entry (used by the build) |
| `@lingxia/webview/global` | `<script>` build for pages without a bundler |
| `@lingxia/webview/bridge` | Bridge: `invoke`, `stream`, `notify`, `channel`, `LingXiaBridge` |
| `@lingxia/webview/bridge/invocation` | Invocation helpers (`isLxError`, `toLxError`) |
| `@lingxia/webview/tailwind.css` | Tailwind preset mapped to the app's theme roles |
| `dist/bridge-runtime.es2020.js` | Self-contained bridge bundle the `lingxia` CLI injects into every WebView page |

## Bridge

Every call rejects with an `LxError` (`{ code, message, reason?, data? }`): Logic actions, host routes, streams and channels alike. `isLxError(e, 'E_NOT_FOUND')` narrows it by code:

```ts
import { invoke, stream, notify, channel, isLxError } from '@lingxia/webview/bridge';

const res = await invoke<Result, Input>('route.name', input, { timeoutMs, signal });
const s = stream<Event, Result, Input>('route.stream', input);
notify('route.event', payload);
const ch = await channel<InMsg, OutMsg>('route.channel', input);
```

- Host and language: `getHost()`/`subscribeHost(cb)`, `getLanguage()`/`subscribeLanguage(cb)`, `registerCatalogues(...)`, `t(key, args?)`.
- Leave and back guards: `holdLeaveGuard(handler)`, `holdBackHandler(handler)`.
- `LingXiaBridge.raw.{call, stream, notify, channel.open}` map one-to-one to the protocol's frame families; generated runtimes use them.

The bridge modules boot the bridge when imported (`sideEffects` keeps them in bundles).
The wire protocol, bounds and error codes are specified in `docs/internal/bridge-protocol.md`.

## Build and test

From `packages/lingxia-webview`, after `npm install` in `packages/`:

```bash
npm run build                 # everything
npm run build:bridge-runtime  # only the injected bundle (what lingxia-cli embeds)
npm test
```
