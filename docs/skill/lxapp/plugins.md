# Plugins (lxplugin)

An lxplugin is pages plus Logic that lxapps embed: `lxplugin.json` (`lxPluginId`,
`version`, `minRuntime`), `lxplugin.ts` (what lxapps call), `pages/*`, `i18n/`.
Scaffold with `lingxia new -t lxplugin <name> [--languages en,zh-CN]`.
`entry` in `lxplugin.json` names the first page (default: `home`, else the only page). A host opens a
sign-in plugin at its first page, naming none: with several pages, set `entry` to the sign-in page.

## Using one from an lxapp

```jsonc
// lxapp.json
"plugins": { "pay": { "lxPluginId": "com.example.pay", "version": "^1.0.0" } }
```

```ts
const pay = await requirePlugin('pay'); // from '@lingxia/logic'; typed from the plugin's source folder, or its api.d.ts
const result = await pay.confirm({ amount: 12 });
```

Publish the plugin before the lxapp. Release publication pins the resolved
plugin and the SDK stages it with the app. Republish the lxapp to change that
pin. Draft and older unpinned packages can download on first use. A plugin
cannot call `requirePlugin`. A host project
ships it offline with a `resources.bundles` entry `{ type: lxplugin, lxPluginId, path | package }`.
`path` is the plugin's source folder, which the host's build builds into its `dist-plugin/`;
`package` is an npm package with `lxplugin.json` and a built `dist-plugin/`.

## Writing one

```ts
// lxplugin.ts
export default definePlugin({
  async confirm(params: { amount: number }) {
    return lx.plugin.open({ page: 'confirm', params }, { placement: 'float' }); // main | float | window
  },
});
```

- `lx.plugin.open({ page, params }, options)` settles `{ status: 'ok', value }` with the page's
  `lx.plugin.close(value)`, or `{ status: 'canceled' }` when closed without one or dismissed.
  One flow per plugin at a time. On desktop a float covers the lxapp that opened it, never the
  sidebar, and hides and returns with that lxapp: the call stays pending meanwhile.
- Inside a plugin, `lx` is scoped: `lx.nav` moves only among its own pages; `lx.storage`
  and `lx.fs` are its own; `lx.host` is absent. `lx.control` is `undefined`, except from `setup` on in a
  page that native code opened: there it holds `preferences.language`, the product's
  [language](./core.md#product-settings). Offer a language choice only `if (lx.control)`; `lx.app.info.role`
  is the owner's and does not tell. Watches end with the page.
- A host's native code can open a page itself (`lingxia::plugin_page`), over any lxapp, as a full-window
  **cover** (only the page can end it), a bottom **sheet** or a full-height left **drawer**
  over the window (both dismissable = canceled). Back goes to the page's `useBackHandler` first; then it
  closes a sheet or drawer, and over a cover the app goes to the background. When the lxapp's Logic restarts, such a page
  stays and loads again from `onLoad`; one `lx.plugin.open` opened in a float or window closes.
  A host may grant such a plugin extra `lx` members (for
  example an `auth` namespace with `signIn`); declare their types in a `types/*.d.ts` (or
  `shared/*.d.ts`) with `import type {} from '@lingxia/logic'; declare module '@lingxia/logic' { interface Lx { … } }`.

## Developing: the playground

`lingxia dev` in the plugin opens a playground in the Runner (needs `@lingxia/view`
in devDependencies; the scaffold has it). Saves hot-reload.

- Each page: Open as cover, sheet (height ratio) or drawer (width, pt), with params.
- Each export: Call with JSON arguments.
- Every outcome lands in the run log; editors keep their values across reloads.
- Reset data wipes the plugin's `lx.storage` and userData/userCache files (closing its open
  page); its module state lasts until `lxdev app restart`.
- `playground.json` (committed) keeps runs worth repeating, one tap each:

```json
{ "scenarios": [
  { "name": "Pay 12", "page": "confirm", "params": { "amount": 12 }, "placement": { "sheet": { "heightRatio": 0.6 } } },
  { "name": "Confirm flow", "call": "confirm", "args": [{ "amount": 12 }] }
] }
```

- Agents drive it: `lxdev app eval "__playground.open('confirm', { params: { amount: 12 }, placement: 'drawer' })"`,
  `__playground.call(name, ...args)`, `__playground.run(scenario)`, `__playground.close()`,
  `__playground.reset()`; each returns `{ ok, value }` or `{ ok: false, error }`. `open` (and a
  page scenario) returns once the page is up; its result lands in `__playground.log`. A cover
  hides the playground until the page closes it or `__playground.close()` does.
- `lxdev page fill/click/tree/screenshot …` without `--page` drive the open plugin page.
- Light/dark and device size: the Runner toolbar.

## Mocks in the playground

- `mocks/index.ts` and `mocks/config.json` answer the plugin's calls as in an lxapp ([mock.md](./mock.md)).
- `mocks/grants.ts` stands in for the host's grants, merged over the plugin's `lx` in the
  playground only; members it does not name keep the real ones. Never shipped. It is a mock:
  it starts over with the handlers (each test, `lxdev mock reset`, a save under `mocks/`).
  `PluginGrants` checks it against the plugin's `lx` type, host-granted members included.
- A host that closes the page itself (after committing a sign-in) is played by
  `automation().plugin.closeNative(pluginId)` (from `@lingxia/logic/automation`) in the
  grant: it runs as the playground, which holds automation.
- For a web flow on the front native plugin page, call
  `const flow = plugin.embedWebFlow(url, { callbackUrl })` (`E_INVALID_STATE` without a page).
  Yield `flow.source` for its `<webview>` and await `flow.result` for the callback URL.
  `flow.close()` ends it with `E_ABORT`. In a [route mock](./mock.md), use `ctx.embedWebFlow`.

```ts
import type { PluginGrants } from '@lingxia/logic/mocks';

export default {
  auth: { account: { async session() { return { token: 't', authBase: 'https://auth.example.com', expiresAt: 0 }; } } },
} satisfies PluginGrants;
```

## Inside a host project

`lingxia dev` in a host project builds, watches and hot-reloads every plugin that
`resources.bundles` lists by `path` and the home lxapp declares; startup prints
`plugin <alias> ← <path> (watching)`. To try another checkout, `lxapp.config.ts`
`plugins: { pay: '../pay' }` overrides it in that lxapp's dev builds.

## Testing

```ts
import { test, expect } from '@lingxia/test';

test('confirm resolves', async (t) => {
  const sheet = t.app.plugin.openNative<PayResult>('com.example.pay', { page: 'confirm', params: { amount: 12 }, placement: 'sheet' });
  await sheet.opened;
  await sheet.view.testId('pay-confirm').click();
  expect(await sheet.result).toEqual({ status: 'ok', value: { status: 'paid' } });
});
```

- `openNative` takes the `lxPluginId`, not the alias, and opens the page the way host
  native code does; `result` settles as `lx.plugin.open` does (`PluginFlowResult<Result>`).
- The page is not on the navigation stack: reach it with `sheet.view`, not `t.app.view`.
- `await sheet.close()` cancels and resolves once the page is gone; pages a test leaves
  open close when it ends, and any native plugin page still open closes before each test.
- `await sheet.view.screenshot({ save: 'signed-in' })` keeps the PNG in the run's results;
  its `path` names it.
- `t.app.plugin.mock(alias, handlers)` replaces a plugin for an lxapp's own tests.
