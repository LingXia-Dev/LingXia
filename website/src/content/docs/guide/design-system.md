---
title: Design system (Liuli)
description: Build GPU pages from Liuli's accessible components and charts, and find the right part from the command line.
sidebar:
  order: 6
---

**Liuli** (琉璃) is LingXia's design system for GPU View pages: buttons, fields, menus, sheets, lists, tables, list–detail layouts and more, plus packages for charts and block documents. Components are TSX source compiled with your pages, so each one has the same layout and the same accessibility tree on Android, iOS, macOS, HarmonyOS and Windows. Liuli has its own version line, still below 1.0; a component’s props can change between versions.

| Package | What it holds |
|---|---|
| `@liulidesign/core` | Controls, fields, rows, dialogs and sheets, navigation, layout parts (`ListDetail`, `Split`, `TopBar`), icons |
| `@liulidesign/charts` | Line, bar, pie, scatter, radar, heatmap, treemap and other charts, sparklines and stat tiles |
| `@liulidesign/jinshu` | Jinshu (锦书), a block document that people and agents edit together: a viewer, an editor and a diff |

Liuli works only with GPU View pages, not WebView pages.

## Add it

```bash
npm install @liulidesign/core @liulidesign/charts
```

There is no stylesheet and no provider to set up. Colours come from your app's theme, and every visible or spoken string is a prop.

```tsx
import { useLocal } from '@lingxia/view';
import { Button } from '@liulidesign/core/Button';
import { TextInput } from '@liulidesign/core/TextInput';
import type { View } from './$types';

export function render({ actions }: View) {
  const name = useLocal('');
  return (
    <page className="p-4 gap-3">
      <TextInput bind={name} label="Name" />
      <Button label="Save" variant="primary" disabled={!name.value}
        onClick={() => actions.save({ name: name.value })} />
    </page>
  );
}
```

Import each component from its own path (`@liulidesign/core/Button`, `@liulidesign/charts/LineChart`).

## Find the right part

Reach for a Liuli component before composing primitives. The `lingxia ui` command searches the catalogues of your project's dependencies by what the user sees:

```bash
lingxia ui search "a row with a status"
lingxia ui info Button
```

A whole page is a command away too: `lingxia ui patterns` lists the shapes and `lingxia ui scaffold <pattern> <page>` writes one, with its Logic, messages and tests.

`search` prints each match's name, import path and summary, best first; `info` shows a part's import, its props (required first) and where its documentation with examples is. `lingxia skill install` (also run by `lingxia new` and `lingxia dev`) installs Liuli's own agent skill into the project, so an AI assistant knows the components too.

## Theme

Liuli and your own classes read the same theme roles (`bg-surface`, `text-muted`, `bg-accent-solid`, …), so they follow light, dark and high contrast together. Give an lxapp its own look with a `theme.json` at its root. One colour is a whole theme:

```json
{ "accent": "#0f766e" }
```

Light, dark and high contrast are worked out from it. Write more only where you want something else, such as `colors`, `radius` or `font`.

```bash
lingxia theme new       # start a theme file from one accent seed
lingxia theme check     # every contrast pair in light, dark and high contrast
lingxia theme preview   # run the lxapp in the Runner under its theme
```

The build fails when a role pair misses its contrast. Without a `theme.json`, pages use the host's theme. Everything a theme can say: [Theme](../../view/theme/).

**Glass.** Menus, pickers and action sheets are glass by themselves. For a control that floats over content, pass `variant="glass"` to a `Button`, `IconButton` or `ButtonGroup`, or put `glass-regular` on an element of your own. Keep what people read solid. High contrast, reduced transparency and devices that cannot afford glass get solid fills, so check both looks; `"glass": "solid"` in `theme.json` turns it off. More in [Styling](../../view/styling/#glass-on-floating-controls).

**Themes people make.** The app's [Control app](../control-app/) can offer a settings page that changes the product's colours, corners and glass with `lx.control.preferences.theme`. `check` says whether a choice is readable, and `repair` moves one that is not. An lxapp with its own `theme.json` keeps it.

Your own tokens (`@theme`, `@utility`, `@font-face`) go in `theme/index.css`; the build applies it to every page, so pages never import it. The build also writes the theme's type, radius, spacing and motion steps to `.lingxia/theme/tokens.css`. `@import "../.lingxia/theme/tokens.css";` in `theme/index.css` lets the editor complete them, and a WebView page's Tailwind entry imports it to follow the theme.

## Jinshu

`@liulidesign/jinshu` (锦书) puts a block editor in a page of your app, for documents that a person and
their agents write together. Text is edited where it is read, so nothing jumps between reading and
editing, and `/` inserts any block: headings, lists, tables, code, equations, columns, or a type of your own.

The document lives in Logic. One source per key loads and saves it, and every page that shows the
document binds to that source:

```ts
// pages/doc/index.ts
import { definePage } from '@lingxia/logic';
import { createJinshuSources, emptyJinshuPageState } from '@liulidesign/jinshu/source';
import { api } from '../../shared/api';

const documents = createJinshuSources((key: string) => ({
  load: () => api.load(key),                                             // { doc, version }
  save: ({ doc, baseVersion }) => api.save(key, doc, baseVersion),       // { status: 'saved', version }
}));

export default definePage({
  data: { doc: emptyJinshuPageState() },
  setup(page) {
    const shown = documents.bind(page, (d, doc) => { d.doc = doc; });
    return {
      onLoad() { void shown.show('notes'); },
      actions: { syncDoc: documents.serve },
    };
  },
});
```

```tsx
// pages/doc/index.tsx
import { JinshuEditor } from '@liulidesign/jinshu/JinshuEditor';
import type { View } from './$types';

export function render({ actions }: View) {
  return (
    <page className="bg-canvas">
      <JinshuEditor channel={actions.syncDoc} docKey="notes" scrollable className="grow basis-0 min-h-0 px-4" />
    </page>
  );
}
```

An agent writes through the same source, and the person stays in charge of the result:

- **Marked** — a block an agent changed carries a mark, and one press undoes that change without touching the person's own.
- **Suggested** — in `suggest` mode an edit waits in place, word by word, to be accepted or rejected. An agent's edit to the block being typed in becomes a suggestion on its own.
- **Connected** — `createJinshuTools({ documents })` returns five agent tools (`jinshu_list`, `_read`, `_edit`, `_undo`, `_save`) for the host to offer its agent.

Documents are stored as JSON or, with `format: 'markdown'`, as ordinary Markdown files. `JinshuView` reads a
document and `JinshuDiff` compares two versions. Jinshu is for one person and their agents. What
changed in another window, by an agent or in the file itself is merged, or the person is asked; there is no live
co-editing.
