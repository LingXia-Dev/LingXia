# `@lingxia/logic`

Authoring runtime, state management, localization helpers, and Node testing harness for an `lxapp` or `lxplugin`'s Logic worker.

## Entry Points

- **`@lingxia/logic`** — Core Logic authoring surface:
  - `lx`: Host capability namespaces (`lx.net`, `lx.storage`, `lx.nav`, `lx.fs`, `lx.ui`, `lx.device`, `lx.app`, etc.; scoped to `PluginLx` inside an `lxplugin`).
  - `defineApp(config)`: Application lifecycle entry (`lxapp.ts`).
  - `definePage(definition)` & `type<T>()`: Page state, followed `Live` bindings, lifecycle hooks, and View-callable `actions`.
  - `defineStore(initial, options?)` & `derive(sources, compute)`: Shared reactive JSON state across pages, with optional persistence (`persist: { key }` or `{ load, save }`) and structural copy-on-write `store.update(...)`.
  - `definePlugin(api)` & `requirePlugin(alias)`: Plugin definition (`lxplugin.ts`) and typed dynamic plugin loading.
  - `LxError` & `isLxError(error, code?)`: Typed structured errors across Logic and View.
  - `format`, `packageText`, `dateParts`, `fromDateParts`, `isTimeZone`: Locale- and timezone-aware formatting and calendar utilities.
- **`@lingxia/logic/testing`** — Unit-test harness for Node and bundler test runners:
  - `mount(page, options?)`: Runs a `definePage` definition against the real page runtime with deterministic `advance(ms)` timers, leaked-timer and unhandled-failure detection, `createLxMock(overrides)`, `liveValue(initial)`, `setLx`, and `setPluginMock`.
- **`@lingxia/logic/error`**, **`@lingxia/logic/time`**, **`@lingxia/logic/format`** — Pure shared subpaths safe to import from both Logic and `@lingxia/view`.
- **`@lingxia/logic/mocks`** & **`@lingxia/logic/automation`** — Declarative mock specs and end-to-end automation types.

## Quick Example

```ts
import { definePage, defineStore, lx, type } from '@lingxia/logic';

export const cart = defineStore({ items: [] as string[] });

export default definePage({
  params: type<{ sku?: string }>(),
  data: { loading: false },
  follow: { items: cart.pick((s) => s.items) },
  setup(page) {
    return {
      onLoad({ sku }) {
        if (sku) cart.update((d) => { d.items.push(sku); });
      },
      actions: {
        async checkout() {
          page.set({ loading: true });
          try {
            await lx.net.request({ url: 'https://api.example.com/checkout', method: 'POST' });
            await page.close();
          } finally {
            page.set({ loading: false });
          }
        },
      },
    };
  },
});
```
