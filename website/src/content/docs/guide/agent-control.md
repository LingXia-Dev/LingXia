---
title: Agent control
description: Let a local command line or agent drive the product you ship, with the user owning the switch.
sidebar:
  order: 12
---

`lxdev` drives a **development** session. A shipped product can expose its own local interface instead, so a command line or an agent drives the installed app on macOS and Windows. The product decides which surfaces exist; the user decides whether the interface is on.

## Declare the surfaces

```yaml
capabilities:
  appUse: true       # this product's own windows
  computerUse: true  # the whole machine
  browserUse: true   # this product's in-app browser (requires `browser`)
```

- `appUse` — screenshots, the window list, mouse and keyboard on the product's windows; the executable becomes its own command line.
- `computerUse` — any window, synthetic input, the accessibility tree. It implies `appUse`.
- `browserUse` — the product's in-app browser only. External browsers are ordinary machine windows and need `computerUse`.

The running product enforces these. A refused namespace is final.

## The user owns the switch

Declaring ships the ability; the endpoint stays closed until the user turns it on. It is local to the user who launched the app, answers only while the app runs, and exposes only the declared surfaces. LingXia offers no agent-callable way to grant access — the product owns that decision and its settings UI.

From `HostAddon::start_services` (under `#[cfg(feature = "control")]`), call `lingxia_control_runtime::local_control::install(enabled)` with the product's stored preference. `local_control::set_enabled` applies a change at once, and `local_control::is_enabled` reports the live state.

`local_control::subscribe` reports each agent session as `ControlEvent`s: its start, one activity per request (reads, changes or unclassified), and its end (20 s idle, `stop_current_session()`, or access switched off). While an agent is in control the shell shows its own indicator with a Stop button; an agent must never hide or dismiss it.

## The product is its own command

Agent tooling invokes the product executable as `<executable> --cli …`; there is no framework launcher. The product owns its agent skill and how the skill finds the executable — for example, a prod build may write its `current_exe()` path to a product-owned locator file, which dev builds leave alone.

Add product commands in `HostAddon::install_product_cli` with `cli.command(name, about, handler)`; it runs before arguments are parsed, before UI, services or databases start. Register the matching in-app request namespace in `install_host_apis`. Both exist only with the host crate's `control` feature, which the build enables when any of the three capabilities is declared; `start_services` is too late for either.

## Driving a shipped product

Rules for an agent using a product's command line:

- Read `<product> --help` and each leaf's `--help`; prefer `--json`.
- Exit codes: 2 usage, 3 not found, 4 ambiguous, 5 timeout, 6 permission or refusal, 7 unsupported, 8 unavailable, 9 stale handle, 10 failure after the target resolved.
- On macOS, `computerUse` needs Accessibility and Screen Recording, granted to the product itself. Check with `<product> computer permissions --json` before machine-wide work; if a grant is missing, ask the user and stop retrying.
- Pass `--allow-destructive` only when the user asked for the destructive effect.
