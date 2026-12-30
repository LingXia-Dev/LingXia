<!-- Generated from the doc file by scripts/generate.mjs; do not edit. -->

# JinshuDiff

What changed between two versions of a Jinshu document, block by block, with words struck and inserted. Status: preview.

```ts
import { JinshuDiff } from '@liulidesign/jinshu/JinshuDiff';
```

JinshuDiff matches blocks by `id`. It shows changes to the title and Markdown front matter first, then block changes in document order. The pinned summary steps through the changes. Unchanged passages fold away.

## Examples

### A draft against the saved version

```tsx
import { createDocument, heading, paragraph } from '@liulidesign/jinshu/schema';
import { JinshuDiff } from '@liulidesign/jinshu/JinshuDiff';

const saved = createDocument({
  blocks: [heading(2, 'Limits', { id: 'h1' }), paragraph('A limit says where a function goes.', { id: 'p1' }), paragraph('Old note.', { id: 'p2' }), paragraph('Unchanged.', { id: 'p3' })],
});
const draft = createDocument({
  blocks: [heading(2, 'Limits', { id: 'h1' }), paragraph('A limit says where a function heads.', { id: 'p1' }), paragraph('Unchanged.', { id: 'p3' }), paragraph('New exercise.', { id: 'p4' })],
});

/** A draft against the saved version: one block changed, one removed, one added. */
export function Revision() {
  return <JinshuDiff before={saved} after={draft} data-testid="diff" />;
}
```

### Inline: words, always

```tsx
import { callout, createDocument, heading, paragraph } from '@liulidesign/jinshu/schema';
import { JinshuDiff } from '@liulidesign/jinshu/JinshuDiff';

const policy = createDocument({
  blocks: [
    heading(2, 'Refunds', { id: 'r1' }),
    paragraph('Refunds are issued within 30 days of purchase.', { id: 'r2' }),
    callout('info', [paragraph('Digital items are not refundable once downloaded.', { id: 'r3p' })], { title: 'Note', id: 'r3' }),
  ],
});
const revised = createDocument({
  blocks: [
    heading(2, 'Refunds', { id: 'r1' }),
    paragraph('Refunds are issued within 14 days of purchase, to the original payment method.', { id: 'r2' }),
    callout('warning', [paragraph('Digital items are not refundable once downloaded.', { id: 'r3p' })], { title: 'Note', id: 'r3' }),
  ],
});

/** Inline: every changed text shows its words struck and inserted in place; a change with no text, like a callout's tone, shows before and after. */
export function Inline() {
  return <JinshuDiff before={policy} after={revised} mode="inline" data-testid="inline" />;
}
```

### Block: before and after, always

```tsx
import { callout, createDocument, heading, paragraph } from '@liulidesign/jinshu/schema';
import { JinshuDiff } from '@liulidesign/jinshu/JinshuDiff';

const policy = createDocument({
  blocks: [
    heading(2, 'Refunds', { id: 'r1' }),
    paragraph('Refunds are issued within 30 days of purchase.', { id: 'r2' }),
    callout('info', [paragraph('Digital items are not refundable once downloaded.', { id: 'r3p' })], { title: 'Note', id: 'r3' }),
  ],
});
const revised = createDocument({
  blocks: [
    heading(2, 'Refunds', { id: 'r1' }),
    paragraph('Refunds are issued within 14 days of purchase, to the original payment method.', { id: 'r2' }),
    callout('warning', [paragraph('Digital items are not refundable once downloaded.', { id: 'r3p' })], { title: 'Note', id: 'r3' }),
  ],
});

/** Block: each changed block shown before and after, for edits too heavy to read word by word. */
export function Block() {
  return <JinshuDiff before={policy} after={revised} mode="block" data-testid="block" />;
}
```

### No changes

```tsx
import { createDocument, heading, paragraph } from '@liulidesign/jinshu/schema';
import { JinshuDiff } from '@liulidesign/jinshu/JinshuDiff';

const saved = createDocument({
  blocks: [heading(2, 'Limits', { id: 'h1' }), paragraph('A limit says where a function goes.', { id: 'p1' }), paragraph('Old note.', { id: 'p2' }), paragraph('Unchanged.', { id: 'p3' })],
});

/** Two equal documents. */
export function NoChanges() {
  return <JinshuDiff before={saved} after={saved} data-testid="same" />;
}
```

## Props

| Prop | Type | Default | Description |
| --- | --- | --- | --- |
| `before` | `JinshuDocument \| null` |  | The earlier document. |
| `after` | `JinshuDocument \| null` |  | The later document. |
| `diff` | `DocumentDiff \| null` |  | A diff made in Logic with `diffDocuments`, for a long document. |
| `mode` | `JinshuDiffMode` | `'smart'` | `smart` shows words for a light edit and the whole block for a heavy one; `inline` always words; `block` always whole blocks. |
| `labels` | `JinshuDiffLabels` | `"Before" and "After"` | What the two versions are called over a block shown as it was and as it is, such as their dates. |
| `resolveSrc` | `((src: string) => string)` |  | Turns a stored media address into one the page can load. |
| `onLinkClick` | `((href: string, details: { readonly blockId: string; }) => void)` |  | Opens a link in a rendered block. Without this handler links are plain text. |
| `className` | `string` |  |  |
| `data-testid` | `string` |  |  |

- `before` + `after` | `diff`: props from one side only.

## Anatomy

| Part | Element | Required | Description |
| --- | --- | --- | --- |
| root | `<view>` | yes | The summary, then the changes in document order. |
| summary | `<view>` | yes | A bar with the number of changes, or that there are none, a badge per kind, and the stepper. |
| counts | `<view>` | yes | The total and one badge each for added, changed, removed and moved. |
| stepper | `<view>` | no | Previous and Next, with the position: "2 / 5"; each step scrolls to that change and rings it. |
| entries | `<view>` | yes | The changes and the folded runs between them. |
| expand | `<button>` | no | A dashed row standing for unchanged blocks; pressing it shows them. |
| change | `<view>` | no | One change, in a card tinted by its kind: of the title, a Markdown file's front matter, or a block. |
| changeHeader | `<view>` | no | The change's kind and the block's type. |
| words | `<text>` | no | A modified block's text with removed words struck through and inserted words underlined. |
| sides | `<view>` | no | A heavily modified block, before then after, each labeled, by `labels` when given. |
| attributes | `<view>` | no | Attribute changes that have no text: a callout's tone, an image's size. |

## What an app may override

- `className`: classes merged after the component's own, so they win.
- Scale tokens it reads, set in the app's stylesheet under `@theme`: `--text-caption`, `--text-footnote`, `--text-body`, `--radius-control`, `--radius-container`.
- Color roles it paints with, set by the theme: `accent`, `danger`, `danger-soft`, `info`, `info-soft`, `line`, `success`, `success-soft`, `surface`, `surface-sunken`, `text`, `text-muted`.

## Accessibility

- Pattern: none.
- Name: none; its content is read.
- Description: none.
- Each card names its kind in words (added, removed, moved, changed), so the tint is never the only sign.
- Short inline edits have a screen reader label with the old and new words. Long edits can span several text elements.
- Removed words are struck through and insertions underlined. Whole blocks have before and after labels.
- Previous and Next update the position beside them, a status message.

| Contrast | Pair | Minimum | Light | Dark |
| --- | --- | --- | --- | --- |
| removed words | `danger` on `danger-soft` | 4.5:1 | 4.53:1 | 4.77:1 |
| inserted words | `success` on `success-soft` | 4.5:1 | 4.68:1 | 6.45:1 |
| text in an added card | `text` on `success-soft` | 4.5:1 | 14.33:1 | 11.76:1 |
| text in a removed card | `text` on `danger-soft` | 4.5:1 | 14.12:1 | 12.22:1 |
| before label | `danger` on `danger-soft/50` over `surface` | 4.5:1 | 4.86:1 | 5.15:1 |
| after label | `success` on `success-soft/50` over `surface` | 4.5:1 | 4.99:1 | 7.07:1 |
| step position | `text-muted` on `surface` | 4.5:1 | 5.89:1 | 6.64:1 |

Ratios are computed from @lingxia/view/theme and rounded down.

## Guidance

- Do: Read revised Markdown with `markdownToDocument(text, { previous: before }).doc` so matching blocks keep their ids.
- Do: Use `smart` for inline edits and whole-block rewrites.
- Do: Compute the diff in Logic with `diffDocuments` and pass `diff` for a long document, so the page does not.
- Do: Use it beside the history, or before an agent's save, to show what will be kept.
- Don't: Use it to review an agent's change as it happens; the editor marks those blocks and offers undo for the batch.

## Limits

- Text cannot be selected. Custom blocks show their type and fallback text.
- The comparison cannot merge versions or accept changes.

Related: JinshuEditor, JinshuView, Badge.
