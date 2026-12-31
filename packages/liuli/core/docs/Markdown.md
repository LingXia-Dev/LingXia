<!-- Generated from the doc file by scripts/generate.mjs; do not edit. -->

# Markdown

Markdown text drawn as Liuli type: a message, a note, a help page. Status: preview.

```ts
import { Markdown } from '@liulidesign/core/Markdown';
```

Markdown shows text someone wrote in Markdown: a chat reply, a note, release notes, help. It draws headings, paragraphs, bold, italic, struck and code runs, links (bare web and e-mail addresses too), bulleted, numbered and task lists, quotes, code blocks, rules and tables. It only shows text; it does not edit it. Links do nothing on their own: the app opens an address in `onLinkClick`.

## Examples

### A note with tasks and a link

```tsx
import { useLocal } from '@lingxia/view';
import { Markdown } from '@liulidesign/core/Markdown';

const note = `# Trip to the coast

We leave on **Friday at 7:30** and are back *Sunday evening*. The house is
[ten minutes from the beach](https://example.com/house), and the key is in the lockbox.
Ferry times are at www.ferries.example/summer, or ask desk@ferries.example.

## To pack

- [x] Tent and pegs
- [x] Stove, with a spare canister
- [ ] Rain jackets
- [ ] Charger for the camera

## On the way

1. Fuel before the motorway
2. Lunch in Setúbal
3. Call ahead if we are later than six
`;

/** A note: headings, emphasis, links (a bare address and an e-mail too), a task list and a numbered list. */
export function Note() {
  const opened = useLocal('');
  return (
    <view className="gap-3">
      <Markdown source={note} onLinkClick={opened.set} data-testid="note" />
      {opened.value !== '' && <text role="status" className="text-footnote text-muted">{`Opened ${opened.value}`}</text>}
    </view>
  );
}
```

### Code, a table and a quote

```tsx
import { Markdown } from '@liulidesign/core/Markdown';

const reference = `Set the token before the first call, then check the reply's \`status\`.

\`\`\`ts
const reply = await fetch('/api/notes', { headers: { authorization: token } });
if (reply.status === 401) await signIn();
\`\`\`

| Status | Meaning | Retry |
|:--|:--|--:|
| 200 | The notes | no |
| 401 | Signed out | once |
| 429 | Too many calls | after 30 s |

> A reply over 512 KiB is streamed. Read it once.
`;

/** Reference text: inline code, a code block that scrolls sideways, a table and a quote. */
export function Reference() {
  return <Markdown source={reference} data-testid="reference" />;
}
```

### Small

```tsx
import { Markdown } from '@liulidesign/core/Markdown';

/** Small, for a comment or a card. */
export function Comment() {
  return <Markdown size="sm" source={'Looks right to me. Two things:\n\n- the total should use ~~gross~~ **net**\n- see `summary.ts`, line 40'} data-testid="comment" />;
}
```

### Footnotes

```tsx
import { Markdown } from '@liulidesign/core/Markdown';

const article = `## The ridge walk at dawn

Start from the car park before six[^light], and the sun clears the far hills as you reach the first top.

The path back is easy going; allow two hours in all[^time].

[^light]: Earlier in June, when it is light enough by half past four.
[^time]: Three with a stop for breakfast on the top.`;

/** An article with footnotes, listed at the end and numbered as they are cited. */
export function Article() {
  return <Markdown source={article} data-testid="article" />;
}
```

### Pictures, and one that cannot load

```tsx
import { Markdown } from '@liulidesign/core/Markdown';

const trip = 'The harbor at seven, before the boats went out.\n\n![The harbor at dawn, boats at their moorings](public/photos/photo-3.png)\n\nThe route map did not upload; its description stands in.\n\n![Route map: the coast path from the harbor to the lighthouse](public/photos/route-map.png)';

/** Pictures alone in their paragraphs, at most the text's width; one that cannot load reads as its description. */
export function Picture() {
  return <Markdown source={trip} data-testid="picture" />;
}
```

## Props

| Prop | Type | Default | Description |
| --- | --- | --- | --- |
| `source` (required) | `string` |  | The Markdown text: headings, paragraphs, emphasis, links, lists with tasks, quotes, code, rules, tables and footnotes. |
| `onLinkClick` | `((href: string) => void)` |  | Runs with a pressed link's address; the app opens it. Without it links are drawn as plain text. |
| `topHeadingLevel` | `1 \| 2 \| 3 \| 4 \| 5 \| 6` | `2` | The heading level a `#` gets, so the text fits under the page's own headings. |
| `taskDoneLabel` | `string` |  | What a screen reader hears for a ticked task's mark. Defaults to "Done" in the page's language. |
| `taskOpenLabel` | `string` |  | What a screen reader hears for an empty task's mark. Defaults to "Not done" in the page's language. |
| `userSelect` | `MarkdownUserSelect` | `'text'` | `text` lets people select and copy the text; `none` for text that is pressed, not read. |
| `hasCodeCopyButton` | `boolean` | `true` | A copy button on each code block, as CodeBlock draws it, under a header with the fence's language. |
| `size` | `MarkdownSize` | `'md'` | `sm` for a comment or a card. |
| `streaming` | `boolean` | `false` | Still being written: its last block fills its lines as the words come, and divides them well once the next one starts or it is done. |
| `className` | `string` |  |  |
| `data-testid` | `string` |  |  |

## Anatomy

| Part | Element | Required | Description |
| --- | --- | --- | --- |
| root | `<view>` | yes | The blocks in a column; the text can be selected unless `userSelect` is `none`. |
| heading | `<text>` | no | A heading, read as one; `#` is at `topHeadingLevel` and each further `#` one level down. |
| paragraph | `<text>` | no | A paragraph of runs. A line end in the source is a space; two spaces before it break the line. |
| run | `<span>` | no | Bold, italic, struck or code text inside a paragraph. |
| link | `<link>` | no | A link, pressable when `onLinkClick` is set. |
| list | `<view>` | no | A bulleted or numbered list; lists nest. |
| marker | `<text>` | no | An item's bullet or number, hidden from assistive tech, which counts the items itself. |
| task | `<view>` | no | A task item's mark, empty or ticked. It shows the state; it cannot be pressed. |
| quote | `<view>` | no | A quotation, set off by a rule at its start edge. |
| code | `<?>` | no | A fenced code block drawn as a CodeBlock: colored and titled by the fence's language, long lines scrolling sideways, with a copy button unless `hasCodeCopyButton` is false. |
| rule | `<view>` | no | A hairline between sections. |

## What an app may override

- `className`: classes merged after the component's own, so they win.
- Scale tokens it reads, set in the app's stylesheet under `@theme`: `--text-footnote`, `--text-body`, `--text-callout`, `--text-title`, `--radius-control`, `--radius-checkbox`.
- Color roles it paints with, set by the theme: `accent`, `accent-solid`, `line`, `line-strong`, `on-accent-solid`, `text`, `text-muted`.

## Accessibility

- Pattern: none.
- Name: none; its content is read.
- Description: none.
- Tab: Moves through the links, when `onLinkClick` is set.
- Press target: .
- Headings are read as headings at their level, lists as lists whose items report their position, links as links named by their text.
- A task's mark is read before its text, "Done" or "Not done" in the page's language.
- A table is a Table: each cell is read with its column's heading.
- Links are underlined as well as colored, so they do not depend on color.
- Without `onLinkClick` a link is plain text and not a control: nothing looks pressable that is not.

| Contrast | Pair | Minimum | Light | Dark |
| --- | --- | --- | --- | --- |
| text | `text` on `surface` | 4.5:1 | 16.26:1 | 13.87:1 |
| markers, struck text and small headings | `text-muted` on `surface` | 4.5:1 | 5.89:1 | 6.64:1 |
| links | `accent` on `surface` | 4.5:1 | 5.62:1 | 6.19:1 |
| inline code on its tint | `text` on `text/8` over `surface` | 4.5:1 | 13.91:1 | 11.29:1 |
| code block on its tint | `text` on `text/6` over `surface` | 4.5:1 | 14.47:1 | 11.94:1 |
| ticked task mark | `on-accent-solid` on `accent-solid` | 3:1 | 5.62:1 | 4.80:1 |
| empty task mark | `line-strong` on `surface` | 3:1 | 3.47:1 | 3.53:1 |

Ratios are computed from @lingxia/view/theme and rounded down.

## Guidance

- Do: Set `topHeadingLevel` to one below the heading the text sits under.
- Do: Open links in `onLinkClick`, after checking the address is one the app means to open.
- Do: Use `sm` inside a card or a comment thread.
- Do: Set `streaming` while a reply is still being written, so no word already read moves to another line.
- Don't: Build a page's own layout from Markdown; use the components.
- Don't: Pass text from strangers and open whatever it links to.
- Don't: Use it for one styled line; a `<text>` with a `<span>` does that.

## Not yet

| Missing | Needs | Meanwhile |
| --- | --- | --- |
| An image inside a line of text. | an image run in `<text>` | Drawn as its alternative text; an image alone in its paragraph is drawn. |
| Editing: bold and lists while typing. | an editor that holds styled text | Viewing only; TextArea edits the plain source. |
| Raw HTML and definition lists. | nothing from the View | Shown as the text they were written as. |
| Going to a footnote from its reference. | scrolling a text to a node in it | The notes are listed at the end, numbered as their references. |

Related: Table, Item, TextArea.
