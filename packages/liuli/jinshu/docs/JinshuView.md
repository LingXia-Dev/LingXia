<!-- Generated from the doc file by scripts/generate.mjs; do not edit. -->

# JinshuView

A Jinshu document, read: text, media, tables and custom blocks, with resume and reading observations. Status: preview.

```ts
import { JinshuProvider, useJinshuNav, JinshuView } from '@liulidesign/jinshu/JinshuView';
```

JinshuView draws a Jinshu document for reading: headings, paragraphs, lists, callouts, folds, code, formulas, tables, images, video, audio, files and custom blocks. It shows a document the page holds (`doc`), or follows one of the app's sources (`docKey`), so an edit made elsewhere, by a person or an agent, appears as it lands, with a bar naming an agent's change and a mark where one is writing. It can offer to continue where the reader stopped, open at one block, hold media to a policy, and report what was read and played through `onObserve`.

## Examples

### A lesson

```tsx
import { callout, codeBlock, createDocument, details, fileBlock, heading, image, list, listItem, mathBlock, paragraph, quote, run, table } from '@liulidesign/jinshu/schema';
import { JinshuView } from '@liulidesign/jinshu/JinshuView';

const lesson = createDocument({
  title: 'Limits',
  blocks: [
    heading(2, 'What a limit says', { id: 'h1' }),
    paragraph([run('A limit describes where a function '), run('heads', { bold: true }), run(', not where it is.')], { id: 'p1' }),
    image('public/photos/photo-1.png', { alt: 'The sea running out to the horizon at sunset', width: 480, height: 360, caption: 'The horizon: the sea heads toward it and never arrives.', id: 'g1' }),
    mathBlock('\\lim_{x \\to 1} \\frac{x^2 - 1}{x - 1} = 2', { id: 'm1' }),
    list('task', [listItem('Read the definition', { id: 'i1', checked: true }), listItem('Try the exercises', { id: 'i2', checked: false })], { id: 'l1' }),
    callout('tip', [paragraph('Sketch the graph first.', { id: 'p2' })], { title: 'Tip', id: 'c1' }),
    table(['Notation', 'Read as', 'Means'], [['lim x→a f(x)', 'the limit of f at a', 'where f heads near a'], ['x→a⁺', 'from the right', 'only x greater than a']], { id: 't1' }),
    quote([paragraph('The limit does not care what happens at the point itself.', { id: 'q1p' })], { id: 'q1' }),
    details('Why the hollow point?', [paragraph('Dividing by x − 1 is undefined at 1, so the graph has a hole there.', { id: 'd1p' })], { id: 'd1' }),
    codeBlock('const f = (x: number) => x * x;\nf(2);', { language: 'ts', id: 'k1', filename: 'square.ts' }),
    fileBlock('https://example.com/limits.pdf', 'limits.pdf', { pageCount: 12, sizeBytes: 482_000, id: 'f1' }),
  ],
});

/** A lesson: text, an image with its caption, a formula, a task list, a tip, a table, a quote, a fold, code and an attachment. */
export function Lesson() {
  return <JinshuView doc={lesson} data-testid="lesson" />;
}
```

### Continue where the reader stopped

```tsx
import { callout, codeBlock, createDocument, details, fileBlock, heading, image, list, listItem, mathBlock, paragraph, quote, run, table } from '@liulidesign/jinshu/schema';
import { JinshuView } from '@liulidesign/jinshu/JinshuView';

const lesson = createDocument({
  title: 'Limits',
  blocks: [
    heading(2, 'What a limit says', { id: 'h1' }),
    paragraph([run('A limit describes where a function '), run('heads', { bold: true }), run(', not where it is.')], { id: 'p1' }),
    image('public/photos/photo-1.png', { alt: 'The sea running out to the horizon at sunset', width: 480, height: 360, caption: 'The horizon: the sea heads toward it and never arrives.', id: 'g1' }),
    mathBlock('\\lim_{x \\to 1} \\frac{x^2 - 1}{x - 1} = 2', { id: 'm1' }),
    list('task', [listItem('Read the definition', { id: 'i1', checked: true }), listItem('Try the exercises', { id: 'i2', checked: false })], { id: 'l1' }),
    callout('tip', [paragraph('Sketch the graph first.', { id: 'p2' })], { title: 'Tip', id: 'c1' }),
    table(['Notation', 'Read as', 'Means'], [['lim x→a f(x)', 'the limit of f at a', 'where f heads near a'], ['x→a⁺', 'from the right', 'only x greater than a']], { id: 't1' }),
    quote([paragraph('The limit does not care what happens at the point itself.', { id: 'q1p' })], { id: 'q1' }),
    details('Why the hollow point?', [paragraph('Dividing by x − 1 is undefined at 1, so the graph has a hole there.', { id: 'd1p' })], { id: 'd1' }),
    codeBlock('const f = (x: number) => x * x;\nf(2);', { language: 'ts', id: 'k1', filename: 'square.ts' }),
    fileBlock('https://example.com/limits.pdf', 'limits.pdf', { pageCount: 12, sizeBytes: 482_000, id: 'f1' }),
  ],
});

/** A returning reader is offered their last position above the document. */
export function Resume() {
  return <JinshuView doc={lesson} progress={{ position: { blockId: 'h1', offset: 0 }, blocks: {}, media: {} }} data-testid="resume" />;
}
```

### Video and audio held to a policy

```tsx
import { audio, createDocument, paragraph, video } from '@liulidesign/jinshu/schema';
import { JinshuView } from '@liulidesign/jinshu/JinshuView';

const course = createDocument({
  title: 'Week 3: continuity',
  blocks: [
    paragraph('Watch the lecture before the exercise set; it unlocks once you have seen it through.', { id: 'cp' }),
    video('https://test-videos.co.uk/vids/bigbuckbunny/mp4/h264/720/Big_Buck_Bunny_720_10s_1MB.mp4', {
      poster: 'https://peach.blender.org/wp-content/uploads/title_anouncement.jpg',
      durationMs: 10_000,
      caption: 'Lecture 3, recorded on 12 March.',
      chapters: [{ title: 'Definition', atMs: 0 }, { title: 'Three conditions', atMs: 3_000 }, { title: 'Worked examples', atMs: 6_000 }],
      id: 'v1',
    }),
    audio('https://test-videos.co.uk/vids/bigbuckbunny/mp4/h264/720/Big_Buck_Bunny_720_10s_1MB.mp4', {
      title: 'Recap',
      durationMs: 10_000,
      transcript: [paragraph('A function is continuous at a point when its limit there equals its value.', { id: 'tr1' })],
      id: 'a1',
    }),
  ],
});

/** A course page whose video can only be scrubbed back over what was watched, at up to 1.5×. */
export function Course() {
  return <JinshuView doc={course} mediaPolicy={{ seek: 'played-only', maxRate: 1.5 }} data-testid="course" />;
}
```

### Files, inline or attached

```tsx
import { useLocal } from '@lingxia/view';
import { createDocument, fileBlock, paragraph } from '@liulidesign/jinshu/schema';
import { JinshuView } from '@liulidesign/jinshu/JinshuView';

const handbook = createDocument({
  title: 'Course handbook',
  blocks: [
    paragraph('Everything you need for the term, in two files.', { id: 'hp' }),
    fileBlock('https://example.com/handbook.pdf', 'handbook.pdf', { pageCount: 36, sizeBytes: 2_400_000, display: 'inline', id: 'hf1' }),
    fileBlock('https://example.com/timetable.xlsx', 'timetable.xlsx', { sizeBytes: 64_000, description: 'Spring term', id: 'hf2' }),
  ],
});

/** Attachments: the app decides which files may show inline and handles the download. */
export function Attachments() {
  const said = useLocal('');
  return (
    <view className="gap-2">
      <JinshuView
        doc={handbook}
        filePolicy={{ default: 'attachment', inline: 'allow' }}
        onFileClick={(src, { action }) => said.set(`${action === 'open' ? 'Opening' : 'Downloading'} ${src.split('/').pop()}`)}
        data-testid="attachments"
      />
      {said.value !== '' && <text role="status" className="text-footnote text-muted">{said.value}</text>}
    </view>
  );
}
```

### Loading

```tsx
import { JinshuView } from '@liulidesign/jinshu/JinshuView';

/** Waiting for the document: placeholders where the title and the first blocks will be. */
export function Loading() {
  return <JinshuView doc={null} data-testid="loading" />;
}
```

### A button that opens find

```tsx
import { Button } from '@liulidesign/core/Button';
import { createDocument, heading, paragraph } from '@liulidesign/jinshu/schema';
import { JinshuView, useJinshuNav } from '@liulidesign/jinshu/JinshuView';

const guide = createDocument({
  title: 'Onboarding guide',
  blocks: [
    heading(2, 'Your first day', { id: 'g1' }),
    paragraph('Collect your badge at reception and set up your laptop with IT.', { id: 'g1p' }),
    heading(2, 'Your first week', { id: 'g2' }),
    paragraph('Meet your team, read the handbook and pick a starter task.', { id: 'g2p' }),
    heading(3, 'Accounts to request', { id: 'g3' }),
    paragraph('Email, chat, the code host and the design library.', { id: 'g3p' }),
    heading(2, 'Your first month', { id: 'g4' }),
    paragraph('Ship your starter task and book a check-in with your manager.', { id: 'g4p' }),
  ],
});

/** A button of the page's opens find, as Mod+F does: what a phone needs. */
export function Find() {
  const nav = useJinshuNav();
  return (
    <view className="gap-3">
      <Button label="Find" startIcon="search" size="sm" variant="tonal" onClick={nav.openFind} data-testid="open-find" />
      <JinshuView doc={guide} nav={nav} data-testid="find" />
    </view>
  );
}
```

### Beside an Outline of its headings

```tsx
import { useEnv } from '@lingxia/view';
import { Outline } from '@liulidesign/core/Outline';
import { createDocument, heading, paragraph } from '@liulidesign/jinshu/schema';
import { JinshuView, useJinshuNav } from '@liulidesign/jinshu/JinshuView';

const guide = createDocument({
  title: 'Onboarding guide',
  blocks: [
    heading(2, 'Your first day', { id: 'g1' }),
    paragraph('Collect your badge at reception and set up your laptop with IT.', { id: 'g1p' }),
    heading(2, 'Your first week', { id: 'g2' }),
    paragraph('Meet your team, read the handbook and pick a starter task.', { id: 'g2p' }),
    heading(3, 'Accounts to request', { id: 'g3' }),
    paragraph('Email, chat, the code host and the design library.', { id: 'g3p' }),
    heading(2, 'Your first month', { id: 'g4' }),
    paragraph('Ship your starter task and book a check-in with your manager.', { id: 'g4p' }),
  ],
});

/** Beside an Outline on a wide screen (above it on a phone), sharing one nav handle: pressing a heading scrolls the reader to it, and scrolling the reader moves the tint. */
export function WithOutline() {
  const nav = useJinshuNav();
  const isSide = useEnv().sizeClass === 'regular';
  return (
    <view className={isSide ? 'flex-row items-start gap-6' : 'gap-4'}>
      <Outline {...nav.outline(guide)} className={isSide ? 'w-48 shrink-0' : undefined} data-testid="guide-outline" />
      <scroll onVisibleChange={nav.onVisibleChange} className="grow min-w-0 max-h-72">
        <JinshuView doc={guide} nav={nav} />
      </scroll>
    </view>
  );
}
```

## Props

| Prop | Type | Default | Description |
| --- | --- | --- | --- |
| `doc` | `JinshuDocument \| null` |  | A document the page holds; null while it is not here yet, as `useRead`'s `value` is. When it cannot be read, the page says so in the reader's place. A block whose id is missing, malformed or taken twice gets one. |
| `filePolicy` | `FilePolicy` |  | Whether files may show inline or only as attachments. A source has this in its own options. |
| `docKey` | `string` |  | Which document of the app's sources to show. |
| `channel` | `JinshuChannelAction` |  | The page's `syncDoc` action, which Logic answers with `documents.serve`. Defaults to the one of a `JinshuProvider` around it. |
| `hasUpdateHighlights` | `boolean` | `false` | Tints the blocks a live update changed, briefly. |
| `hasAgentActivity` | `boolean` | `true` | Shows what agents do: a mark where one is writing, and a bar naming its latest change, with View and Dismiss, over the blocks it marks. |
| `fallback` | `Child` |  | Drawn when the document cannot be shown, in place of why it cannot, Retry and `recoveryActions`. While it loads its shape stands there. |
| `recoveryActions` | `Child` |  | The app's own buttons beside why the document cannot be shown: Open again. |
| `registry` | `JinshuRegistry` |  | The registry of block and inline definitions returned by `createRegistry`. With `docKey`, pass it to the source. |
| `nav` | `JinshuNavHandle` |  | From `useJinshuNav()`, shared with an `Outline` (`{...nav.outline()}`): pressing a heading scrolls the reader to it. Give `nav.onVisibleChange` to the `<scroll>` holding the reader to follow the heading being read and report dwell and position. |
| `progress` | `JinshuProgress` |  | Saved progress: offers to continue at its position and resumes media where it stopped. Without it, what the source's `progress` store kept. |
| `openAt` | `string` |  | A top-level block to open at, once: where an agent's change landed (a tool result's `page`). |
| `onObserve` | `((events: readonly Observation[]) => void)` |  | What was read and played, in batches: played media ranges and events from custom blocks; dwell per block (while at least half of it, or half the screen, shows and the page is shown) and the reading position once `nav` hears the scroll. Facts only; the app decides what counts as done. Without it, they go to the source's `progress` store. |
| `mediaPolicy` | `MediaPolicy` |  | How media may be scrubbed (`any`, `played-only`, `none`) and the fastest rate offered. |
| `resolveSrc` | `((src: string) => string)` |  | Turns a block's `src` into what the page loads: a signed URL, a custom scheme. |
| `customBlocks` | `Readonly<Record<string, CustomBlockRenderer \| CustomBlockView<BlockSpec<Record<string, unknown>>>>>` |  | Custom block types, keyed by `x-scope-name`: each its renderer, or `{ renderBlock, insert, maxNodes }`. |
| `customInlines` | `Readonly<Record<string, InlineAtomRenderer>>` |  | Renderers for custom inlines, keyed by `x-scope-name`. |
| `onLinkClick` | `((href: string, details: { readonly blockId: string; }) => void)` |  | Runs with a pressed link's address and, in `details`, its block's id; the app opens it (`lx.openExternal`). Without it only links within the document go anywhere. |
| `onFileClick` | `((src: string, details: { readonly blockId: string; readonly action: JinshuFileAction; }) => void)` |  | Runs with a file's address when its Open or Download is pressed, and in `details` its block's id and which; the app opens it (`lx.openFile`) or saves it. Without it a file has no such buttons. |
| `hasCodeCopyButton` | `boolean` | `true` | A Copy button on each code block that puts its code on the clipboard. |
| `onCodeCopy` | `((code: string, details: { readonly blockId: string; }) => void)` |  | A code block's code was copied, with its block's id in `details`: for counting, not for copying. |
| `userSelect` | `JinshuViewUserSelect` | `'text'` | `text` lets people select and copy everything they can read, however long the document; `none` turns it off. |
| `hasFind` | `boolean` | `true` | Finding words with `Mod+F` or `nav.openFind()`: every match is tinted, and Enter goes to the next. |
| `hasTitle` | `boolean` | `true` | Shows the document's title above its blocks. |
| `contentWidth` | `JinshuViewContentWidth` | `'prose'` | `prose` keeps the blocks to a 65-character reading measure; `full` fills the container. |
| `scrollable` | `boolean` | `false` | Scrolls itself and builds only the blocks near the screen, for documents of hundreds of blocks. Give it a bounded height (`grow basis-0 min-h-0` in a column) in place of a `<scroll>` around it; it hears its own scroll, so `nav` needs no `onVisibleChange` given anywhere. Scrolled to its end, it says so under the last block; one that fits says nothing. Text selection reaches only the blocks built. |
| `className` | `string` |  |  |
| `data-testid` | `string` |  |  |

- `doc` + `filePolicy` | `docKey` + `channel` + `hasUpdateHighlights` + `hasAgentActivity` + `fallback` + `recoveryActions`: props from one side only.

## Anatomy

| Part | Element | Required | Description |
| --- | --- | --- | --- |
| root | `<view>` | yes | The column of blocks, a 65-character reading measure unless `contentWidth` is `full`; with `scrollable`, a list that scrolls itself, the measure on each row. |
| findBar | `<view>` | no | Find in the document: the count, next and previous, Match case and Regular expression. Every match is marked, and a fold holding the current one opens. Opened by Mod+F or `nav.openFind()`; `hasFind={false}` leaves it out. |
| resume | `<view>` | no | With saved `progress`: the bar above the document naming where the reader stopped, with Continue and Start over. |
| agentBar | `<view>` | no | Over a source (`docKey`): an agent's latest change, by name and count, with View, which steps through the changed blocks, and Dismiss; held at the top while reading. Changed blocks carry a bar at their start edge. |
| activity | `<view>` | no | Over a source (`docKey`): a mark above the block an agent is writing in, or under the agent bar for the whole document. |
| docTitle | `<text>` | no | The document's title, a level-one heading; hidden by `hasTitle={false}`. |
| heading | `<text>` | no | A heading block, levels one to four. |
| paragraph | `<text>` | no | Text in runs: bold, italic, code, highlights, links, inline math and the app's atoms. |
| quote | `<view>` | no | A quotation, set in from a rule at its start edge. |
| callout | `<view>` | no | A tinted note in one of four tones, with an optional title in the tone. |
| list | `<view>` | no | A bulleted, numbered or task list; a task's box is checkable when the app handles it. |
| code | `<view>` | no | Code under a header of file and language, with line numbers, highlighted lines, and Copy unless `hasCodeCopyButton` is false; long lines scroll sideways. |
| math | `<view>` | no | A display formula, read in words by assistive tech. |
| table | `<view>` | no | A framed grid; columns are at least 9ch, and a table wider than its frame scrolls sideways and fades at the edge it runs under. |
| divider | `<view>` | no | A hairline between sections. |
| image | `<view>` | no | A picture with its caption; pressing it opens a lightbox. A blocked or failed source says so, with Retry. |
| video | `<view>` | no | A player with Liuli's video controls, chapters, caption and WebVTT captions, held to `mediaPolicy` and the block's own stricter `seek` and `maxRate`. |
| audio | `<view>` | no | An audio card: play, rate, time and a scrubber, then chapters and a folded transcript. |
| file | `<view>` | no | A file card: type badge, name, pages, size, and Download. |
| columns | `<view>` | no | Blocks side by side; stacked on a phone or at a large text size. |
| customBlock | `<view>` | no | A custom block the app gave no renderer for: its fallback text in a dashed box. |
| endMark | `<text>` | no | With `scrollable`: a quiet line under the last block that says the document ends there. One that fits the screen shows none. |

## What an app may override

- `className`: classes merged after the component's own, so they win.
- Scale tokens it reads, set in the app's stylesheet under `@theme`: `--text-caption`, `--text-footnote`, `--text-body`, `--text-callout`, `--text-title`, `--text-display`, `--radius-control`, `--radius-container`, `--radius-checkbox`, `--radius-segment`.
- Color roles it paints with, set by the theme: `accent`, `accent-soft`, `accent-solid`, `canvas`, `danger`, `danger-soft`, `info`, `info-soft`, `line`, `line-strong`, `on-accent`, `on-accent-solid`, `success`, `success-soft`, `surface`, `surface-sunken`, `text`, `text-muted`, `warning`, `warning-soft`.

## Accessibility

- Pattern: none.
- Name: none; its content is read.
- Description: none.
- Mod+F: opens find, with what was looked for last selected.
- Mod+G, Mod+Shift+G: move to the next or previous match.
- Escape in the find field: closes find.
- The title and each heading are headings at their level, so a screen reader can move between sections.
- Lists are lists of items; a task's box is a checkable item named by its text.
- Images are named by `alt`, then the caption; a formula is read in words (“1 over x squared”), in the page's language; media controls are named by the block's title or caption.
- The agent bar and the writing mark are status regions, so a change or an agent starting to write is announced without moving focus.
- Everything readable selects: titles, lists, tables, captions and folds as well as paragraphs; controls, bullets and line numbers stay out of what is copied, and a formula copies as its LaTeX.

| Contrast | Pair | Minimum | Light | Dark |
| --- | --- | --- | --- | --- |
| body text | `text` on `canvas` | 4.5:1 | 15.19:1 | 15.31:1 |
| quote and caption | `text-muted` on `canvas` | 4.5:1 | 5.50:1 | 7.33:1 |
| link | `accent` on `canvas` | 4.5:1 | 5.25:1 | 6.83:1 |
| text in a tip | `text` on `success-soft` | 4.5:1 | 14.33:1 | 11.76:1 |
| tip title | `success` on `success-soft` | 4.5:1 | 4.68:1 | 6.45:1 |
| warning title | `warning` on `warning-soft` | 4.5:1 | 4.84:1 | 6.70:1 |
| danger title | `danger` on `danger-soft` | 4.5:1 | 4.53:1 | 4.77:1 |
| inline code | `text` on `text/8` over `canvas` | 4.5:1 | 13.01:1 | 12.79:1 |
| code line numbers | `text-muted` on `surface-sunken` | 3:1 | 5.20:1 | 7.45:1 |
| table header | `text` on `surface-sunken` | 4.5:1 | 14.36:1 | 15.55:1 |
| resume bar | `text` on `accent-soft/50` over `canvas` | 4.5:1 | 14.72:1 | 13.40:1 |
| agent bar | `text` on `accent-soft/40` over `canvas` | 4.5:1 | 14.81:1 | 13.81:1 |
| writing mark | `text` on `info-soft/40` over `canvas` | 4.5:1 | 14.81:1 | 13.81:1 |

Ratios are computed from @lingxia/view/theme and rounded down.

## Guidance

- Do: With `doc`, pass `registry` whenever you give `customBlocks` or `customInlines`. With `docKey`, give it to `createJinshuSources`.
- Do: Hold the document in Logic and pass `docKey`, with `channel` or under a `JinshuProvider`, when anything else can change it; pass `doc` for a fixed one.
- Do: Give `doc` the `value` of a `useRead`: null shows placeholders. When the read fails, show the page's own message and Retry in the reader's place.
- Do: Give the sources a `progress` store, or pass the `progress` you stored, so a returning reader is offered their place.
- Do: On a phone, which has no Mod+F, give the page a Find button that calls `nav.openFind()`.
- Do: Use `mediaPolicy` to keep a required video from being skipped; say so near it in the page if it matters.
- Do: Keep what `onObserve` reports and decide completion in Logic; the reader reports facts, not grades.
- Do: Pass `nav.onVisibleChange` from `useJinshuNav()` to the `<scroll>` holding the reader, with the same `nav` on the reader, for dwell, position and pausing media that scrolls away. A block's dwell counts while half of it, or half the screen, shows, in the page's shown time only.
- Do: For a document of hundreds of blocks, pass `scrollable` and bound its height instead of putting it in a `<scroll>`: only the blocks near the screen are built, and `nav` jumps, `openAt`, Continue and reading reports go through its own list. Without it a very long document no longer pauses media scrolled out of sight, nor does an outline follow.
- Do: A custom block counts as 48 nodes of the 4,096 a page takes. Give `maxNodes` with its renderer when one draws more, such as a quiz with many answers.
- Don't: Rebuild the document in the page to change one block; send ops through the source.
- Don't: Put interactive app content in a block as text; register it as a custom block with `customBlocks`.

## Limits

- The bar with an agent's changes, which the document scrolls under, stays `canvas`, also in a page shown as a sheet or drawer, whose floor is `surface-overlay`.
- A reader shows an agent's changes but takes none back and reviews nothing: Undo, Stop and the review queue are the editor's. A change made while no page showed the document is told to the first reader to open it, once.
- `openAt` brings the block to the nearest edge of the scroll, not to its top.
- Dwell is measured per top-level block from scrolling alone: time with the page hidden or the reader away shows as one long `idleMs` stretch, and time since the last scroll is not reported when the page closes.
- Without `scrollable` every block is mounted, near the screen or not: the scroll around the reader belongs to the page.
- It has no AI entry of its own: an agent reaches documents only through the tools the app registers with `createJinshuTools`.

Related: JinshuEditor, JinshuDiff, VideoPlayer, Lightbox.
