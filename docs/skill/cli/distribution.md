# Distribution

Publishing, signing, OS stores, and developer credentials.
Flags: `lingxia <cmd> --help`.

Packages land in `dist/<platform>/`; names include the project, version, and
`-dev` for dev builds, plus platform-specific format/architecture suffixes.
Rebuilding replaces matching artifacts. `dist/<platform>/manifest.json` records
what the last `lingxia package` produced (format, file, sha256); `publish`,
`store submit`, and `install` take artifacts from it and refuse a file that
changed since.

## `lingxia publish`

Uploads a package to the LingXia server (OS stores are `lingxia store`).

- `lingxia publish` in an lxapp or lxplugin project builds it, then uploads the
  id, version, and `minRuntime` of the built package's `lxapp.json` or
  `lxplugin.json`. Both archives require `minRuntime`. If plugin source omits
  it, the CLI writes its base Runtime line at patch zero.
- Publishing an lxapp to release resolves plugin ranges against the app's
  `minRuntime` and pins versions and digests in the archive. Publish the
  plugins first. Draft keeps the declared ranges.
- Give a plugin fix a higher version than the latest release for its target
  Runtime. The CLI must be able to verify the previous release on that line.
- For prod plugin dependencies signed with a different key, set
  `LINGXIA_PLUGIN_PUBLIC_KEYS` to one or two comma-separated trusted public
  keys. Otherwise the CLI verifies with the publishing key's public half.
- `lingxia publish <PACKAGE|DIR>` uploads a host package `lingxia package`
  wrote (Android APK, macOS or Windows update zip), from any directory; a
  `dist/<platform>` directory resolves to its manifest's update payload.
  `--dry-run` only prints the resolved path, for checks before upload. The platform
  comes from the package's layout; `lingxiaId`, `productVersion`, and `env`
  from its `app.json`. An `--env` other than the package's is an error. No
  `--channel`.
- Token: `--token`, `LINGXIA_PUBLISH_TOKEN`, or the wallet
  (`lingxia account login lingxia --env prod --token …`, keyed by server + env).

Draft lxapp publishes (`--channel draft`) print an HTTPS `/lxapp/open` URL
on the publish server origin. Scan it with `lx.pick.code()` in a host using that
server and open what it names: read `appId` and `channel` from the URL and call
`lx.nav.go({ app, channel })`; the scan opens nothing by itself. Interactive terminals show a QR code (PNG on supported image terminals,
text otherwise); redirected output keeps only the URL. HTTP servers cannot
produce this HTTPS scan trigger. The link selects the draft channel, not a
fixed package revision; opening preserves the normal update lifecycle.

### Update signing keys

`prod` publishes need `--update-signing-key` (or
`LINGXIA_UPDATE_SIGNING_KEY`), draft channel included; `dev` may be
unsigned. A prod host switched to the dev service accepts unsigned
lxapps/plugins on any channel; prod-service packages and host updates still
require signatures. The CLI signs; never hand-build `signed` /
`signatures`.

The value is one base64url (no `=`) 32-byte Ed25519 seed. Prefer the
environment variable so the seed stays out of shell history. Put 1 or 2
matching public keys under
[`update.trustedPublicKeys`](../app/project.md#update); store updates need none.

```bash
node --input-type=module -e '
import { generateKeyPairSync } from "node:crypto";
const { privateKey } = generateKeyPairSync("ed25519");
const { d: seed, x: pub } = privateKey.export({ format: "jwk" });
console.log("seed:", seed);
console.log("public:", pub);
'
```

Paste `public:` into `update.trustedPublicKeys`. Pass `seed:` as
`LINGXIA_UPDATE_SIGNING_KEY`.

```bash
LINGXIA_UPDATE_SIGNING_KEY=<seed> lingxia publish --env prod
```

### Server default

Set a per-user server with `lingxia account login lingxia --server …`, which
writes `~/.lingxia/cli/config.toml`; `--lingxia-server` wins. Publish never
reads the server from `lingxia.yaml` or the package.

```toml
[publish.lingxiaServer]
dev = "http://localhost:8080"
prod = "https://prod.example.com"
```

## App signing

`lingxia account` stores credentials under `~/.lingxia/`; environment variables
override them. Development signing (Apple ad-hoc, Android debug keystore)
does not satisfy store distribution requirements.

| Platform | Model | What you provide |
|---|---|---|
| macOS | Developer ID + notarization | App Store Connect API key + Developer ID Application certificate |
| iOS | Provisioning profile + distribution certificate | via your Apple Developer account / Xcode |
| Android | Self-managed keystore | a release keystore (`keytool`) |
| Windows | Authenticode, or self-signed MSIX | a code-signing cert, or `--self-signed` |
| Harmony | AGC certificate + provisioning profile | AGC Connect API client credentials |

### macOS

Direct distribution needs two credentials from the same team:

| Credential | Used for | Stored by |
|---|---|---|
| App Store Connect API key | notarization | `lingxia account login apple --mode key` |
| Developer ID Application certificate + key | code signing | login keychain, or `lingxia account login apple --mode developer-id` |

```bash
lingxia account login apple --mode key \
  --key-id <KEY_ID> --issuer-id <ISSUER_ID> \
  --private-key-path AuthKey_XXXX.p8 --team-id <TEAM_ID>

lingxia account login apple --mode developer-id --p12 DeveloperID.p12   # optional
```

A `.p12` must include the certificate's private key (export both from Keychain
Access). Env overrides, each group complete: `LINGXIA_APPLE_KEY_PATH` /
`_KEY_ID` / `_ISSUER_ID`, and `LINGXIA_APPLE_DEVELOPER_ID_P12` /
`_P12_PASSWORD` / `_IDENTITY`.

### iOS

Sign in with `lingxia account login apple`. Password login follows Xcode: on a
paid team, Account Holder or Admin gets an App Store IPA; other roles get
device development profiles. `--mode key` signs an IPA with no interactive
login, for CI. Embedded extensions need matching profiles and capabilities.

### Android

Generate a keystore once and keep it for the app's life:

```bash
keytool -genkeypair -v -keystore release.jks -storetype PKCS12 \
  -alias upload -keyalg RSA -keysize 2048 -validity 10000
```

The Gradle build reads `RELEASE_STORE_FILE` (relative to `android/`) /
`RELEASE_STORE_PASSWORD` / `RELEASE_KEY_ALIAS` / `RELEASE_KEY_PASSWORD` from
`android/keystore.properties` (git-ignored), then from env vars of the same
names. All four → release-signed; otherwise debug-signed.

`--dist sideload` (default) builds an APK for sideloading and Chinese stores;
`--dist play` builds an AAB for Google Play, with this keystore as upload key.
It drops permissions Play restricts: `REQUEST_INSTALL_PACKAGES` and the
`READ_MEDIA_*` ones. `lx.pick.media` then opens the system photo picker on
Android 13+. To keep one, declare it in `android/app/src/main/AndroidManifest.xml`.

### Windows

- Formats: `nsis` (default Setup EXE), `portable`, `zip` (portable ZIP), `msix`.
  Use `lingxia package --format nsis,msix` to build release formats together.
  Direct formats also produce `*-windows.zip` with update metadata and the
  installers built in that run, so build every direct format you ship
  together. Publish that archive unchanged for direct updates. MSIX uses the
  Store/App Installer.
- The icon is the committed `windows/AppIcon.ico`; after changing the app icon
  run `lingxia icon <AppIcon.png> --platform windows`.
- Authenticode: a certificate in the current user's store and
  `LINGXIA_WINDOWS_CERT_SHA1` (its thumbprint). `LINGXIA_WINDOWS_REQUIRE_SIGNING=1`
  makes missing credentials fatal; `LINGXIA_SIGNTOOL` and
  `LINGXIA_WINDOWS_TIMESTAMP_URL` are optional. MSIX `windows.publisher` must
  match the certificate subject.
- Localized MSIX names need Windows SDK `makepri.exe` (beside `makeappx.exe`,
  or `LINGXIA_MAKEPRI`); without it the MSIX shows `productName` in every language.
- MSIX requires `windows.publisher`. For local MSIX installation, use
  `--format msix --self-signed`, which may omit it (stand-in
  `CN=LingXia Local Test`). Store uploads can be unsigned; Microsoft signs
  distribution packages.
- Store validation requires MSIX `PublisherDisplayName` to equal Partner
  Center's; set `windows.publisherDisplayName` (the default derived from a
  `CN=<GUID>` publisher is not enough).
- The first install downloads WebView2 when it is missing.

### Harmony

The CLI resolves AGC credentials and manages the signing key, certificate, and
profile. `harmony.vendor` is written to `AppScope/app.json5` `vendor` at build
time; without it `vendor` is left empty, never a placeholder.

## `lingxia account`

`login`/`logout <provider>` (Apple modes `key`, `password`, `developer-id`,
`app-password`; `lingxia` is a LingXia server publish token), `status` (with
what each Apple team can sign, upload and read), `forget --platform` to
re-resolve this checkout's credential selection, and read-only `list`:
`lingxia account list apple <teams|certificates|identifiers|devices|profiles>`,
`lingxia account list harmony <appids|devices|certificates|profiles>`.

## `lingxia store`

`submit` uploads; `status` queries. Package first: the artifact is the one
`dist/<platform>/manifest.json` records for the store (Harmony `.app`, iOS
App Store–signed `.ipa`, Google Play `.aab`). Store records
and default tracks live in the platform blocks of `lingxia.yaml`; credentials
come from `lingxia account` or complete provider-specific env groups.

Readable artifact identities are checked against `lingxia.yaml` before login;
unsupported formats print a note. The CLI never submits for review or invites
testers. Processing completion is not review approval.

`--platform` takes `ios`, `macos`, `harmony`, `windows`, and the Android stores `googleplay`,
`xiaomi`, `oppo`, `honor` (records in `android.googlePlayStore` / `oppoStore` / `honorStore`;
Xiaomi needs none; credentials from the matching `lingxia account login`).

### Microsoft Store

- Partner Center: create the app and complete an initial submission with age
  ratings. Associate an Entra application and grant it the Manager role.
- `lingxia account login windows`: Tenant ID, Client ID, Client Secret. Login saves
  credentials; submit/status verify access. CI uses `LINGXIA_WINDOWS_TENANT`,
  `LINGXIA_WINDOWS_CLIENT_ID`, and `LINGXIA_WINDOWS_CLIENT_SECRET` together.
- Copy Partner Center's Product identity: Package/Identity/Name →
  `windows.store.identityName` (the MSIX Identity Name only; NSIS, update feeds
  and the taskbar keep `windows.appId`), Package/Identity/Publisher →
  `windows.publisher`, Package/Properties/PublisherDisplayName →
  `windows.publisherDisplayName`; `windows.store.appId` is the Store ID.
- The CLI uploads a ZIP containing the package. Existing pending submissions
  block uploads; finish or remove them in Partner Center.
- `--wait` and `--json` are Apple and Harmony only.

```bash
lingxia package --platform windows --env prod --format msix
lingxia store submit --platform windows
```

### Google Play

- Play requires API 36: set `targetSdk` and `compileSdk` under `android` in
  `lingxia.yaml`, and in `android/app/build.gradle.kts` for a build outside the
  CLI. A host left at 35 builds without a warning.
- Upload the app's first bundle in Play Console; the API takes the ones after it.
- `lingxia account login googleplay --service-account-json <key.json>`: a
  service account invited under Users and permissions, with the right to
  release to the track.
- The upload is a draft release on `--track` (default `internal`); roll it out
  in the console. Each upload needs a higher `productVersion`.

```bash
lingxia package --platform android --env prod --dist play
lingxia store submit --platform googleplay
```

### Apple

The same upload appears in App Store and TestFlight after processing;
omit `--track`. A `--env dev` package goes to the app for its `.dev` bundle
id, which needs its own App Store Connect record; other stores take prod
packages only. Configure export compliance and tester groups in App Store
Connect. External testing may need beta review.

Uploading takes an App Store Connect API key, or an Apple ID with an
App-specific password from account.apple.com
(`lingxia account login apple --mode app-password`). `--wait` and `store status`
read App Store Connect and need the API key.

```bash
lingxia store submit --platform ios --wait --json
```

### Harmony

AppTest uploads to the test area, waits for package parsing, then
creates and binds an invitation-test draft. `--release-notes` supplies its
description (1–50 characters); `--test-version-id <id>` (with `--track apptest --wait`)
reuses an existing draft. Configure testers and submit test review in AppGallery Connect:

```bash
lingxia store submit --platform harmony --track apptest --wait --json
```

JSON includes `submission_id` and optional `test_version_id`. Omit `--track`
(or use `production`) to upload to the production draft.
