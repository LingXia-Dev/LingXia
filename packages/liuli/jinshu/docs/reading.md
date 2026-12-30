# Reading

`JinshuView` shows a document to read, and scrolls with the page around it; give a long one `scrollable` and a height, so that it builds only
what is near the screen. All its props are in its [reference](JinshuView.md).

## An outline

An outline shares a handle with the reader or the editor: a press scrolls there, and scrolling moves the tint. With `scrollable` the
reader tells the handle where it is; in a scroller of the page's own, `nav.onVisibleChange` does.

```tsx
// parts/Chapters.tsx
import { Outline } from '@liulidesign/core/Outline';
import { JinshuView, useJinshuNav } from '@liulidesign/jinshu/JinshuView';
import type { JinshuDocument } from '@liulidesign/jinshu/schema';

export function Chapters({ doc }: { readonly doc: JinshuDocument }) {
  const nav = useJinshuNav();
  return (
    <view className="grow basis-0 min-h-0 flex-row gap-6">
      <Outline {...nav.outline(doc)} className="w-48 shrink-0" />
      <scroll onVisibleChange={nav.onVisibleChange} className="grow basis-0 min-w-0">
        <JinshuView doc={doc} nav={nav} />
      </scroll>
    </view>
  );
}
```

`nav.outline(doc)` lists the headings of a document the page holds, and `nav.outline()` those of what is shown over `docKey`.
`nav.openFind()` opens the find field, for a phone that has no Mod+F. An editor takes `nav` too, with `nav.undo()` and `nav.redo()` beside it.

## Where a person left off

Give the sources a `progress` store, and a reader with a `docKey` goes on where the person stopped. It adds up what they read and played as well:

```ts
// logic/lessons.ts
import { lx } from '@lingxia/logic';
import { playedRatio, type JinshuProgress } from '@liulidesign/jinshu/schema';
import { createJinshuSources, deviceSourceOptions } from '@liulidesign/jinshu/source';

const load = async (key: string) => (await lx.storage.get(`progress/${key}`)) as JinshuProgress | undefined;

export const lessons = createJinshuSources(key => ({
  ...deviceSourceOptions(lx.storage, `lesson/${key}`),
  progress: { load, save: (key, progress) => lx.storage.set(`progress/${key}`, JSON.parse(JSON.stringify(progress))) },
}));

/** How much of the video in block `id` was played, from 0 to 1. */
export async function playedOf(key: string, id: string): Promise<number> {
  const progress = await load(key);
  return progress ? playedRatio(progress, id) : 0;
}
```

What counts as having read something is for the app to say. With `onObserve` on the reader its events go to the page, and the store hears none.

## What changed

`<JinshuDiff before={before} after={after} />` matches blocks by `id`. For Markdown, use
`const after = markdownToDocument(text, { previous: before }).doc` to keep matching ids.
Text cannot be selected. Custom blocks show their type and fallback. Give `onLinkClick` to open links in rendered blocks
and `resolveSrc` to load stored media addresses.

`diffDocuments(before, after)` produces the same comparison in Logic. On a modified paragraph or heading,
`marksChanged` means the plain text stayed equal while the normalized runs changed, including links and inline formulas.
It can accompany a change of level or block type. When words change, the card compares formatting on the words that stayed.

## When a document cannot be shown

Its place says why, with Retry where that may help. `recoveryActions` adds the app's own buttons there, and `fallback` of the
reader replaces all of it.
