---
title: Ship it
description: Turn your project into installers and store packages, sign them, and publish updates.
---

This page takes you from a working project to something people can install, and shows how to update it later.

## Build something people can install

```bash
lingxia package -p macos
```

This makes a release build and puts the finished files in `dist/macos/`.

| Platform | You get |
|---|---|
| Android | An APK, or an AAB for Google Play with `--dist play` |
| iOS | An IPA |
| macOS | A signed, notarized app, once your credentials are set |
| Windows | An installer (NSIS), an MSIX, or both with `--format nsis,msix` |
| HarmonyOS | A package for AppGallery |

iOS and macOS apps are built on a Mac, Windows apps on Windows.

## Sign it

Every system wants to know who made an app. Development builds are signed for testing only. For release you need:

| Platform | What to get |
|---|---|
| Android | A keystore you make once with `keytool`, and keep for the life of the app |
| iOS | An Apple Developer account |
| macOS | A Developer ID certificate, and an App Store Connect key for notarization |
| Windows | A code-signing certificate, for apps you hand out yourself. The Microsoft Store signs for you |
| HarmonyOS | A Connect API client from AppGallery Connect. `lingxia account login harmony` stores it, and the CLI makes the certificate and profile |

`lingxia account login apple` stores Apple credentials on your computer, outside the project. For Android, put the keystore's path and passwords in `android/keystore.properties`, which git ignores.

:::caution
Back up your Android keystore. Without it, you cannot update an app that people have installed.
:::

## Development and release builds

`--env` chooses which servers and which app id the build uses. `--release` chooses how it is compiled.

```bash
lingxia build --env dev               # for yourself
lingxia build --env prod --release    # as people will get it
```

A dev build has its own app id, so both can sit on one phone. `lingxia package` uses `prod` unless you say otherwise.

## Send updates

There are two ways to reach people after the first install:

- **Through a store**, like any other app. `lingxia store --help` shows what can be sent from the terminal.
- **From an update server of your own**, for single lxapps, and for hosts you hand out yourself on Android, macOS and Windows: `lingxia publish`. LingXia does not provide such a server, and its protocol is not documented yet, so begin with the stores if you have none.

Updates from a server are signed. You [make a key pair](https://github.com/LingXia-Dev/LingXia/blob/main/docs/skill/cli/distribution.md#update-signing-keys), keep the private half secret, and put the public half under `update.trustedPublicKeys` in `lingxia.yaml`. The host then installs only what your key signed. An update to one lxapp takes effect the next time it starts.

## Before you ship

1. Run your tests on a real phone: start `lingxia dev -p ios` (or `android`), then `lxdev test` in a second terminal.
2. Look at every page in dark mode, with large text and in each language you offer.
3. Install the packaged file itself on a clean device and open it.
