---
title: Design system (Liuli)
description: Build GPU pages from Liuli's accessible components and charts, and find the right part from the command line.
sidebar:
  order: 6
---

**Liuli** (琉璃) is LingXia's design system for GPU View pages: buttons, fields, menus, sheets, lists, tables, list–detail layouts and more, plus a charts package. Components are TSX source compiled with your pages, so each one is the same pixels and the same accessibility tree on Android, iOS, macOS, HarmonyOS and Windows. Liuli is in preview; components may still change.

| Package | What it holds |
|---|---|
| `@liulidesign/core` | Controls, fields, rows, dialogs and sheets, navigation, layout parts (`ListDetail`, `Split`, `TopBar`), icons |
| `@liulidesign/charts` | Line, bar and pie charts, sparklines and stat tiles |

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
      <Button label="Save" variant="primary" isDisabled={!name.value}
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

`search` prints each match's name, import path and summary, best first; `info` shows a part's import, its props (required first) and where its documentation with examples is. `lingxia skill install` (also run by `lingxia new` and `lingxia dev`) installs Liuli's own agent skill into the project, so an AI assistant knows the components too.

## Theme

Liuli and your own classes read the same theme roles (`bg-surface`, `text-muted`, `bg-accent-solid`, …), so they follow light, dark and high contrast together. Give an lxapp its own look with a `theme.json` at its root; one accent colour derives the rest:

```bash
lingxia theme new       # start a theme file from one accent seed
lingxia theme check     # every contrast pair in light, dark and high contrast
lingxia theme preview   # run the lxapp in the Runner under its theme
```

The build fails when a role pair misses its contrast. Without a `theme.json`, pages use the host's theme. Styling and themes in depth: [Styling](../../view/styling/).

Your own tokens (`@theme`, `@utility`, `@font-face`) go in `theme/index.css`; the build applies it to every page, so pages never import it. The build also writes the theme's type, radius, spacing and motion steps to `.lingxia/theme/tokens.css`. Add `"names": "@liulidesign/core"` to `theme.json` and that file carries Liuli's names too; `@import "../.lingxia/theme/tokens.css";` in `theme/index.css` lets the editor complete them, and a WebView page's Tailwind entry imports it to follow the theme.
