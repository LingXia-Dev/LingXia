---
title: LxApp pages
description: Write a page as a GPU View and its Logic — typed data and actions, local state, navigation, and the WebView alternative.
sidebar:
  order: 5
---

An lxapp is a set of pages. Each page is a View that draws and a Logic that owns state; the bridge connects them.

## One page, two files

```text
pages/notes/
├── index.ts      # Logic: definePage({ data, actions })
└── index.tsx     # View: export function render({ data, actions }), and the page config
```

Every directory under `pages/` with an `index.tsx` is a page, named by its directory; nothing registers it. The View can export the chrome the host draws before Logic runs, written as a literal:

```tsx
import type { PageConfig } from '@lingxia/view';

export const config = { navigationBar: 'none', orientation: 'portrait' } satisfies PageConfig;
```

Modules only Logic uses go in `logic/`, View-only components in `components/`, and types or pure functions both sides import in `shared/`. `lingxia check` reports an import across them.

## Logic owns state and actions

```ts
// pages/notes/index.ts
import { definePage } from '@lingxia/logic';

export default definePage({
  data: { notes: [] as { id: string; text: string }[] },
  actions: page => ({
    add({ text }: { text: string }) {
      page.update(d => { d.notes.push({ id: String(Date.now()), text }); });
    },
    async sync() {
      const res = await fetch('https://api.example.com/notes', { signal: page.signal });
      const notes = (await res.json()) as { id: string; text: string }[];
      page.update(d => { d.notes = notes; });
    },
  }),
});
```

`page.update` is the only way to change `data`; the View receives the change and re-renders. Only what you list under `actions` is callable from the View. Keep `data` JSON-serializable. When a page also needs lifecycle hooks (`onLoad`, `onShow`, `onUnload`, …), use `setup: page => ({ onLoad() { … }, actions: { … } })` instead of `actions`.

## The View renders and calls actions

```tsx
// pages/notes/index.tsx
import { List, useAction, useLocal } from '@lingxia/view';
import type { View } from './$types';

export function render({ data, actions }: View) {
  const draft = useLocal('');
  const add = useAction(actions.add);
  const submit = () => {
    if (!draft.value.trim()) return;
    add.run({ text: draft.value });
    draft.set('');
  };

  return (
    <page title="Notes" className="p-4 gap-3">
      <view className="flex-row gap-2">
        <input bind={draft} onSubmit={submit} aria-label="New note" placeholder="New note" data-testid="note-title"
          className="flex-1 px-3 py-2 rounded-lg border border-line-strong" />
        <button onClick={submit} disabled={add.pending} data-testid="note-add"
          className="px-4 py-2 rounded-lg bg-accent-solid text-on-accent-solid active:opacity-80">
          Add
        </button>
      </view>
      <List className="flex-1" items={data.notes} getKey={note => note.id} data-testid="note-list"
        renderItem={note => <text className="py-2">{note.text}</text>} />
    </page>
  );
}
```

- `./$types` is generated from the page's Logic, so `data` and `actions` are typed and calling an action that does not exist fails the build.
- `useLocal` holds state only this piece of UI shows (a draft, an open menu). It survives hot reload. State Logic reads or keeps goes in `data`.
- `useAction(actions.x)` adds `pending` / `error` to an action call; `run` never throws. `useRead(actions.x, { params })` loads data when the component appears and again when `params` change. An `async *` action streams its results.
- Style with Tailwind classes and theme roles (`bg-surface`, `text-muted`, `border-line`), so pages follow light, dark and high contrast. The build checks every class and reports the ones the renderer cannot draw.
- There are no effects and no DOM: handlers act, Logic answers through `data`.

The [View language guide](../../view/) covers [layout](../../view/layout/), [styling](../../view/styling/), [state and data](../../view/state-and-data/), [lists](../../view/lists-and-scrolling/), [inputs](../../view/inputs-and-forms/), [overlays](../../view/overlays/), [motion](../../view/motion/), [accessibility](../../view/accessibility/) and the rest; every element and utility is in the [View reference](../../reference/view/). For ready-made, accessible components, use [Liuli](../design-system/).

## Navigation

In the View, `<link to={{ page: 'detail', params: { id } }}>` navigates; the target is type-checked against the app's pages. When Logic decides where to go, it calls `lx.nav.go({ page: 'detail', params: { id } })`. Leaving a page unloads it: entering again starts a fresh instance with default `data`. State several pages share belongs in a `defineStore`, and state that must survive a restart in `lx.storage`.

## Accessibility is part of the build

A GPU page's accessibility tree comes from its elements: buttons are named by their text, inputs and sliders need `aria-label`, images need `alt`. The build fails with `VIEW_A11Y` when a control has no name. The same tree is what screen readers read and what `lxdev page snapshot` and tests query.

## Adapt to the room you have

Read `env.sizeClass` (`compact` below 600 logical pixels, `regular` from 600, with a little hysteresis at the edge) from the render's `env` and change the layout; the page re-renders in place, keeping its state. `regular` means room, not desktop. Liuli's `ListDetail` and `Split` give list–detail and two-pane layouts that already adapt. See [Adaptive surfaces](../adaptive-surfaces/).

## Platform APIs

Logic imports `lx`, `definePage`, `defineApp` and every API type from `@lingxia/logic`. It has standard Web APIs (`fetch`, timers, `URL`, streams, `console`) but no DOM. Look up any member with `lingxia api`:

```bash
lingxia api lx.nav.go
lingxia api clipboard
```

Network access and privileges are host grants, not `lxapp.json` fields: by default an lxapp may reach the public network. APIs that act on the **product** (quit, dock badge, host update) are [Control app](../control-app/) only.

## WebView pages

When you already have web code, or need something only a browser engine does, write the View as React or HTML in a WebView with `@lingxia/webview`. Logic, navigation and the tab bar are the same; one lxapp uses one kind for all its pages. A page whose `index.tsx` default-exports a component is a WebView page:

```tsx
// pages/home/index.tsx
import { useView } from '@lingxia/webview/react';
import type page from './index.ts';

export default function Home() {
  const { data, actions } = useView<typeof page>();
  return <button onClick={() => actions.increment()}>{data.count}</button>;
}
```

`@lingxia/webview/react` mirrors the GPU View's hooks (`useEnv`, `useAction`, `useRead`, `useChannel`); HTML pages use `getView`, `subscribeView` and `pageReady` from `@lingxia/webview`. Size spacing and columns with CSS and container queries.

The three kinds of View reach page data and text differently:

| View | Page data and actions | Text | Why |
| --- | --- | --- | --- |
| GPU | `import type { View } from './$types'` | `t(key)` from `@lingxia/view` | The build writes `$types` from the page's Logic; `render` reruns on every update and language switch. |
| React WebView | `useView<typeof page>()` | `useText()` from `@lingxia/webview/react` | Hooks re-render on an update or a language switch. |
| HTML WebView | `getView<typeof page>()` with `subscribeView` | `t(key)` from `@lingxia/webview/bridge` with `subscribeLanguage` | Nothing re-renders for you, so the page subscribes and draws again. |

## Develop and verify

Save a GPU View file and the running page swaps in place, keeping page and Logic state; a Logic or `lxapp.json` change rebuilds and reopens the lxapp. Then exercise the change and assert it — the loop is in [Development workflow](../development-workflow/).
