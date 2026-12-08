<!-- Generated from the doc file by scripts/generate.mjs; do not edit. -->

# CopyButton

A button that puts text on the clipboard, for pasting in another app. Status: preview.

```ts
import { CopyButton } from '@liulidesign/core/CopyButton';
```

CopyButton copies its `text` when pressed and says so: a tick and a "Copied" bubble, or "Could not copy" when the platform refuses. The copy is real: other apps paste it. The page's Logic writes it with `lx.clipboard.writeText`, so the app writes no clipboard code. CodeBlock has one built in.

## Examples

### A link to share, copied with words on the button

```tsx
import { CopyButton } from '@liulidesign/core/CopyButton';

/** Sharing a list: the link, and a button that copies it with words on it. */
export function InviteLink() {
  const link = 'https://notes.example.com/s/q3-plan';
  return (
    <view className="gap-2">
      <text className="text-footnote text-muted">Anyone with the link can view</text>
      <view className="flex-row items-center gap-3">
        <text className="grow basis-0 min-w-0 truncate text-body text-text select-text">{link}</text>
        <CopyButton text={link} label="Copy link" data-testid="invite" />
      </view>
    </view>
  );
}
```

### An icon beside a value

```tsx
import { Code } from '@liulidesign/core/Code';
import { CopyButton } from '@liulidesign/core/CopyButton';

/** A value to paste into another app, with an icon button beside it. */
export function Inline() {
  return (
    <view className="flex-row items-center gap-1">
      <text className="text-body text-text select-text"><Code text="LX-7F2C-91QA" /></text>
      <CopyButton text="LX-7F2C-91QA" data-testid="code" />
    </view>
  );
}
```

## Props

| Prop | Type | Default | Description |
| --- | --- | --- | --- |
| `ref` | `ElementHandle` |  | A `useElement()` handle on the button: to focus it from code, as a Popover's `initialFocus`. |
| `text` (required) | `string \| (() => string)` |  | What a press puts on the clipboard. A function runs at the press, for text that costs something to build. |
| `label` | `string` |  | Words on the button: "Copy link". Without them it is an icon button named "Copy" in the page's language. |
| `size` | `ButtonSize` | `'sm'` |  |
| `variant` | `ButtonVariant` | `'ghost' as an icon, 'secondary' with a label` |  |
| `onCopy` | `((text: string) => void)` |  | Runs once the text is on the clipboard, with that text: to count copies or move on, not to copy. |
| `className` | `string` |  |  |
| `data-testid` | `string` |  | On the button, and on the bubble as `<testid>-status`. |

## Anatomy

| Part | Element | Required | Description |
| --- | --- | --- | --- |
| root | `<view>` | yes | The IconButton, or with `label` the Button, and what the bubble is placed against. |
| bubble | `<view>` | yes | After a press: "Copied" or "Could not copy" above the button, in the inverse of the page, for a moment. |
| bubbleText | `<text>` | yes | The bubble's words, read as a status. |

## What an app may override

- `className`: classes merged after the recipe's, so they win.
- The recipe, `copyButtonRecipe` from `@liulidesign/core/CopyButton/recipe`: the classes of each part, to style an element of your own to match. The component does not read a changed copy.
- Scale tokens it reads, set in the app's stylesheet under `@theme`: `--text-footnote`, `--shadow-raised`, `--radius-control`.
- Colour roles it paints with, set by the theme pack: `surface`, `text`.

## Accessibility

- Pattern: button.
- Name: label.
- Description: none.
- Enter, Space: Copies.
- Press target: sm 32 px, md 40 px, lg 48 px.
- The bubble is a status: a screen reader says "Copied" without moving focus.
- An icon button is renamed "Copied" while the tick shows, so the change is not only visual.

| Contrast | Pair | Minimum | Light | Dark |
| --- | --- | --- | --- | --- |
| bubble text | `surface` on `text` | 4.5:1 | 16.26:1 | 13.87:1 |

Ratios are computed from @lingxia/view/theme and rounded down.

## Guidance

- Do: Put it beside what it copies: a link, a code, an address.
- Do: Give it a `label` where the icon alone is not clear: "Copy link".
- Do: Pass a function as `text` for text that costs something to build, such as a whole table as CSV.
- Don't: Copy anything other than what the person sees beside the button.
- Don't: Write the clipboard call yourself in `onCopy`; it runs after the copy, for counting or moving on.

Related: Button, IconButton, CodeBlock.
