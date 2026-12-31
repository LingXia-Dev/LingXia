---
title: Testing
description: Write tests that use your app the way a person does, and run them on real devices.
---

A LingXia test runs **in your real app**. It taps, types and looks, on a phone or in the Runner, so when it passes, the feature works there.

## Write a test

```ts
// tests/pages/notes.test.ts
import { test, expect } from '@lingxia/test';

test('a saved note appears in the list', { start: { page: 'notes' } }, async t => {
  const view = t.app.view;
  await view.getByRole('textbox', { name: 'Title' }).fill('Groceries');
  await view.getByRole('button', { name: 'Add' }).click();
  await expect(view.testId('note-list')).toContainText('Groceries');
});
```

It opens a page, does something, and says what should be true. `start` opens the app afresh on that page. If you have used Playwright, you will feel at home.

## Run it

Start `lingxia dev` first. Then:

```bash
lxdev test                                  # everything in tests/
lxdev test tests/pages/notes.test.ts        # one file
lxdev test --grep notes                     # by name
lxdev test --changed                        # what your edits can affect
lxdev test --last-failed                    # what failed last time
```

Each run writes a report to `test-results/`. Open `report.html`.

## Find things as people do

Use the role and the name: `getByRole('button', { name: 'Add' })`. It is how a screen reader finds the button, so the test also shows that your page can be used with one. For something without a name, such as a list, give it a `data-testid` and use `testId`.

Do not search by class. Classes change whenever the design does.

## Wait for something, not for a time

`expect` keeps looking until what you expect is there, or until time runs out. That is why you never need a pause:

```ts
await expect(view.testId('total')).toHaveText('€ 42');
```

A test with a fixed pause passes on your computer and fails on a slower one.

## Try what goes wrong

The interesting cases are the unhappy ones. Answer a request yourself with `t.app.network.route(pattern, handler)`, return an error, and see whether the page says something useful.

## Start clean

Tests share the app's saved data, so one can trip over what another left. Run them on an empty copy, and your own data stays as it is:

```bash
lxdev test --profile empty
```

Inside a test, `t.defer` runs clean-up at the end, whether it passed or not.

## Fast tests without an app

Some things need no device. These run in plain Node, in milliseconds:

- **Logic**: `mount(page)` from `@lingxia/logic/testing` runs a page's actions, so you can look at its `data`.
- **A page's content**: `render(file, { data })` from `@lingxia/view/testing` renders a page, so you can look for its buttons and texts.

Put them in `tests/logic/` and run them with `npm test`:

```ts
// tests/logic/packing.test.ts
import assert from 'node:assert/strict';
import { test } from 'node:test';
import { createLxMock, mount } from '@lingxia/logic/testing';
import home from '../../pages/home/index.ts';

test('add puts an item on the list', async () => {
  const lx = createLxMock({
    storage: { get: async () => undefined, set: async () => {} },
  });
  const page = await mount(home, { lx });
  await page.actions.add({ text: 'Head torch' });
  assert.ok(page.data.items.some(item => item.text === 'Head torch'));
  await page.unmount();
});
```

The test stands in for storage, so nothing is really saved. Layout, real input and the device itself still need `lxdev test`.

## What is worth a test

Test what would hurt if it broke unnoticed: saving, paying, signing in, and the bug you just fixed. Leave colours and spacing to your eyes.

## Good to know

- A test for a bug you have not fixed yet can stay: `test.fail` expects it to fail, and tells you when it starts to pass.
- Tests run in English unless you add `--language`.
- Give passwords with `--secret-arg`. They are hidden in reports.
