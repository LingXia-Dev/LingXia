---
title: Let agents use your app
description: Give the app you ship a command line that a person can switch on for their own agent.
---

People increasingly ask an agent to do things for them. Your desktop app, on macOS and Windows, can let that agent in: through a command line of its own, and only when the person says so.

This is for the app you **ship**. While you develop, `lxdev` does the same job.

## 1. Choose how far an agent may go

```yaml
# lingxia.yaml
capabilities:
  appUse: true        # this app's own windows
  browserUse: true    # its in-app browser
  computerUse: true   # the whole computer
```

Take the smallest that does the job. An agent can reach nothing you did not list. `computerUse` includes `appUse`; `browserUse` needs the `browser` capability.

## 2. Give people a switch

Listing a capability leaves it switched off. The app listens only after the person turns it on, so you need a setting for it. Two calls in your host's Rust code connect it:

- `HostAddon::local_control_at_launch` returns the choice you stored. Without it, the answer is no.
- `local_control::set_enabled` applies a change at once.

Access is for the person signed in to that computer, and only while the app runs. No agent can grant it to itself.

## 3. Agents call your app

Your program is its own command line:

```bash
MyApp --cli --help
```

You can add commands that make sense for your product, such as `MyApp --cli export-report`, in `HostAddon::install_product_cli`. An agent does better with one clear command than with twenty clicks.

## What the person sees

While an agent is at work, the app shows a sign with a **Stop** button. It is drawn by LingXia, and an agent must not hide it. `local_control::subscribe` tells you when an agent begins, what it does and when it ends, if you want to keep a record.

On macOS, `computerUse` also needs the system's Accessibility and Screen Recording permissions, which only the person can give.

## Good to know

- Tell agents about your commands in a skill or a help page of your own; LingXia does not write one for your product.
- LingXia's own commands that destroy something refuse to run without `--allow-destructive`. Give yours the same rule.
