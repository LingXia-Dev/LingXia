---
title: Design system (Liuli)
description: Ready-made buttons, fields, lists and charts that follow your theme on every platform.
---

**Liuli** (琉璃) is LingXia's component library. It saves you from drawing yet another button, and from working out how a date picker should behave with a screen reader.

| Package | What is in it |
|---|---|
| `@liulidesign/core` | Buttons, fields, lists, dialogs, sheets, navigation, icons |
| `@liulidesign/charts` | Line, bar, pie, scatter and other charts |
| `@liulidesign/jinshu` | [A document editor](../jinshu/) for people and their agents |

New projects already have `core`. Add another with `npm install @liulidesign/charts`.

## Use a component

Import it from its own path. There is no stylesheet and nothing to wrap your app in.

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

## Find a component

Describe what you want to see:

```bash
lingxia ui search "a row with a status"
lingxia ui info Button        # its props, and where the examples are
```

You can also start from a whole page, such as settings or sign-in, with its Logic and tests:

```bash
lingxia ui patterns
lingxia ui scaffold settings prefs
```

## Make it look like yours

One color is a whole theme. Put it in `theme.json`:

```json
{ "accent": "#0f766e" }
```

Light mode, dark mode and high contrast follow from it. If you want more say, set single colors, corner radius or a font as well. See [Theme](../../view/theme/).

```bash
lingxia theme preview
lingxia theme preview themes/ink.json
lingxia theme preview --shots out/
lingxia theme check
```

On macOS and Windows, preview opens a sample workspace without building an app. Without a file, it shows the theme of the app or lxapp you are in, or LingXia's own. It also picks up `theme.json` in a plugin or a folder without a project.

Pick a phone in the Runner to see the narrow layout. The sample does not show `shell`, which only the app's window uses. Use `lingxia dev` for your own pages.

Save the theme or a file it extends to update the sample. If a save fails, the terminal names the file and the last good theme stays visible. Press 1–4 to pick a look, Space or Enter to cycle, and q to quit.

`--shots out/` captures each look after it draws, then exits without waiting for input. It replaces only `light.png`, `dark.png`, `high-contrast-light.png` and `high-contrast-dark.png` in that folder. If a capture fails, the command exits with an error.

`lingxia theme check` finds text that would be hard to read. The build runs the same checks and stops if contrast is too low.

New lxapps follow the host's theme. Give an lxapp its own `theme.json` only when its pages need a different look.

## Glass

Menus and pickers are glass without your doing anything. For a button that floats over content, write `variant="glass"`. Keep glass for things that float; text people read belongs on a solid ground. Where someone has asked for less transparency, or the device is too slow, LingXia draws a solid color instead.

## Let people choose

You can offer a settings page where people pick their own color and corners. The [Control app](../control-app/) sets it with `lx.control.preferences.theme`, which can also check a choice for readability and repair it.

## Good to know

- Liuli is below version 1.0, so a component's props can still change between versions.
- It works in GPU pages, not in React or HTML pages.
- Your own fonts and design tokens go in `theme/index.css`, which the build applies to every page.
