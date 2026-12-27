<!-- Generated from the doc file by scripts/generate.mjs; do not edit. -->

# JinshuEditor

A Jinshu document, edited block by block, with history, saving, and a review of what an agent changed or asks. Status: preview.

```ts
import { JinshuEditor } from '@liulidesign/jinshu/JinshuEditor';
```

JinshuEditor edits a Jinshu document where it is read: each block keeps the reader's geometry, so moving between reading and editing does not jump. Text blocks edit in place; tables, code, folds, callouts, columns and media have their own editors, and `/` inserts any block. On a live `channel` the source keeps the history, the save state and the review: an agent's change is marked at each block it touched, with a bar to view or undo that batch; its suggestions and save requests wait in one queue; and an agent at work shows a mark the person can stop. A paste from a web page, a word processor or Markdown keeps its headings, lists, links and marks, and in a Markdown document (`format`) the menus offer only what Markdown holds. Source mode edits the whole document as Markdown text and applies only the changed blocks, in one undo step.

## Examples

### A draft the page holds

```tsx
import { useLocal } from '@lingxia/view';
import { callout, codeBlock, createDocument, heading, list, listItem, mathBlock, paragraph, table } from '@liulidesign/jinshu/schema';
import { applyOps } from '@liulidesign/jinshu/schema';
import { JinshuEditor } from '@liulidesign/jinshu/JinshuEditor';

const draft = createDocument({
  title: 'Limits',
  blocks: [
    heading(2, 'What a limit says', { id: 'h1' }),
    paragraph('A limit describes where a function heads.', { id: 'p1' }),
    mathBlock('\\lim_{x \\to 1} \\frac{x^2 - 1}{x - 1} = 2', { id: 'm1' }),
    list('bullet', [listItem('Definition', { id: 'i1' }), listItem('Exercises', { id: 'i2' })], { id: 'l1' }),
    callout('tip', [paragraph('Sketch the graph before you compute.', { id: 'c1p' })], { title: 'Tip', id: 'c1' }),
    table(['Week', 'Topic', 'Due'], [['3', 'Limits', 'Friday'], ['4', 'Continuity', 'Next Friday']], { id: 't1' }),
    codeBlock('const f = (x: number) => x * x;\nf(2);', { language: 'ts', id: 'k1', filename: 'square.ts' }),
  ],
});

/** The editor on a document the page holds: each edit comes back as ops the page applies. */
export function Draft() {
  const doc = useLocal(draft);
  return <JinshuEditor doc={doc.value} onOps={ops => doc.set(applyOps(doc.value, ops).doc)} confirmLeave={false} data-testid="draft" />;
}
```

### Handing blocks to the app's agent

```tsx
import { useLocal } from '@lingxia/view';
import { createDocument, heading, paragraph } from '@liulidesign/jinshu/schema';
import { applyOps } from '@liulidesign/jinshu/schema';
import { JinshuEditor } from '@liulidesign/jinshu/JinshuEditor';

const notes = createDocument({
  title: 'Meeting notes',
  blocks: [heading(2, 'Decisions', { id: 'n1' }), paragraph('Ship the reader first; the editor follows in May.', { id: 'n2' }), paragraph('Open: who owns the migration?', { id: 'n3' })],
});

/** Each block's menu offers to hand it to the app's agent; the app opens its own conversation with it. */
export function AskAgent() {
  const doc = useLocal(notes);
  const asked = useLocal<string>('');
  return (
    <view className="gap-3">
      <JinshuEditor
        doc={doc.value}
        onOps={ops => doc.set(applyOps(doc.value, ops).doc)}
        onAskAgent={ids => asked.set(ids.join(', '))}
        confirmLeave={false}
        data-testid="ask-agent"
      />
      {asked.value !== '' && <text className="text-footnote text-muted">{`Handed to the assistant: ${asked.value}`}</text>}
    </view>
  );
}
```

## Props

| Prop | Type | Default | Description |
| --- | --- | --- | --- |
| `channel` | `JinshuChannelAction` |  | The page's `syncDoc` action, which Logic answers with `source.serve`: edits, history, saving, the review queue and agent changes all go through the source. |
| `docKey` | `string` |  | Which document `channel` serves. |
| `doc` | `JinshuDocument` |  | The document, held by the page, when there is no `channel`; each edit comes back through `onOps`. |
| `onOps` | `((ops: readonly AnyJinshuOp[]) => void)` |  | The ops of each edit to `doc`, for the page to apply with `applyOps`. |
| `readOnly` | `boolean` | `false` | Locks editing in place: same layout, scroll and selection, editing chrome hidden; for a toggle or a permission that arrives late. A page that only reads uses `JinshuView`. |
| `tools` | `readonly JinshuEditorTool[]` | `['find', 'history'], with 'source' for a Markdown document` | The utilities in the bottom bar. Review, agent marks and save state always show when they occur. |
| `toolbar` | `JinshuEditorToolbar` | `'sticky'` | `sticky` pins the bottom formatting bar and any open top search or review bar while scrolling; `static` lets them scroll with the document. |
| `typewriterMode` | `boolean` | `false` | Typewriter scrolling: while a text block is edited, the caret's line stays at the middle of the scroll. |
| `focusMode` | `boolean` | `false` | Focus mode: while a block is edited, every other block is dimmed. |
| `toolbarActions` | `Child` |  | Extra quiet action(s) beside the status controls at the end of the bottom bar. |
| `fileActions` | `Child` |  | The app's action(s) where the stored file is missing or unreachable, e.g. opening it again: in the notice, or in place of a document that could not load. Save as joins the notice's while changes are unsaved. |
| `onAskAgent` | `((blockIds: readonly string[]) => void)` |  | Hands blocks to the app's agent as context; offered in each block's menu when set. |
| `confirmLeave` | `boolean` | `true` | Confirm before leaving (`useConfirmLeave`) while the draft has unsaved changes. |
| `saveStatus` | `JinshuEditorSaveStatus` |  | Where saving stands; on a live `channel` the source sends it. The toolbar shows it, with Save or Retry; anything but `saved` keeps the leave guard up. |
| `saveAction` | `(() => void \| Promise<unknown>)` |  | Saves a page-held `doc`: the toolbar's Save and the leave dialog's Save and leave call it. Return a promise to leave only once it resolves; a rejection stays. Without it (and without a `channel`) no Save is offered. |
| `nav` | `JinshuNavHandle` |  | From `useJinshuNav()`, shared with an `Outline` that lists its headings. Without `scrollable`, give `nav.onVisibleChange` to the `<scroll>` holding the editor; either way an agent change's View hides while the change is on screen. |
| `scrollable` | `boolean` | `false` | Scrolls itself: give it a bounded height (`grow basis-0 min-h-0` in a column) in place of a `<scroll>` around it. It hears its own scroll, so `nav` needs no `onVisibleChange` given anywhere. |
| `openAt` | `string` |  | A top-level block to open at, once: where an agent's change landed (a tool result's `page`). |
| `format` | `JinshuFormat` |  | The document's file format; on a live `channel` the source's. In `markdown` the editor offers only what Markdown holds. |
| `filePolicy` | `FilePolicy` |  | As on JinshuView. |
| `mediaPolicy` | `MediaPolicy` |  | As on JinshuView. |
| `resolveSrc` | `((src: string) => string)` |  | As on JinshuView. |
| `customBlocks` | `Readonly<Record<string, CustomBlockRenderer>>` |  | Renderers for the app's own block types, keyed by `x-scope-name`; they edit through their attributes. |
| `customInlines` | `Readonly<Record<string, InlineAtomRenderer>>` |  | Renderers for the app's own inline atoms, keyed by `x-scope-name`. |
| `onLinkClick` | `((href: string, details: { readonly blockId: string; }) => void)` |  | As on JinshuView. |
| `onFileClick` | `((src: string, details: { readonly blockId: string; readonly action: JinshuEditorFileAction; }) => void)` |  | As on JinshuView. |
| `className` | `string` |  |  |
| `data-testid` | `string` |  |  |

## Anatomy

| Part | Element | Required | Description |
| --- | --- | --- | --- |
| root | `<view>` | yes | The editor: any open top search or review bar, the document, then the bottom bar. |
| header | `<view>` | no | Stays in view at the top when open: find and replace, activity, the change bar, and the review queue. Absent at rest so switching from reading shifts nothing. |
| footer | `<view>` | no | Docked at the bottom of the scroll, which the document scrolls under (above the keyboard on a phone): one centered row of the formatting and insert pill, then the quiet utilities `tools` names and the save state; the status wraps under the pill only when both cannot fit. Absent while `readOnly` locks editing. |
| toolbar | `<view>` | no | The floating capsule at the start of the bottom bar: undo and redo (on a live `channel`), quick image and table inserts, block type (`Paragraph ▾`), inline marks, link, equation and `+` insert. |
| saved | `<view>` | no | The quiet save state at the bottom bar's end, from `saveStatus`; Save or Retry takes its place while there is something to save. |
| wordCount | `<text>` | no | How long the document is, beside the save state at the bottom bar's end: Chinese, Japanese and Korean by character, other text by word. Not shown on a phone. |
| findBar | `<view>` | no | Find and replace across all the text the reader sees, in lists, tables, containers and columns too: next and previous, Match case, Regular expression (`$1` in the replacement), Replace and Replace all, with where the current match is in the count. The current match's block is marked, and its text where it is drawn; other matches' blocks more faintly. |
| history | `<view>` | no | The edit history: who changed what, in the reader's language, with undo and redo of each step. |
| activity | `<view>` | no | An agent reading or writing here, named, with Stop; its next edit is refused once stopped. |
| agentBar | `<view>` | no | The change bar for the latest agent batch: who changed how many blocks while the person was here or away, with View (steps through that batch's blocks; hidden while all of them are on screen, given a `nav` on the scroll) and Undo for that batch only; dismissing it shows the batch before. |
| queue | `<view>` | no | One item at a time of what waits for the person: a conflict, an agent's save request, its suggestions in document order. |
| canvas | `<view>` | yes | The document, at the reader's measure. |
| source | `<view>` | no | Source mode: the whole document as one Markdown text, parsed back into blocks on leaving, with any warnings or a refusal above it. |
| title | `<button>` | no | The document's title; pressing it edits it. |
| block | `<view>` | yes | One block, with a start-edge mark when an agent changed it. |
| blocks | `<view>` | yes | The blocks in order. A block dragged by its grip, or held on a phone, follows the pointer while the others make room; the drop is one undo step, the same move as the block menu's. Not in a read-only editor. |
| gutter | `<view>` | no | On a desktop, beside the hovered block: the grip, insert below, and the block menu (move, duplicate, turn into, select, ask the agent, delete). |
| grip | `<view>` | no | A block's drag handle, in the gutter on a desktop; on a phone a held block lifts instead. Focused, arrows move the block. |
| moved | `<text>` | no | Read, never drawn: the place a moved block landed at, or that a replaced file landed. |
| textEditor | `<view>` | no | The field a text block becomes while edited, in the block's own type. |
| objectBlock | `<view>` | no | A table, media, divider, columns or `x-` block, nested ones too. A first press selects it, outlined in accent, and only then reach its controls; with a mouse a play control plays on that press. Selected media shows its caption, or in Markdown its alt text, to edit in place, and a replacement's progress over the old file. |
| bubbleBar | `<view>` | no | With a mouse or trackpad, beside the selected words in a text block: the same marks as the bottom toolbar, above the words or below where there is no room. |
| selectionBar | `<view>` | no | The selected block's labeled actions: replace, an image's width, a file's display, a columns block's count and layout, delete, and more, on one line: a choice too long to sit inline is a menu button showing the current one. A nested block's bar shows its path on a line of its own above them, the block around it then the block itself: tapping the level not selected switches to it, and a columns block stepped up to from a child keeps the way back down. In the dock on a phone; over the block with a mouse, held to the top while it scrolls. |
| suggestions | `<view>` | no | An agent's suggestions for a block, each with its note, accept and reject. |
| slashMenu | `<view>` | no | The `/` menu of block types, filtered as the person types. |
| trailing | `<button>` | no | The empty line after the last block; pressing it starts a new paragraph. |

## What an app may override

- `className`: classes merged after the component's own, so they win.
- Scale tokens it reads, set in the app's stylesheet under `@theme`: `--spacing-control-sm`, `--text-caption`, `--text-footnote`, `--text-title`, `--shadow-raised`, `--radius-control`, `--radius-container`, `--radius-checkbox`.
- Color roles it paints with, set by the theme: `accent`, `accent-soft`, `canvas`, `danger`, `danger-soft`, `focus`, `info`, `info-soft`, `line`, `line-strong`, `success`, `success-soft`, `surface`, `surface-overlay`, `surface-raised`, `surface-sunken`, `text`, `text-faint`, `text-muted`, `warning-soft`.

## Accessibility

- Pattern: none.
- Name: none; its content is read.
- Description: none.
- Enter in a text block: ends it and starts a new paragraph below; in an empty list item, leaves the list.
- Arrow up and down in a text block: move to the text block above or below; in the `/` menu, move through its choices.
- Escape: leaves the field, keeping the edit; in the `/` menu, closes it.
- Backspace at a block's start: turns a heading into a paragraph; merges any other text block into the one above.
- Tab and Shift+Tab in a list item: indent it under the item above, or bring it out a level.
- Mod+B, Mod+I: bold or italic over the selection or the word at the caret.
- Mod+K: adds or edits a link.
- Mod+1 to Mod+4, Mod+0: turn the block into a heading of that level, or back into a paragraph.
- Mod+/: opens or closes the `/` menu.
- Mod+F: opens find and replace, when `tools` has `find`.
- On selected media: Enter, Space, Backspace, Escape, arrows: edit the caption (or alt text), play or preview, delete, step out to the block around it and then none, move to the block above or below; Tab reaches the bar.
- On a selected columns block: Enter: go back into the child it was left from, else its first block.
- Arrows, Home, End on a block's grip: move the block a place, or to the start or end.
- Mod+Shift+ArrowUp and ArrowDown: move the block being edited or selected one place, the caret kept (Apple keyboards; other platforms use the block menu).
- Mod+Shift+C: copies the block being edited or selected as Markdown.
- Enter in the find field: moves to the next match; in the replacement field, replaces the current one.
- Enter, arrows in a table cell: Enter moves down a row and adds one at the end; up and down move between rows.
- The toolbar and a phone's selection bar are toolbars, each named; every icon button is named by its action.
- The activity mark, the change bar and the review queue are status regions, so a screen reader hears them when they appear.
- An agent's change is never shown by the start-edge mark alone: the change bar says who changed how many blocks.
- Each block's edit button is named by the block, and each history step by what it did, in the reader's language.

| Contrast | Pair | Minimum | Light | Dark |
| --- | --- | --- | --- | --- |
| document text | `text` on `canvas` | 4.5:1 | 15.19:1 | 15.31:1 |
| change bar text | `text` on `accent-soft/40` over `canvas` | 4.5:1 | 14.81:1 | 13.81:1 |
| activity text | `text` on `info-soft/40` over `canvas` | 4.5:1 | 14.81:1 | 13.81:1 |
| change mark | `accent` on `canvas` | 3:1 | 5.25:1 | 6.83:1 |
| suggestion note | `text` on `accent-soft/25` over `canvas` | 4.5:1 | 14.95:1 | 14.41:1 |
| save state | `text-muted` on `canvas` | 4.5:1 | 5.50:1 | 7.33:1 |
| find match | `text` on `warning-soft/30` over `canvas` | 4.5:1 | 15.01:1 | 14.29:1 |
| current find match | `text` on `warning-soft` over `canvas` | 4.5:1 | 14.59:1 | 11.36:1 |
| current match text | `text` on `accent-soft` over `warning-soft` | 4.5:1 | 14.25:1 | 11.26:1 |

Ratios are computed from @lingxia/view/theme and rounded down.

## Guidance

- Do: Edit through a live `channel`: the source keeps history, saving, the review and the leave guard's state in one place.
- Do: Give it `scrollable` and a bounded height rather than a `<scroll>` around it: it hears its own scroll, so `nav` and the change bar's View work with nothing more wired.
- Do: Keep the bottom bar to what the page needs with `tools`; review, agent marks and save state show whenever they occur.
- Do: Use `readOnly` to lock an editor in place; a page that only reads uses `JinshuView`.
- Do: Let agents work through the tools the app registers with `createJinshuTools`; the editor shows their changes and requests, and has no AI entry of its own.
- Do: Set `onAskAgent` to offer "Ask the agent" in each block's menu, and open the app's own conversation with those blocks.
- Do: Give the source `media.pick` to offer images, video, audio and files; without it, the editor offers none.
- Do: Set `saveMode: 'auto'` on the source to save 1.5 s after the person stops editing, and at once when the page hides or the editor closes; an agent's edit alone never saves.
- Do: Offer writing focus with `typewriterMode` (the caret's line stays at the middle of the scroll) and `focusMode` (every block but the edited one dims); hiding the app's own chrome stays the app's.
- Don't: Apply an agent's edit in the page; it goes through the source so the change bar, undo and history see it.
- Don't: Turn off the leave guard on a page that holds unsaved work.

## Limits

- The bars at the top and the bottom, which the document scrolls under, stay `canvas`, also in a page shown as a sheet or drawer, whose floor is `surface-overlay`.
- History, saving, the change bar, the review queue and the activity mark need a live `channel`; a page-held `doc` has none of them.
- `openAt` brings the block to the nearest edge of the scroll, not to its top.
- A table's header row scrolls with the page; it does not stay pinned.
- `typewriterMode` centers the caret's line in paragraph and heading fields; in lists, quotes, tables and the other block editors the scroll follows the caret only as far as it must.
- Find counts and steps through at most 999 matches; Replace all replaces every one.

Related: JinshuView, JinshuDiff, Outline.
