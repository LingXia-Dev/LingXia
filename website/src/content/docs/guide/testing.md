---
title: Testing
description: Write repeatable cases with @lingxia/test, run them in the live app with lxdev test, and unit-test Logic and Views in Node.
sidebar:
  order: 11
---

LingXia tests run **inside the running app**, not against a simulation. `lingxia dev` owns the session; `lxdev test` loads your cases into it and drives the real Logic and the real pages — GPU View or WebView. A passing case means the behavior works on that platform.

Cases are written with `@lingxia/test` (a scaffolded project already depends on it). They run on a test worker **on the target** (phone or desktop Runner), separate from Logic and pages, so `fetch('http://127.0.0.1:…')` reaches the device's loopback. Keep `@lingxia/test` on the same version as your CLI.

## Write a case

```ts
// tests/pages/notes.test.ts
import { test, expect } from '@lingxia/test';

test('saving a note lists it', { start: { page: 'notes' } }, async (t) => {
  await t.app.view.testId('note-title').fill('Groceries');
  await t.app.view.getByRole('button', { name: 'Save' }).click();
  await expect(t.app.view.testId('note-list')).toContainText('Groceries');
});
```

- `{ start: { page } }` relaunches the app on that page before the body.
- `t.app.view.testId(id)` finds the element with `data-testid="id"`; `getByRole(role, { name })` finds it by its accessibility role and name, the same tree screen readers use. Give elements a stable `data-testid` rather than matching on styling.
- `expect(locator)` retries until the condition holds or times out; `expect(value)` checks once.
- Await every action: the case is talking to another process.

Read a page's Logic `data` or call its actions directly with `t.app.page<typeof page>({ name })`, and evaluate in Logic with `t.app.logic.eval(({ lx }) => …)` — only for what the UI cannot show. Trigger the behavior under test through the UI.

## Wait, never sleep

State arrives when it arrives. Wait for the condition you care about:

```ts
await expect(t.app.view.testId('total')).toBeVisible();
await expect.poll(async () => {
  const response = await fetch(statusUrl);
  return (await response.json()).status;
}).toBe('submitted');
```

A fixed delay is the most common source of a test that passes on your machine and fails in CI. Register cleanup with `t.defer` so it runs on success or failure. Fake Logic's network with `t.app.network.route(pattern, handler)` to reach error and loading states through the real data layer.

## Organize by what breaks

| Directory | Holds |
| --- | --- |
| `tests/api/` | Logic contracts — what `lx.*` and your actions return and reject |
| `tests/pages/` | Page behavior — rendering, input, navigation within a page |
| `tests/flows/` | User journeys that cross pages |

## Run

```bash
lingxia dev --background
lxdev test                          # everything under tests/
lxdev test tests/pages/notes.test.ts:12
lxdev test --grep checkout
lxdev test --changed                # only tests the uncommitted work can affect
lxdev test --last-failed            # what failed last time
lingxia dev stop
```

Iterate with `--changed` or a file path, fix with `--last-failed`, and run everything once before pushing. Pass values with `--arg key=value` (read with `t.arg('key')`); a `--secret-arg` value is shown as `***` in every report. The app runs in `en-US` unless you pass `--language`.

Results print as they finish and are written to `test-results/<run-id>/` (`report.html`, `report.json`, `junit.xml`). `lxdev test report` prints the last run again.

## Park work without deleting it

```ts
test.skip('resumes an interrupted upload', { reason: 'needs the retry API' });

test('reconnects an offline client', async (t) => {
  const offline = await findOfflineClient(t);
  if (!offline) t.skip('this account has no offline client');
  // …
});

test.fail('rejects an over-quota upload', { expected: { code: 'E_QUOTA' } }, async (t) => {
  await uploadLargeFile(t);
});
```

`test.fail` declares a known-broken case: the expected failure is reported as `xfail`, and a body that completes is an unexpected pass that fails the run. Name the failure you expect, so a different one still fails.

## Unit tests in Node

Behavior that needs no device runs faster in Node with any test runner (`node --test`, vitest):

- **Page Logic** — `mount(page, { params, lx })` from `@lingxia/logic/testing` runs a page's `definePage` with a mock `lx` (`createLxMock`), so you can call actions and assert `data`.
- **GPU View components** — `render(file, { data })` from `@lingxia/view/testing` renders a page; find elements by role and name as a screen reader does (`getByRole('button', { name: 'Save' })`), act with the device tests' verbs (`click`, `fill`, `type`, `press`, `selectOption`) and read `text`, `value` and `checked` back.

Layout, real input and the platform's behavior still need `lxdev test` on a device.

## Behavior worth a permanent test

A permanent case earns its keep when it protects a contract that must not silently change: what an API returns, what a page does with input, what a journey guarantees end to end. One-off visual polish is better served by looking at the running app.
