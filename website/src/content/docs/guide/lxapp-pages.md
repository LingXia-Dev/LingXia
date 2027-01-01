---
title: Pages and logic
description: Add pages, move between them, load data from a server, and keep the right state in the right place.
---

If you have not yet, [build your first app](../first-app/) before this page. It explains data, actions and `render`, which everything here uses.

## Add a page

A page is a folder under `pages/` with two files. There is nothing to register.

```text
pages/
├── home/
└── notes/
    ├── index.ts      what it does
    └── index.tsx     what it looks like
```

For a common kind of page, such as settings, sign-in or a chat, start from a pattern:

```bash
lingxia ui patterns
lingxia ui scaffold settings prefs   # writes pages/prefs/
```

## Move between pages

In the View, give a button a place to go:

```tsx
<button to={{ page: 'detail', params: { id: item.id } }}>
  <text>{item.text}</text>
</button>
```

Inside a sentence, use `<link to>` in the same way. The page that opens says which parameters it takes, and the build checks both sides:

```ts
// pages/detail/index.ts
import { definePage, type } from '@lingxia/logic';

export default definePage({
  params: type<{ id: string }>(),
  data: { id: '' },
  setup: page => ({
    onLoad({ id }) {
      page.update(d => { d.id = id; });
    },
  }),
});
```

When Logic decides, for example after signing in, it navigates itself:

```ts
await lx.nav.go({ page: 'detail', params: { id } });
```

A page under another one keeps its data, so Back shows it as it was. A page someone has left is gone, and opening it again starts fresh. Choose where to keep things by how long they must last:

| What | Where |
|---|---|
| A half-typed word, an open menu | `useLocal` in the View |
| What this page shows | `data` in its Logic |
| What several pages share, such as a cart | A store: see below |
| What must survive a restart | `lx.storage` |

A store is a small object that every page's Logic can import:

```ts
// logic/cart.ts
import { defineStore } from '@lingxia/logic';

export const cart = defineStore({ items: [] as string[] });
```

Change it with `cart.update(d => { … })`. A page shows it by adding `follow: { cart: cart.pick(s => s.items) }`, and gets it as `data.cart`.

## Load from a server

Logic does the fetching. `page.signal` cancels the request if the page closes first.

```ts
// pages/notes/index.ts
import { definePage } from '@lingxia/logic';

type Note = { id: string; text: string };

export default definePage({
  data: { notes: [] as Note[] },
  actions: page => ({
    async sync() {
      const res = await fetch('https://api.example.com/notes', {
        signal: page.signal,
      });
      if (!res.ok) throw new Error(`The server answered ${res.status}`);
      const notes = (await res.json()) as Note[];
      page.update(d => { d.notes = notes; });
    },
  }),
});
```

`fetch` does not fail by itself when the server answers with an error, so check `res.ok`.

In the View, `useAction` tells you whether the call is still running and whether it failed, so you can show both:

```tsx
// pages/notes/index.tsx
import { List, useAction } from '@lingxia/view';
import { Button } from '@liulidesign/core/Button';
import type { View } from './$types';

export function render({ data, actions }: View) {
  const sync = useAction(actions.sync);
  return (
    <page title="Notes" className="p-4 gap-3">
      <Button label="Refresh" loading={sync.pending} onClick={() => sync.run()} />
      {sync.error
        ? <text className="text-danger">That did not work. Try again.</text>
        : null}
      <List className="flex-1" items={data.notes} getKey={note => note.id}
        renderItem={note => <text className="py-2">{note.text}</text>} />
    </page>
  );
}
```

`List` draws only the rows on screen, so a long list stays fast. To load as soon as the page appears, without a button, return the data from an action and read it in the View: `const notes = useRead(actions.notes)`. It has `value`, `pending` and `error`.

## Style it

Use Tailwind classes. For color, prefer names that say what a thing is, such as `bg-surface`, `text-muted` or `border-line`, over fixed colors: they follow your theme, dark mode and high contrast. The build checks every class and tells you about any it cannot draw.

## Everyone can use it

The page's structure is also what a screen reader reads. A button is named by its text, a text field needs a label and a picture needs `alt`. If a control has no name, the build stops with `VIEW_A11Y`. Your tests find things by the same names, so this pays off twice.

## Use the device

`lx` covers files, camera, clipboard, notifications and more. Look things up from the terminal:

```bash
lingxia api clipboard
lingxia api lx.nav.go
```

Or browse the [Logic API](../../reference/logic-api/).

Tilt, heading and shakes are on the page, as they stop when it hides: `lingxia api page.sensors`. In a View, use [`useMotion` and `useCompass`](../../view/state-and-data/#tilt-and-heading-usemotion-and-usecompass).

## Good to know

- Shared code has a home: `logic/` for Logic only, `components/` for the View only, `shared/` for types and plain functions both use. `lingxia check` complains when one reaches into the other.
- `data` travels between the two halves as JSON. Keep dates as strings or numbers, and leave out functions.
- A page can ask for no navigation bar or a fixed orientation:

  ```tsx
  import type { PageConfig } from '@lingxia/view';

  export const config = {
    navigationBar: 'none',
    orientation: 'portrait',
  } satisfies PageConfig;
  ```

- An action written as `async *` streams: the View gets each piece as it comes. New projects greet you this way.

## React or HTML pages

If you already have web code, choose React or HTML when you run `lingxia new` without `-y`. Logic stays the same. A React page looks like this:

```tsx
// pages/home/index.tsx
import { useView } from '@lingxia/webview/react';
import type page from './index.ts';

export default function Home() {
  const { data, actions } = useView<typeof page>();
  return <button onClick={() => actions.increment()}>{data.count}</button>;
}
```

`@lingxia/webview/react` has the same hooks: `useEnv`, `useAction`, `useRead`. An HTML page reads its data with `getView` and `subscribeView` from `@lingxia/webview`, and redraws itself.

## Next

The [View language](../../view/) covers everything a page can draw: [layout](../../view/layout/), [styling](../../view/styling/), [lists](../../view/lists-and-scrolling/), [forms](../../view/inputs-and-forms/), [motion](../../view/motion/). If you know React, begin with [Coming from React](../../view/coming-from-react/).
