# App links

Verified HTTPS URLs that open the host app. The host declares which domains it
accepts. Only `https://` is accepted, and every path on a
configured host reaches the home lxapp's `App.onOpen` with the original URL.
Logic decides what it means.

Links arrive from OS App Links / Universal Links, browser handoff, push links,
and local notifications posted with
`lx.host.notification.show({ target: { appLink: url } })`. `lx.pick.code`
never opens a link; it returns the scanned text.

## Product URLs

```text
https://app.example.com/app/auth/reset-password?code=…&email=…
```

reaches `App.onOpen` as:

```json
{
  "url": "https://app.example.com/app/auth/reset-password?code=…&email=…",
  "path": "",
  "query": { "code": "…", "email": "…" }
}
```

`url` is the link exactly as delivered, fragment included; `query` is its query
as an object. Nothing is consumed or rewritten, and the link always opens home.

```ts
import { defineApp } from '@lingxia/logic';

export default defineApp({
  // Cold (before the first page, when onLaunch returned nothing) and warm (before onShow).
  onOpen(link) {
    const { pathname, searchParams } = new URL(link.url);
    // Route from an allowlist. `url` is attacker-reachable: it can come from a
    // scanned code, a push payload, or any email.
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
`onShow` does not see the link.
Never feed a query value straight into `lx.nav.go` as a page name.

## The `/lxapp/` namespace

To target a specific lxapp, page, or channel, use the reserved namespace:

```text
https://<host>/lxapp/open?appId=<appId>&path=<pagePath>&channel=<release|draft>&<pageQuery>
https://app.example.com/lxapp/open?appId=shop&path=pages%2Fdetail%2Findex.html&channel=draft&id=42
```

| Parameter | Required | Description |
|---|---:|---|
| `appId` | No | Target lxapp. Omitted → home. |
| `path` | No | Target page path. Omitted → current/initial page. |
| `channel` | No | `release` or `draft`, as in `lx.nav.go({ app })`. Omitted → the channel the lxapp is already running on, else `release`. |

`https://<host>/lxapp/<appId>/<pagePath>` is the same target in path form.
URL-encode keys and values. Routing parameters are consumed; other parameters
go to the page as its query. Only in this namespace is a malformed URL rejected.
Do not mint product links under `/lxapp/`. Selecting a different channel
replaces the existing session and uses that channel's data; reopening the same
channel preserves its running session.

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
that env's hosts into `app.json` and the [platform wiring](#platform-wiring). The
scaffold leaves App Links off. Each env has its own package id (`.dev` suffix
on `dev`), so each host's `.well-known` file lists the matching id. The OS
association is fixed at install; a prod build that switches its service env
uses that env's hosts for share URLs and in-app checks on the next launch.

Do not put a store URL in `appLinks.hosts`: those hosts open this app.

## Platform wiring

`lingxia build` writes it from `appLinks.hosts`: the Apple associated-domains
entitlement (`applinks:<host>`, iOS and macOS), the Android launcher activity's
`autoVerify` intent filters (between `LingXia AppLinks` markers in
`AndroidManifest.xml`), and the HarmonyOS entry ability's `skills` entry in
`module.json5`. Do not hand-edit these; the build overwrites them.

Keep what the templates already have: the Android launcher activity's
`singleTop` and `MainActivity.onNewIntent` calling `Lingxia.handleAppLink(intent)`
(never `singleTask`: it destroys `LxAppActivity` on each launcher tap), the iOS
`@UIApplicationDelegateAdaptor(LingxiaAppDelegate.self)` (without it a cold link
opens over home), and the macOS delegate's `Lingxia.handleAppLink(url:)` calls.

## Well-known files

Serve from each configured host, over public HTTPS, with no redirects, only the
files your platforms need:

```text
https://app.example.com/.well-known/apple-app-site-association
https://app.example.com/.well-known/assetlinks.json
https://app.example.com/.well-known/applinking.json
```

### Apple

```json
{
  "applinks": {
    "apps": [],
    "details": [
      {
        "appID": "TEAM_ID.com.example.app",
        "paths": ["*"]
      }
    ]
  }
}
```

- No `.json` suffix on the URL; `appID` is Team ID plus bundle id.
- `paths` filters before the app starts: a path outside it never reaches the
  SDK. Cover every product path that should open the app.

### Android

```json
[
  {
    "relation": ["delegate_permission/common.handle_all_urls"],
    "target": {
      "namespace": "android_app",
      "package_name": "com.example.app",
      "sha256_cert_fingerprints": [
        "SHA256_CERT_FINGERPRINT"
      ]
    }
  }
]
```

List every signing certificate (debug, internal, release).

### HarmonyOS

```json
{
  "applinking": {
    "apps": [
      {
        "appIdentifier": "HARMONY_APP_ID"
      }
    ]
  }
}
```

## Native takeover

To land a link on a native screen, do not hand it to the SDK:

| Platform | How |
|---|---|
| iOS | Drop `Lingxia.handleAppLink(url:)` from `.onOpenURL` |
| macOS | Drop it from `application(_:continue:)` and `application(_:open:)` |
| Android | `Lingxia.quickStart(this, deliverAppLinks = false)` |
| HarmonyOS | Override `deliverAppLinks()` in your ability to return `false` |

To split, handle what you need and call the SDK entry point for the rest.

## Testing

```bash
lxdev host applink "https://app.example.com/app/auth/reset-password?code=abc"
```

Warm path only, with the real product URL. The Runner has no configured hosts
and accepts any URL, so host rejection shows only in a product build. Verify
association files with each platform's own tools.
