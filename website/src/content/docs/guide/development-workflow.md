---
title: Development workflow
description: Start a LingXia dev session, reload the changed layer, drive the running app, and verify the result.
sidebar:
  order: 10
---

LingXia separates session lifetime from live automation:

- `lingxia dev` builds, installs or launches, and owns the dev session.
- `lxdev` connects to that session to inspect, drive, test and read logs. It never starts or stops one.

## Start a session

For an interactive terminal:

```bash
lingxia dev                  # Ctrl-C ends the session
lingxia dev -p android       # the host app on a connected phone
```

For scripts and agents, start in the background. The command returns once the session is ready; if the build fails or the app is not ready in time, it stops what it started and exits non-zero with the end of its log:

```bash
lingxia dev --background
lxdev status --check         # session, host and app readiness
lingxia dev stop
```

There is one session per project and platform: running `lingxia dev` again takes over the old one. Different platforms run side by side. To work on a standalone lxapp on a phone that has a dev host installed, run `lingxia dev -p android`, `ios` or `harmony` in the lxapp; it pairs the phone the first time.

## Reload the layer that changed

| You changed | What happens |
|---|---|
| GPU View code (`index.tsx`, `components/`) | Save — the pages swap in place, keeping page and Logic state |
| Logic, `lxapp.json`, other lxapp files | Save — the lxapp rebuilds and reopens |
| `theme.json` | Save — the open pages restyle without a rebuild |
| `lingxia.yaml`, native Rust, platform projects | Re-run `lingxia dev` |

A page that fails to compile keeps running and the error, with `file:line:col`, is printed in the `lingxia dev` terminal. `lingxia check` lists every type and authoring error without building.

## Close the verification loop

A successful build is only the start. Done means you watched the change work:

1. Navigate to the page: `lxdev app nav go notes`.
2. Use it: `lxdev page fill '[data-testid="note-title"]' Groceries`, `lxdev page click '[data-testid="note-add"]'`.
3. Assert the effect: the page outline (`lxdev page snapshot`, `lxdev page snapshot --role button --name Add`; act on a node with `--ref eN`) and Logic state (`lxdev app eval`).
4. Check `lxdev logs` for new warnings and errors (`lxdev logs --level warn`).

On a GPU page a selector matches test ids, roles, labels and `data-*` props. A GPU page has no DOM: `lxdev page eval` is for WebView pages only, and Logic state is always `lxdev app eval`. Take a screenshot (`lxdev page screenshot`, or `lxdev host screenshot` for the whole window) only when the change is visual.

## Command families

| Family | Target |
|---|---|
| `status` | the running sessions; `--check`: readiness of session, host and app |
| `logs` | combined native, View, Logic and automation logs (`-f` follows) |
| `app` | lxapp lifecycle, navigation by page name, Logic `eval` |
| `page` | the current page, GPU View or WebView: `snapshot`, `query`, `click`, `fill`, `select-option`, `type`, `press`, `scroll`, `wait`, `screenshot`; `frame` and `hud` for GPU frame pacing |
| `test` | `@lingxia/test` cases in the running app |
| `mock` / `network` | who answers the app's calls (mocks, real backend, a scenario); what Logic fetched and who answered |
| `host` | the host's windows, chrome (tab bar, navigation bar), toasts and dialogs, real OS gestures, app links |
| `browser` | the in-app browser's tabs |
| `simulate` | the Runner's simulated device, fold posture, orientation, appearance, language and text size |
| `desktop` | the local desktop OS outside the app; needs no session |

Use `lxdev <family> <command> --help` for exact flags.

## Multiple sessions

Inside a project, `lxdev` uses that project's session; elsewhere, the only running one. With several candidates it refuses to guess:

```bash
lxdev status
lxdev --session ios app current
```

`--session` takes a name (`lingxia dev --name`), a platform, `platform@<project-dir>` or the number from `lxdev status`, and goes before the family name.

## Mocks

Put handlers under `mocks/` to answer the app's network calls during development. `lingxia dev --mock all` answers every call from mocks from the first request; `lxdev mock all|none|use <scenario>|reset` switches live.

## Keep repeatable behavior as tests

Turn what you verified into `lxdev test` cases with `@lingxia/test`, and unit-test page Logic and GPU View components in Node. See [Testing](../testing/).
