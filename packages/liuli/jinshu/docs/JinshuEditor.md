<!-- Generated from the doc file by scripts/generate.mjs; do not edit. -->

# JinshuEditor

A Jinshu document, edited block by block, with history, saving, and a review of what an agent changed or asks. Status: preview.

```ts
import { useJinshuNav, JinshuProvider, JinshuEditor } from '@liulidesign/jinshu/JinshuEditor';
```

JinshuEditor edits a Jinshu document where it is read: each block keeps the reader's geometry, so moving between reading and editing does not jump. Text blocks edit in place; tables, code, folds, callouts, columns and media have their own editors, and `/` inserts any block. On one of the app's sources (`docKey`) the source keeps the history, the save state and the review: an agent's change is marked at each block it touched, with a bar to view or undo that batch; its suggestions and save requests wait in one queue; and an agent at work shows a mark the person can stop. A paste from a web page, a word processor or Markdown keeps its headings, lists, links and marks, and in a Markdown document (`format`) the menus offer only what Markdown holds. Source mode edits the whole document as Markdown text and applies only the changed blocks, in one undo step.

## Examples

### A draft the page holds

```tsx
import { useLocal } from '@lingxia/view';
import { callout, codeBlock, createDocument, heading, list, listItem, mathBlock, paragraph, table } from '@liulidesign/jinshu/schema';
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

/** The editor on a document the page holds: each edit gives the page the document it is now. */
export function Draft() {
  const doc = useLocal(draft);
  return <JinshuEditor doc={doc.value} onChange={next => doc.set(next)} confirmLeave={false} data-testid="draft" />;
}
```

### Handing blocks to the app's agent

```tsx
import { useLocal } from '@lingxia/view';
import { createDocument, heading, paragraph } from '@liulidesign/jinshu/schema';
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
        onChange={next => doc.set(next)}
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
| `doc` | `JinshuDocument \| null` |  | A document the page holds; null while it is not here yet, as `useRead`'s `value` is. When it cannot be read, the page says so in the editor's place. A block whose id is missing, malformed or taken twice gets one. |
| `format` | `JinshuFormat` | `'json'` | The file format the document is stored as. In `markdown` the editor offers only what Markdown holds. |
| `filePolicy` | `FilePolicy` |  | Whether files may show inline or only as attachments. A source has this in its own options. |
| `docKey` | `string` |  | Which document of the app's sources to edit. |
| `channel` | `JinshuChannelAction` |  | The page's `syncDoc` action, which Logic answers with `documents.serve`: edits, history, saving, the review queue and agent changes all go through the source. Defaults to the one of a `JinshuProvider` around it. |
| `recoveryActions` | `Child` |  | The app's own buttons beside why the document cannot be shown, or that its stored file is gone: Open again. |
| `appAsks` | `readonly ("conflict" \| "would-drop" \| "displaced-words" \| "aside-draft" \| "restored-draft" \| "failed-upload" \| "save-request" \| "suggestion")[]` |  | What waits for the person that the page asks itself, from the source's `state.waiting`: the editor then does not. The save mark still says that something waits. None by default. |
| `registry` | `JinshuRegistry` |  | The registry of block and inline definitions returned by `createRegistry`. With `docKey`, pass it to the source. |
| `onChange` | `((doc: JinshuDocument) => void)` |  | The document after each edit, for the page to pass back as `doc`. |
| `onOps` | `((ops: readonly AnyJinshuOp[]) => void)` |  | The same edit as ops, for a page that sends on only what changed. Told right before `onChange`. |
| `saveAction` | `(() => void \| Promise<unknown>)` |  | Saves the document: the toolbar's Save, Mod+S and the leave dialog's Save and leave call it. Return a promise to leave only once it resolves; a rejection stays. Without it the page saves on its own. |
| `saveStatus` | `JinshuSaveStatus` |  | Where saving stands: anything but `saved` is an unsaved change, which leaving asks about and, with `saveAction`, the toolbar shows with Save or Retry. Without it leaving asks only about what is still in a field. |
| `readOnly` | `boolean` | `false` | Locks editing in place: same layout, scroll and selection, editing chrome hidden; for a toggle or a permission that arrives late. A page that only reads uses `JinshuView`. |
| `tools` | `readonly JinshuEditorTool[]` | `['find', 'history'], with 'markdown' for a Markdown document` | What the bottom bar offers: `find`, find and replace (also Mod+F); `history`, Undo, Redo and the changes with an undo for each; `markdown`, the document as Markdown text; `word-count`, its length, not on a phone. Without `history` the page has its own Undo and Redo, and the keys go on working. Review, agent marks and save state show whatever is given. |
| `hasUndo` | `boolean` | `true` | Whether the bar shows Undo and Redo. False for an app with buttons of its own: they call `nav.undo()` and `nav.redo()`. The keys work either way. |
| `toolbarPosition` | `JinshuEditorToolbarPosition` | `'sticky'` | `sticky` pins the bottom formatting bar and any open top search or review bar while scrolling; `static` lets them scroll with the document. |
| `typewriterMode` | `boolean` | `false` | Typewriter scrolling: while a text block is edited, the caret's line stays at the middle of the scroll. |
| `focusMode` | `boolean` | `false` | Focus mode: while a block is edited, every other block is dimmed. |
| `toolbarActions` | `Child` |  | The app's own buttons at the end of the bottom bar: Share, Export. Small ghost `IconButton`s sit best. |
| `onAskAgent` | `((blockIds: readonly string[]) => void)` |  | Hands blocks, or list items selected together, to the app's agent as context by their ids; offered in each block's menu when set. |
| `confirmLeave` | `boolean` | `true` | Confirm before leaving (`useConfirmLeave`) while there are unsaved changes, saying whether they are kept on this device. An auto-saving document whose draft is kept does not ask. |
| `nav` | `JinshuNavHandle` |  | From `useJinshuNav()`, shared with an `Outline` (`{...nav.outline()}`) that lists its headings. Without `scrollable`, give `nav.onVisibleChange` to the `<scroll>` holding the editor; either way an agent change's View hides while the change is on screen. |
| `scrollable` | `boolean` | `false` | Scrolls itself: give it a bounded height (`grow basis-0 min-h-0` in a column) in place of a `<scroll>` around it. It hears its own scroll, so `nav` needs no `onVisibleChange` given anywhere. |
| `openAt` | `string` |  | A top-level block to open at, once: where an agent's change landed (a tool result's `page`). |
| `mediaPolicy` | `MediaPolicy` |  | How media may be scrubbed (`any`, `played-only`, `none`) and the fastest rate offered. |
| `resolveSrc` | `((src: string) => string)` |  | Turns a block's `src` into what the page loads: a signed URL, a custom scheme. |
| `customBlocks` | `Readonly<Record<string, CustomBlockRenderer \| CustomBlockView<BlockSpec<Record<string, unknown>>>>>` |  | The app's own block types, keyed by `x-scope-name`: each its renderer, or `{ renderBlock, insert, maxNodes }`, where `insert` offers it in the insert menus. They edit through their attributes. |
| `customInlines` | `Readonly<Record<string, InlineAtomRenderer>>` |  | Renderers for the app's own inline atoms, keyed by `x-scope-name`. |
| `onLinkClick` | `((href: string, details: { readonly blockId: string; }) => void)` |  | Runs with a pressed link's address and, in `details`, its block's id; the app opens it (`lx.openExternal`). Without it only links within the document go anywhere. |
| `onFileClick` | `((src: string, details: { readonly blockId: string; readonly action: JinshuFileAction; }) => void)` |  | Runs with a file's address when its Open or Download is pressed, and in `details` its block's id and which; the app opens it (`lx.openFile`) or saves it. Without it a file has no such buttons. |
| `className` | `string` |  |  |
| `data-testid` | `string` |  |  |

- `doc` + `format` + `filePolicy` | `docKey` + `channel` + `recoveryActions` + `appAsks`: props from one side only.

## Anatomy

| Part | Element | Required | Description |
| --- | --- | --- | --- |
| root | `<view>` | yes | The editor: any open top search or review bar, the document, then the bottom bar. |
| header | `<view>` | no | Stays in view at the top when open: find and replace, activity, the change bar, and one thing at a time that waits for the person: notices (text that was not applied, a draft that is back, a failed save) and the review queue. Absent at rest so switching from reading shifts nothing. |
| footer | `<view>` | no | Docked at the bottom of the scroll, which the document scrolls under (above the keyboard on a phone): one centered row of the formatting and insert pill, then the quiet utilities `tools` names and the save state; the status wraps under the pill only when both cannot fit. Absent while `readOnly` locks editing. |
| toolbar | `<view>` | no | The floating capsule at the start of the bottom bar: undo and redo, quick image and table inserts, block type (`Paragraph ▾`), inline marks, link, equation and `+` insert. |
| saved | `<view>` | no | The quiet save state at the bottom bar's end, from `saveStatus`; Save or Retry takes its place while there is something to save. |
| wordCount | `<text>` | no | With `word-count` in `tools`: how long the document is, beside the save state at the bottom bar's end: Chinese, Japanese and Korean by character, other text by word. Not shown on a phone. |
| findBar | `<view>` | no | Find and replace across all the text the reader sees, in lists, tables, containers and columns too: next and previous, Match case, Regular expression (`$1` in the replacement), Replace and Replace all, with where the current match is in the count. The current match's block is marked, and its text where it is drawn; other matches' blocks more faintly. |
| history | `<view>` | no | The edit history: who changed what and when, in the reader's language. A press goes to the change; each step has its own undo. |
| activity | `<view>` | no | An agent reading or writing here, named, with Stop; its next edit is refused once stopped. |
| agentBar | `<view>` | no | The change bar for the latest agent batch: who changed how many blocks while the person was here or away, with View (steps through that batch's blocks; hidden while all of them are on screen, given a `nav` on the scroll) and Undo for that batch only; dismissing it shows the batch before. |
| queue | `<view>` | no | One item at a time of what waits for the person: a conflict, with Compare, an agent's save request, its suggestions in document order. |
| canvas | `<view>` | yes | The document, at the reader's measure. |
| source | `<view>` | no | Source mode: the whole document as one Markdown text, read back into blocks on saving or leaving, with any warnings or a refusal above it. Text not in the document yet is kept with the draft. |
| title | `<button>` | no | The document's title; pressing it edits it. |
| block | `<view>` | yes | One block, with a start-edge mark when an agent changed it. |
| blocks | `<view>` | yes | The blocks in order. A block dragged by its grip, or held on a phone, follows the pointer while the others make room; the drop is one undo step, the same move as the block menu's. Not in a read-only editor. |
| gutter | `<view>` | no | On a desktop, beside the hovered block: the grip, insert below, and the block menu (move, duplicate, turn into, select, select blocks, ask the agent, delete). |
| grip | `<view>` | no | A block's drag handle, in the gutter on a desktop; on a phone a held block lifts instead. Focused, arrows move the block. |
| moved | `<text>` | no | Read, never drawn: the place a moved block landed at, or that a replaced file landed. |
| textEditor | `<view>` | no | The field a text block becomes while edited, in the block's own type. |
| objectBlock | `<view>` | no | A table, media, divider, columns or `x-` block, nested ones too. A first press selects it, outlined in accent, and only then reach its controls; with a mouse a play control plays on that press. Selected media shows its caption, or in Markdown its alt text, to edit in place, and a replacement's progress over the old file. |
| bubbleBar | `<view>` | no | With a mouse or trackpad, beside the selected words in a text block: the same marks as the bottom toolbar, above the words or below where there is no room. |
| selectionBar | `<view>` | no | The selected block's labeled actions: replace, an image's width, a file's display, a columns block's count and layout, delete, and more, on one line: a choice too long to sit inline is a menu button showing the current one. A nested block's bar shows its path on a line of its own above them, the block around it then the block itself: tapping the level not selected switches to it, and a columns block stepped up to from a child keeps the way back down. In the dock on a phone; over the block with a mouse, held to the top while it scrolls. |
| pickBar | `<view>` | no | With blocks selected together: how many, and move, duplicate, copy, cut, ask the agent, delete and clear the selection. At the bottom of the scroll. |
| suggestions | `<view>` | no | An agent's suggestions for a block, each with its note, what every change would read as, and Accept and Reject; one of several changes also takes each on its own. |
| slashMenu | `<view>` | no | The `/` menu of block types, the app's own with an `insert` among them, filtered as the person types. |
| trailing | `<button>` | no | The empty line after the last block; pressing it starts a new paragraph. |

## What an app may override

- `className`: classes merged after the component's own, so they win.
- Scale tokens it reads, set in the app's stylesheet under `@theme`: `--spacing-control-sm`, `--text-caption`, `--text-footnote`, `--text-title`, `--shadow-raised`, `--radius-control`, `--radius-container`, `--radius-checkbox`.
- Color roles it paints with, set by the theme: `accent`, `accent-soft`, `canvas`, `danger`, `danger-soft`, `focus`, `info`, `info-soft`, `line`, `line-strong`, `success`, `success-soft`, `surface`, `surface-overlay`, `surface-raised`, `surface-sunken`, `text`, `text-muted`, `warning-soft`.

## Accessibility

- Pattern: none.
- Name: none; its content is read.
- Description: none.
- Enter in a text block: ends it and starts a new paragraph below; in a list item, starts the next, taking the items nested under it unless at its end; in an empty one, leaves the list.
- Arrow up and down in a text block: move to the text block above or below, and below the last block to a new line; in the `/` menu, move through its choices; after other words on the line Enter takes one only once an arrow or its name has chosen it.
- Escape: leaves the field, keeping the edit, and selects its block, or its list item; again, the item, list or block around it, then nothing; in the `/` menu, closes it.
- On selected blocks: Shift+arrow up and down, Mod+A: take in the next block that way or let the last one go; take in all of them; past the end of a list, what the list stands in.
- On selected list items: every key for selected blocks acts on the items, with what they hold; Tab and Shift+Tab move them a level in or out.
- On selected blocks: Mod+C, Mod+X, Mod+V, Backspace: copy or cut them (Markdown for other apps, whole when pasted here), paste below them, delete them in one undo step; no other key removes them.
- On selected blocks: Mod+Z, Mod+Shift+Z: undo or redo the last step, also right after they were deleted or Escape let go of them.
- After selected blocks were deleted: arrow up and down, Enter: go into the block above or below; start a new line there.
- Mod+D: duplicates the block or list item being edited, or the selected ones.
- Backspace at a block's start: turns a heading into a paragraph; merges any other text block into the one above.
- Tab and Shift+Tab in a list item: indent it under the item above, or bring it out a level.
- Mod+Enter in a to-do, or on selected ones: marks it done, or not done again.
- Tab and Shift+Tab in code: indent the selected lines one step, or take one off; Escape leaves the code.
- Mod+B, Mod+I, Mod+U, Mod+E: bold, italic, underline or inline code over the selection or the word at the caret.
- Mod+K: adds or edits a link.
- Mod+1 to Mod+4, Mod+0: turn the block, or the list item, into a heading of that level or into a paragraph; an item leaves its list, which goes on below it.
- Mod+/: opens or closes the `/` menu.
- Mod+S: saves, unless a conflict waits: its notice answers it.
- Mod+F; Mod+H or Mod+Shift+H: open find; open find and replace, when `tools` has `find`.
- Mod+G, Mod+Shift+G: move to the next or previous match.
- On selected media: Enter, Space, Backspace, Escape, arrows: edit the caption (or alt text), play or preview, delete, step out to the block around it and then none, move to the block above or below; Tab reaches the bar.
- On a selected columns block: Enter: go back into the child it was left from, else its first block.
- Arrows, Home, End on a block's grip: move the block a place, or to the start or end.
- Mod+Shift+ArrowUp and ArrowDown: move the block or list item being edited, or the selected ones, one place, the caret kept (Apple keyboards; other platforms use the block menu).
- Mod+Shift+C: copies the block or list item being edited, or the selected ones, as Markdown.
- Enter, Shift+Enter in the find field: move to the next or previous match; in the replacement field, Enter replaces the current one.
- Escape in find: closes it, the caret behind the current match.
- Tab, Shift+Tab, Enter, arrows in a table cell: Tab moves to the next cell and Shift+Tab to the one before; Enter moves down a row and adds one at the end; up and down move between rows.
- Arrows, Home, End on a closed table cell: move between the cells, which are one Tab stop; Enter opens the one in focus.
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

- Do: With `doc`, pass `registry` whenever you give `customBlocks` or `customInlines`. With `docKey`, give it to `createJinshuSources`.
- Do: Edit one of the app's sources with `docKey`: the source keeps history, saving, the review and the leave guard's state in one place.
- Do: Give it `scrollable` and a bounded height rather than a `<scroll>` around it: it hears its own scroll, so `nav` and the change bar's View work with nothing more wired.
- Do: Leave `scrollable` out only where the document scrolls along with other content; past some 600 blocks an outline then no longer follows the scroll.
- Do: Keep the bottom bar to what the page needs with `tools`; review, agent marks and save state show whenever they occur.
- Do: Use `readOnly` to lock an editor in place; a page that only reads uses `JinshuView`.
- Do: Let agents work through the tools the app registers with `createJinshuTools`; the editor shows their changes and requests, and has no AI entry of its own.
- Do: Set `onAskAgent` to offer "Ask the agent" in each block's menu, and open the app's own conversation with those blocks; for list items selected together it gets the ids of the items.
- Do: Give the source `media.pick` to offer images, video, audio and files; without it, the editor offers none.
- Do: Set `saveMode: 'auto'` on the source to save 1.5 s after the last change, whoever made it, and at once when the page hides or the editor closes.
- Do: Offer writing focus with `typewriterMode` (the caret's line stays at the middle of the scroll) and `focusMode` (every block but the edited one dims); hiding the app's own chrome stays the app's.
- Don't: Apply an agent's edit in the page; it goes through the source so the change bar, undo and history see it.
- Don't: Turn off the leave guard on a page that holds unsaved work.

## Limits

- The bars at the top and the bottom, which the document scrolls under, stay `canvas`, also in a page shown as a sheet or drawer, whose floor is `surface-overlay`.
- The change list, the change bar, the review queue and the activity mark need a source (`docKey`). A page-held `doc` has undo and redo, and is saved by the page through `saveAction`.
- `openAt` brings the block to the nearest edge of the scroll, not to its top.
- In a text field Mod+Z is the field's own and undoes only what was typed there; the Undo button, or Mod+Z with blocks selected, takes back a move or a duplicate. Where the person has not worked in the document yet, or last pressed something else, only the button does. While the document is edited as Markdown the button steps through what was typed there first; Redo of what was typed there ends with leaving it.
- Blocks of more than about 64 KB of text cannot be copied or cut at once.
- A table's header row scrolls with the page; it does not stay pinned.
- `typewriterMode` centers the caret's line in paragraph and heading fields; in lists, quotes, tables and the other block editors the scroll follows the caret only as far as it must.
- Find counts and steps through at most 999 matches; Replace all replaces every one.

Related: JinshuView, JinshuDiff, Outline.
