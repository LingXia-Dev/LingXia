# {{APP_DISPLAY_NAME}}

A LingXia lxplugin (`{{APP_ID}}`): pages and functions that lxapps embed. `lxplugin.ts` exports
what an lxapp calls through `requirePlugin`; `pages/*` are the plugin's pages, opened in-flow by
`lx.plugin.open` from an export, or host-natively (cover, sheet, drawer) by the host.

```bash
lingxia dev      # the plugin playground in the Runner; saves reload it
lingxia build    # dist-plugin/: the package lxapps and hosts install
```

## Playground

`lingxia dev` opens a playground that embeds this plugin: open each page as a cover, sheet or
drawer with params, call each export with JSON arguments, and read every result in its run log.
A cover hides the playground until the page calls `lx.plugin.close`, or
`lxdev app eval "__playground.close()"` closes it. Agents drive the same runs with
`lxdev app eval "__playground.open('home', { params: {}, placement: 'sheet' })"`,
`__playground.call(name, ...args)` and `__playground.run(scenario)`.

`playground.json` keeps runs worth repeating; each is one tap in the playground:

```json
{ "scenarios": [
  { "name": "Confirm", "page": "home", "params": { "prompt": "Pay?" }, "placement": { "sheet": { "heightRatio": 0.6 } } },
  { "name": "Greet", "call": "greet", "args": ["Ada"] }
] }
```

## Mocks

`mocks/index.ts` answers the plugin's `fetch` in the playground, as in any lxapp.
`mocks/grants.ts` stands in for the host: its default export is the `lx` members a host grants
this plugin, merged over the plugin's `lx` in the playground only. Nothing ships it.

```ts
import type { PluginGrants } from '@lingxia/logic/mocks';

export default {
  auth: { account: { async session() { return { user: { id: 'u1', name: 'Ada' } }; } } },
} satisfies PluginGrants;
```

## Testing

`npm test` runs `tests/logic/` in Node. `lxdev test tests/pages/` drives the pages in the
playground: `t.app.plugin.openNative('{{APP_ID}}', { page, params })` opens one as a host does,
`page.view` reaches it, and `await page.result` is what it closed with.
