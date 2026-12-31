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

One colour is a whole theme. Put it in `theme.json`:

```json
{ "accent": "#0f766e" }
```

Light mode, dark mode and high contrast follow from it. If you want more say, set single colours, corner radius or a font as well. See [Theme](../../view/theme/).

```bash
lingxia theme preview    # see your app in it
lingxia theme check      # find text that would be hard to read
```

The build checks too. It stops when text and background are too close to read.

An lxapp without a `theme.json` takes the look of its host. In an app made of several lxapps, delete the file from each, and they all look like one.

## Glass

Menus and pickers are glass without your doing anything. For a button that floats over content, write `variant="glass"`. Keep glass for things that float; text people read belongs on a solid ground. Where someone has asked for less transparency, or the device is too slow, LingXia draws a solid colour instead.

## Let people choose

You can offer a settings page where people pick their own colour and corners. The [Control app](../control-app/) sets it with `lx.control.preferences.theme`, which can also check a choice for readability and repair it.

## Good to know

- Liuli is below version 1.0, so a component's props can still change between versions.
- It works in GPU pages, not in React or HTML pages.
- Your own fonts and design tokens go in `theme/index.css`, which the build applies to every page.
