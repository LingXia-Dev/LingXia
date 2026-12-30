# @liulidesign/jinshu

Jinshu (锦书) is a block document that people and AI agents write together: a reader, an editor and a comparison for GPU
pages, a source in Logic that keeps the draft, saves, undoes and has an agent's changes reviewed, and tools for agents.

A document is stored as JSON in which every block has an id, or as a Markdown file that other programs open too. What Jinshu
does not know in a Markdown file stays in the file.

One person and their agents write on one draft. When another device saves the same document, the person is asked which
version stays; two people do not write at once. Status: preview.

- [Install](#install) · [A first page](#a-first-page) · [A saved document](#a-saved-document) · [A title bar](#a-title-bar) · [An agent](#an-agent)
- By task: [stores and files](docs/stores.md) · [pictures and other files](docs/pictures.md) · [reading](docs/reading.md) · [agents](docs/agents.md) · [custom blocks](docs/blocks.md) · [text formats and the command line](docs/text.md) · [tests](docs/tests.md)
- To look up: [the source](docs/source.md) · [the format](docs/format.md) · [JinshuEditor](docs/JinshuEditor.md) · [JinshuView](docs/JinshuView.md) · [JinshuDiff](docs/JinshuDiff.md)

## Install

```sh
npm install @liulidesign/jinshu @liulidesign/core
```

It needs a GPU View lxapp with `@lingxia/view` and `@lingxia/logic`.

<!-- components:start -->
3 components, each at its own import path, and all of their exports from `@liulidesign/jinshu`:

| Import | Exports | What it is |
| --- | --- | --- |
| `@liulidesign/jinshu/JinshuView` | JinshuProvider, useJinshuNav, JinshuView | A Jinshu document, read: text, media, tables and custom blocks, with resume and reading observations |
| `@liulidesign/jinshu/JinshuEditor` | useJinshuNav, JinshuProvider, JinshuEditor | A Jinshu document, edited block by block, with history, saving, and a review of what an agent changed or asks |
| `@liulidesign/jinshu/JinshuDiff` | JinshuDiff | What changed between two versions of a Jinshu document, block by block, with words struck and inserted |
<!-- components:end -->

`@liulidesign/jinshu/schema` is the format, for pages and Logic: types, `createDocument` with `paragraph`, `heading` and a function for every
other block, `applyOps`, `markdownToDocument`, `diffDocuments`, `defineBlock`. `@liulidesign/jinshu/source` is for Logic only:
`createJinshuSources`, `createJinshuTools`; a page imports nothing but types from it.

## A first page

A page alone is enough for a document nobody keeps:

```tsx
// pages/note/index.tsx
import { useLocal } from '@lingxia/view';
import { JinshuEditor } from '@liulidesign/jinshu/JinshuEditor';
import { createDocument, paragraph, type JinshuDocument } from '@liulidesign/jinshu/schema';

const blank = createDocument({ blocks: [paragraph('')] });

export function render() {
  const note = useLocal<JinshuDocument>(blank);
  return (
    <page>
      <JinshuEditor doc={note.value} onChange={next => note.set(next)} scrollable className="grow basis-0 min-h-0" />
    </page>
  );
}
```

`onChange` gives the page the updated document after each edit, and half a second after typing pauses.
Use a source with `storage` for drafts that must survive a restart.

Pass `scrollable`, with a height to fill,
where the document is what the page is for; leave it out for one that scrolls with other content. `<JinshuView doc={…} />` shows one to read.

## A saved document

A document that is saved, or that an agent works on, lives in Logic: a source owns the one draft of it, and a channel connects a
page to that draft. The app says where each key is stored; which documents there are is the app's own list. Put all sources in one
file, which pages and agents share:

```ts
// logic/documents.ts
import { lx } from '@lingxia/logic';
import { createJinshuSources } from '@liulidesign/jinshu/source';

const urlOf = (key: string) => `https://api.example.com/documents/${encodeURIComponent(key)}`;

// Without a version nobody would notice that two devices save over each other.
function versionOf(answer: Response): string {
  const tag = answer.headers.get('etag');
  if (!tag) throw new Error('The server must send an ETag with a document.');
  return tag;
}

export const documents = createJinshuSources(key => ({
  async load() {
    const answer = await fetch(urlOf(key));
    if (answer.status === 404) return { text: '', version: '' }; // a new document; null says that there is none
    if (!answer.ok) throw new Error(`HTTP ${answer.status}`);
    return { text: await answer.text(), version: versionOf(answer) };
  },
  // `text` is the whole file, and `baseVersion` the version it goes over.
  async save({ text, baseVersion }) {
    const answer = await fetch(urlOf(key), { method: 'PUT', body: text, headers: baseVersion ? { 'if-match': baseVersion } : { 'if-none-match': '*' } });
    if (answer.status === 412) return { status: 'conflict' };
    if (answer.status === 507) return { status: 'failed', error: 'HTTP 507', notice: 'Your storage is full' };
    if (!answer.ok) return { status: 'failed', error: `HTTP ${answer.status}` };
    return { status: 'saved', version: versionOf(answer) };
  },
  storage: lx.storage, // keeps what is not saved on the device, within a second
  saveMode: 'auto', // without this only the Save button and `source.save()` save
}));
```

`text` is JSON here; with `format: 'markdown'` beside these options it is a [Markdown file](docs/stores.md#markdown-or-json).

**A key names one document of one person**, for good: the draft on the device is found by it. Where people sign in and out, put the
person in it, such as `${userId}/plan`, or the next one finds the draft of the last.

```ts
// pages/write/index.ts
import { definePage } from '@lingxia/logic';
import { documents } from '../../logic/documents';

export default definePage({ actions: { syncDoc: documents.serve } });
```

```tsx
// pages/write/index.tsx
import { useView } from '@lingxia/view';
import { JinshuEditor } from '@liulidesign/jinshu/JinshuEditor';
import type page from './index';

export function render() {
  const { actions } = useView<typeof page>();
  return (
    <page>
      <JinshuEditor channel={actions.syncDoc} docKey="plan" scrollable className="grow basis-0 min-h-0" />
    </page>
  );
}
```

`JinshuView` takes the same `channel` and `docKey`; one `<JinshuProvider channel={actions.syncDoc}>` around several readers and editors
gives it to all of them. The editor asks the person all that has to be asked: which version
stays after a conflict, what becomes of a draft from before a crash, whether to take an agent's change. After a crash all is there that `unsaved` said is `on-device`. For a file or the device, one function gives all the options: [stores and files](docs/stores.md).

In Logic, `await documents.open(key)` gives the source itself. It is null when there is no such document, and rejects when `load` failed; `documents.peek(key)` gives it only if it is open already.

```ts
// logic/today.ts
import { paragraph } from '@liulidesign/jinshu/schema';
import type { EditResult } from '@liulidesign/jinshu/source';
import { documents } from './documents';

/** Puts the date at the end. The result says whether it is in, or why not; `source.undo(result.batchId)` takes just that back. */
export async function addDate(key: string): Promise<EditResult | null> {
  const source = await documents.open(key);
  // By the person, whose button it is: their Undo takes it back too. Without `by` it is the app's.
  return source && source.apply([{ op: 'insert', at: { end: 'doc' }, blocks: [paragraph(new Date().toDateString())] }], { by: 'person' });
}
```

## A title bar

`documents.bind(page, write)` keeps a page's data up to date with how its document stands. It also has the source look at the store
again whenever the page is shown again and whenever its window has the focus again.

```ts
// pages/plan/index.ts
import { definePage, type } from '@lingxia/logic';
import { emptyJinshuPageState } from '@liulidesign/jinshu/source';
import { documents } from '../../logic/documents';

export default definePage({
  params: type<{ key: string }>(),
  data: { doc: emptyJinshuPageState() },
  setup(page) {
    const shown = documents.bind(page, (data, state) => {
      data.doc = state;
    });
    return {
      async onLoad({ key }) {
        await shown.show(key); // null, and `status` says why, when it cannot be shown
      },
      actions: { syncDoc: documents.serve },
    };
  },
});
```

```tsx
// pages/plan/index.tsx
import { useView } from '@lingxia/view';
import { Button } from '@liulidesign/core/Button';
import { JinshuEditor, useJinshuNav } from '@liulidesign/jinshu/JinshuEditor';
import type page from './index';

const words = { saved: 'Saved', dirty: 'Not saved yet', saving: 'Saving', conflict: 'Changed elsewhere', failed: 'Not saved' } as const;

export function render() {
  const { data: { doc }, actions } = useView<typeof page>();
  const nav = useJinshuNav();
  const status = doc.missing === 'not-found' ? 'File missing'
    : doc.missing === 'access-revoked' ? 'File access lost'
    : doc.saveNotice ?? (doc.status === 'ready' ? words[doc.saveStatus] : doc.status);
  return (
    <page>
      <view className="flex-row items-center gap-2 p-3">
        <text className="text-body">{doc.title || 'Plan'}</text>
        <text className="text-footnote text-muted">{status}</text>
        {doc.waitingCount > 0 && <text className="text-footnote">{`${doc.waitingCount} to answer`}</text>}
        <Button label="Undo" variant="ghost" disabled={!nav.state.canUndo} onClick={() => nav.undo()} />
        <Button label="Redo" variant="ghost" disabled={!nav.state.canRedo} onClick={() => nav.redo()} />
      </view>
      {doc.key !== '' && <JinshuEditor nav={nav} hasUndo={false} channel={actions.syncDoc} docKey={doc.key} scrollable className="grow basis-0 min-h-0" />}
    </page>
  );
}
```

Before the app closes, one call saves every open document, those with `saveMode: 'manual'` too, and says which would still lose something:

```ts
// logic/closing.ts
import { documents } from './documents';

/** Whether the app may close. What could not be saved but is on the device is there again next time, so nobody is asked about it. */
export async function mayClose(ask: (question: string) => Promise<boolean>): Promise<boolean> {
  const result = await documents.saveAll();
  return result.status === 'safe' || ask(`Part of ${result.keys.join(', ')} is not saved. Close all the same?`);
}
```

It answers within half a minute, however slow a store is. A guard that must answer at once reads `documents.unsaved`: only
`'in-memory'` means that something would be lost. The editor asks by itself before its page is left.

## An agent

An agent reads the document, proposes a change, and hears what the person decided:

```ts
// logic/ada.ts
import type { JinshuOp } from '@liulidesign/jinshu/schema';
import { documents } from './documents';

/** Whatever thinks: it gets the document as markup with ids, and gives ops, such as `{ op: 'edit', id: 'intro', find: 'was', replace: 'were' }`. */
export type Think = (markup: string) => Promise<readonly JinshuOp[]>;

export async function propose(key: string, think: Think, note: string): Promise<string> {
  const ada = (await documents.open(key))?.agent({ id: 'ada', label: 'Ada' });
  if (!ada) return 'There is no such document.';
  const ops = await think(ada.read().markup); // the person may write on meanwhile
  const result = ada.apply(ops, { note });
  if (result.status === 'refused') return `Not done: ${result.problems.map(({ message }) => message).join(' ')}`;
  if (result.status !== 'suggested') return 'It is like that already.';
  // In the document the person now sees the change and the note, and accepts or rejects it.
  const review = await ada.waitForReview(result.suggestionId);
  if (review.outcome === 'accepted-in-part') return `The person took it without ${review.unacceptedIds.join(', ')}.`;
  return review.outcome === 'accepted' ? 'The person took it.' : `Nothing came of it: ${review.outcome}.`;
}
```

What the person changed since the agent read it is never written over: the edit is `refused` as `changed-since`, and the agent
reads again. For a model with tools, `createJinshuTools` has them ready: [agents](docs/agents.md).
