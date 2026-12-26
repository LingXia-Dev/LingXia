# App links

Verified HTTPS URLs that open the host app. The host declares which domains it
accepts. Only `https://` is accepted, and every path on a configured host
reaches the Control app's `App.onOpen` with the original URL. Logic decides what
it means.

Links arrive from OS App Links / Universal Links, browser handoff, push links,
and local notifications posted with
`lx.host.notification.show({ target: { appLink: url } })`. `lx.pick.code`
never opens a link; it returns the scanned text.

## `appLinks.hosts`

```yaml
appLinks:
  hosts:
    - app.example.com
# hosts:
#   dev: [app-dev.example.com]
#   prod: [app.example.com]
```

A list applies to every env; a map (same shape as `app.lingxiaServer`) is per
env. Omit an env → that build has no App Links. `lingxia build --env` writes
that env's hosts into `app.json` and the [platform wiring](#platform-wiring).
Each env has its own package id (`.dev` suffix on `dev`), so each host's
`.well-known` file lists the matching id. The OS association is fixed at
install; a prod build that switches its service env uses that env's hosts for
share URLs and in-app checks on the next launch.

Do not put a store URL in `appLinks.hosts`: those hosts open this app.

## Product URLs

`https://app.example.com/app/auth/reset-password?code=…&email=…` reaches
`App.onOpen` as `{ url, path: "", query: { code, email } }`: `url` is the link
exactly as delivered, fragment included. Nothing is consumed or rewritten, and
the link always opens home.

```ts
import { defineApp } from '@lingxia/logic';

export default defineApp({
  // Cold (before the first page, when onLaunch returned nothing) and warm (before onShow).
  onOpen(link) {
    const { pathname, searchParams } = new URL(link.url);
    // Route from an allowlist: `url` can come from a scanned code, a push payload, or any email.
    if (pathname === '/app/auth/reset-password') {
      return { page: 'reset', params: { code: searchParams.get('code') ?? '' } };
    }
    // Nothing returned: the start page when cold, stay where the app is when warm.
  },
});
```

Cold, the returned page or tab is the first page; `onLaunch({ link })` can
return its own instead (signed out → onboarding), and then `onOpen` is skipped.
The two together hold the launch screen at most 1.5 s, then the start page
opens and a late target is navigated to. Warm, the target is navigated to.
`onShow` does not see the link. Never feed a query value straight into
`lx.nav.go` as a page name.

## Well-known files

Serve from each configured host, over public HTTPS with no redirects, the files
your platforms need:

- Apple: `/.well-known/apple-app-site-association` (no `.json` suffix),
  `{ "applinks": { "apps": [], "details": [{ "appID": "TEAM_ID.com.example.app", "paths": ["*"] }] } }`.
  `paths` filters before the app starts: a path outside it never reaches the
  SDK, so cover every product path.
- Android: `/.well-known/assetlinks.json`, the standard
  `delegate_permission/common.handle_all_urls` statement for the package, listing
  every signing certificate's SHA-256 (debug, internal, release).
- HarmonyOS: `/.well-known/applinking.json`,
  `{ "applinking": { "apps": [{ "appIdentifier": "HARMONY_APP_ID" }] } }`.

## Platform wiring

`lingxia build` writes it from `appLinks.hosts`: the Apple associated-domains
entitlement (iOS and macOS), the Android launcher activity's `autoVerify`
intent filters, and the HarmonyOS entry ability's `skills` entry. Do not
hand-edit these; the build overwrites them.

Keep what the templates already have: the Android launcher activity's
`singleTop` and `MainActivity.onNewIntent` calling `Lingxia.handleAppLink(intent)`
(never `singleTask`: it destroys `LxAppActivity` on each launcher tap), the iOS
`@UIApplicationDelegateAdaptor(LingxiaAppDelegate.self)` (without it a cold link
opens over home), and the macOS delegate's `Lingxia.handleAppLink(url:)` calls.

Windows has no entry for a link from the system: there it opens in the browser.
A link as the target of a notification or a banner opens the app as elsewhere.

## `webCredentials.hosts`

Same shape as `appLinks.hosts`: the system password manager offers these
hosts' saved passwords to inputs with `autoComplete` `username`,
`current-password` or `new-password`. `lingxia build` writes `webcredentials:`
associated domains (iOS, macOS), Android `asset_statements` and a HarmonyOS
domain-verified skill; each host's Apple file lists the app under
`webcredentials.apps`, its `assetlinks.json` under
`delegate_permission/common.get_login_creds`, and its `applinking.json` the app's
`appIdentifier`. On HarmonyOS only `https://<host>/lingxia-webcredentials` opens
the app; the host's other links do not.

iOS offers these hosts' passwords only when the App ID has the Associated Domains
capability and each host's Apple file lists the app under `webcredentials`; without the
capability in the provisioning profile, `lingxia build` signs no domains.

## Native takeover

To land a link on a native screen, do not hand it to the SDK:

| Platform | How |
|---|---|
| iOS | Drop `Lingxia.handleAppLink(url:)` from `.onOpenURL` |
| macOS | Drop it from `application(_:continue:)` and `application(_:open:)` |
| Android | `Lingxia.quickStart(this, deliverAppLinks = false)` |
| HarmonyOS | Override `deliverAppLinks()` in your ability to return `false` |

To split, handle what you need and call the SDK entry point for the rest.

## The `/lxapp/` namespace

To target a specific lxapp, page or channel, use the reserved namespace:

```text
https://<host>/lxapp/open?appId=<appId>&path=<pagePath>&channel=<release|draft>&<pageQuery>
https://<host>/lxapp/<appId>/<pagePath>
```

All three parameters are optional: no `appId` is home, no `path` the
current/initial page, no `channel` the one the lxapp already runs on (else
`release`). URL-encode keys and values; other parameters go to the page as its
query. Only in this namespace is a malformed URL rejected. Do not mint product
links under `/lxapp/`. Selecting a different channel replaces the running
session and uses that channel's data.

## Testing

```bash
lxdev host applink "https://app.example.com/app/auth/reset-password?code=abc"
```

Warm path only, with the real product URL. The Runner has no configured hosts
and accepts any URL, so host rejection shows only in a product build. Verify
association files with each platform's own tools.
