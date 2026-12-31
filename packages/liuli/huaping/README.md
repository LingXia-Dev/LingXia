# @liulidesign/huaping

Huaping (画屏) is a hand-drawn whiteboard for LingXia GPU pages. Show a drawing with `HuapingView` or let
the person draw with `HuapingEditor`. A source in Logic holds the draft, saves it and lets the person
review an agent's changes.

Huaping is in preview. It stores drawings in the open scene format (`.excalidraw`). One person and their agents share a draft.
If another device saves a different version while this one has unsaved work, the editor asks which version to keep.

- [Huaping and Excalidraw](#huaping-and-excalidraw)
- [Install](#install) · [A first page](#a-first-page) · [A saved drawing](#a-saved-drawing) · [A title bar](#a-title-bar) · [An agent](#an-agent)
- By task: [stores and files](docs/stores.md) · [pictures and export](docs/pictures.md) · [drawing in code](docs/sketch.md) · [agents](docs/agents.md) · [your own tools](docs/tools.md) · [tests](docs/tests.md)
- To look up: [the source](docs/source.md) · [drawings, edits and `nav`](docs/schema.md) · [HuapingEditor](docs/HuapingEditor.md) · [HuapingView](docs/HuapingView.md)

## Huaping and Excalidraw

[Excalidraw](https://github.com/excalidraw/excalidraw) is the whiteboard Huaping is measured against. The two share a
file format: a drawing made in either opens in the other, with its groups, frames, labels, attached arrows, links and
pictures. What Huaping does not know in a file stays in it. You can also copy in one and paste in the other.

Excalidraw is a React component for the web. Huaping draws natively in a LingXia GPU page, without a WebView, on
phones, tablets and desktops.

| | Huaping |
| --- | --- |
| Works as you know it | Shapes, arrows that stay attached, elbow arrows, pen, text, frames, pictures, the grid, My shapes (`.excalidrawlib` files open too), the command search, export as PNG, SVG or a file, the hand-drawn look, most shortcuts |
| Done differently | An agent's change is a suggestion on the board that the person takes in whole or in part. With `storage` the device keeps the unsaved draft, and a conflict asks which version to keep. On a tablet the pen draws and a finger moves the paper; a pen that goes around things selects them, and a tap of two fingers undoes. A pen stroke held still at its end becomes the clean shape. Words on a dark fill turn light by themselves. A pasted spreadsheet becomes a table and the text of a Mermaid flowchart or sequence diagram its shapes, each one undo away from the plain words. |
| Not there yet | Mermaid diagrams other than flowcharts and sequence diagrams, moving the paper with Space held or the wheel button |
| Not planned | Several people drawing at once, embedded web pages |

## Install

```sh
npm install @liulidesign/huaping @liulidesign/core
```

It needs a GPU View lxapp with `@lingxia/view` and `@lingxia/logic`.

<!-- components:start -->
2 components, each at its own import path, and all of their exports from `@liulidesign/huaping`:

| Import | Exports | What it is |
| --- | --- | --- |
| `@liulidesign/huaping/HuapingView` | HuapingProvider, useHuapingNav, HuapingView | A hand-drawn whiteboard drawing, read: pan, zoom, fit and links |
| `@liulidesign/huaping/HuapingEditor` | HuapingProvider, useHuapingNav, HuapingEditor | A hand-drawn whiteboard, edited: shapes, arrows, notes, pen, text and pictures, with an agent's suggestions to review |
<!-- components:end -->

| Import | What it is |
| --- | --- |
| `@liulidesign/huaping/schema` | The format, for pages and Logic: types, `parseDrawing`, `serializeDrawing`, `sketch`, `textOf`, `applyOps`, `drawingToSvg`, `LIMITS` |
| `@liulidesign/huaping/source` | For Logic only: `createHuapingSources`, `createHuapingTools`, `fileSourceOptions`, `deviceSourceOptions`, `emptyHuapingPageState`, `shapeLibrary`, `readImage`, `formatProblemWords`. A page imports nothing but types from it |
| `@liulidesign/huaping/jinshu` | `drawingBlock` and `drawingAttributes` for [a drawing in a document](docs/jinshu.md) |

## A first page

For a drawing that lasts only as long as its page, put an editor on the page.

```tsx
// pages/sketch/index.tsx
import { HuapingEditor } from '@liulidesign/huaping/HuapingEditor';

export function render() {
  return (
    <page>
      <HuapingEditor label="Sketch" className="grow" />
    </page>
  );
}
```

Give the board a height with `grow` or `h-96`. `defaultDrawing` starts it from a drawing, and
`<HuapingView drawing={…} label="Plan" className="grow" />` shows one to read.

Words are in the system's font. For handwriting add [`@liulidesign/huaping-font`](../huaping-font/README.md) or a font
of your own, and name it in `fonts`.

## A saved drawing

Keep a drawing you save or share with an agent in Logic. The app keeps the list of drawings and says where
each key is stored. Put the sources in one file that pages and agents share.

```ts
// logic/drawings.ts
import { lx } from '@lingxia/logic';
import { createHuapingSources } from '@liulidesign/huaping/source';
import { plan } from '../shared/plan';

const urlOf = (key: string) => `https://api.example.com/drawings/${encodeURIComponent(key)}`;

// Without a version nobody would notice that two devices save over each other.
function versionOf(answer: Response): string {
  const tag = answer.headers.get('etag');
  if (!tag) throw new Error('The server must send an ETag with a drawing.');
  return tag;
}

export const drawings = createHuapingSources(key => ({
  template: plan,
  async load() {
    const answer = await fetch(urlOf(key), { signal: AbortSignal.timeout(30_000) });
    if (answer.status === 404) return null; // This server lets a new key start from the plan.
    if (!answer.ok) throw new Error(`HTTP ${answer.status}`);
    return { text: await answer.text(), version: versionOf(answer) };
  },
  // `text` is the whole file, and `baseVersion` the version it goes over. `signal` ends a request that hangs.
  async save({ text, baseVersion, signal }) {
    const answer = await fetch(urlOf(key), { signal, method: 'PUT', body: text, headers: baseVersion ? { 'if-match': baseVersion } : { 'if-none-match': '*' } });
    if (answer.status === 412) return { status: 'conflict' };
    if (answer.status === 507) return { status: 'failed', error: 'HTTP 507', notice: 'Your storage is full' };
    if (!answer.ok) return { status: 'failed', error: `HTTP ${answer.status}` };
    return { status: 'saved', version: versionOf(answer) };
  },
  storage: lx.storage,
  saveMode: 'auto', // leave out for a Save button
}));
```

```ts
// pages/draw/index.ts
import { definePage } from '@lingxia/logic';
import { drawings } from '../../logic/drawings';

export default definePage({ actions: { syncDrawing: drawings.serve } });
```

```tsx
// pages/draw/index.tsx
import { useView } from '@lingxia/view';
import { HuapingEditor } from '@liulidesign/huaping/HuapingEditor';
import type page from './index';

export function render() {
  const { actions } = useView<typeof page>();
  return (
    <page>
      <HuapingEditor channel={actions.syncDrawing} drawingKey="plan" label="Plan" className="grow" />
    </page>
  );
}
```

`HuapingView` takes the same `channel` and `drawingKey`. The editor asks about conflicts, restored drafts and
suggestions. For a file or a drawing kept on the device see [stores and files](docs/stores.md).

Give the source `storage` for [what the device keeps](docs/stores.md#storage), including [My shapes](docs/stores.md#my-shapes).

In Logic, `await drawings.open(key)` gives the source. It gives null for an unknown key, or for a drawing that is not there when the source has no `template` and no draft. If access was revoked and there is no draft, it rejects.
A network failure during loading rejects the promise. `drawings.peek(key)` gives the source only if it is open already.
What `open` gave stays open until `drawings.release(key)`.
Use [`source.edit`](docs/sketch.md#edits) to change it.

```ts
// logic/progress.ts
import { FILLS } from '@liulidesign/huaping/schema';
import { drawings } from './drawings';

export async function markDone(key: string, step: string): Promise<boolean> {
  const source = await drawings.open(key);
  if (!source) return false;
  const result = source.edit(plan => plan.style(step, { backgroundColor: FILLS.mint }).setText(step, 'Done'));
  if (result.status === 'refused') console.warn(result.reason, result.problems[0]?.message);
  return result.status !== 'refused';
}
```

## A title bar

Use `drawings.bind(page, write)` to keep the title and save status in the page's data. The binding checks the store
when the page returns or the window regains focus.

```ts
// pages/plan/index.ts
import { definePage, type } from '@lingxia/logic';
import { emptyHuapingPageState } from '@liulidesign/huaping/source';
import { drawings } from '../../logic/drawings';

export default definePage({
  params: type<{ key: string }>(),
  data: { drawing: emptyHuapingPageState() },
  setup(page) {
    const board = drawings.bind(page, (data, drawing) => {
      data.drawing = drawing;
    });
    return {
      async onLoad({ key }) {
        await board.show(key); // null, and `status` says why, when it cannot be shown
      },
      actions: { syncDrawing: drawings.serve },
    };
  },
});
```

```tsx
// pages/plan/index.tsx
import { useView } from '@lingxia/view';
import { Button } from '@liulidesign/core/Button';
import { HuapingEditor, useHuapingNav } from '@liulidesign/huaping/HuapingEditor';
import type page from './index';

const progress = { loading: 'Loading…', missing: 'Drawing not found', failed: 'Couldn’t load this drawing' } as const;
const words = { saved: 'Saved', dirty: 'Not saved yet', saving: 'Saving', conflict: 'Changed elsewhere', failed: 'Not saved' } as const;

export function render() {
  const { data: { drawing }, actions } = useView<typeof page>();
  const nav = useHuapingNav();
  const status = drawing.missing === 'not-found' ? 'File missing'
    : drawing.missing === 'access-revoked' ? 'File access lost'
    : drawing.status === 'ready' ? drawing.saveNotice ?? words[drawing.saveStatus] : progress[drawing.status];
  return (
    <page>
      <view className="flex-row items-center gap-2 p-3">
        <text className="text-body">{drawing.title || 'Plan'}</text>
        <text className="text-footnote text-muted">{status}</text>
        {drawing.waitingCount > 0 && <text className="text-footnote">{`${drawing.waitingCount} to answer`}</text>}
        <Button label="Undo" variant="ghost" disabled={!nav.state.canUndo} onClick={() => nav.undo()} />
        <Button label="Redo" variant="ghost" disabled={!nav.state.canRedo} onClick={() => nav.redo()} />
      </view>
      {drawing.key !== '' && <HuapingEditor nav={nav} hasUndo={false} channel={actions.syncDrawing} drawingKey={drawing.key} label="Plan" className="grow" />}
    </page>
  );
}
```

A page bound with `drawings.bind` saves its drawing, or keeps the draft, as soon as it is left or the app goes to the background.

Before the app closes, call `drawings.saveAll()`. It tries to save every open drawing, including manual ones. A `would-lose` result names the keys whose work may be lost.

```ts
// logic/closing.ts
import { drawings } from './drawings';

/** Whether the app may close. What could not be saved but is on the device is there again next time, so nobody is asked about it. */
export async function mayClose(ask: (question: string) => Promise<boolean>): Promise<boolean> {
  const result = await drawings.saveAll();
  return result.status === 'safe' || ask(`Part of ${result.keys.join(', ')} is not saved. Close all the same?`);
}
```

It waits up to 25 seconds. A guard that must answer at once checks `drawings.unsaved`.
The value `'in-memory'` means work is at risk. The editor also checks for unsaved work when the person leaves the page.

## An agent

Give an agent a handle for the conversation. Here it reads the drawing, proposes a change and waits for the person.

```ts
// logic/ada.ts
import { drawings } from './drawings';

export type Step = { readonly id: string; readonly words: string };
/** Give each new step an id that is free in the drawing. */
export type Think = (content: string) => Promise<readonly Step[]>;

export async function propose(key: string, think: Think, note: string): Promise<string> {
  const ada = (await drawings.open(key))?.agent({ id: 'ada', label: 'Ada' });
  if (!ada) return 'There is no such drawing.';
  const steps = await think(ada.read().content); // the person may draw on meanwhile
  const result = ada.edit(plan => {
    steps.forEach(({ id, words }, i) => {
      const before = steps[i - 1];
      plan.shape(id, 'rectangle', before ? { place: { side: 'right', of: before.id } } : [0, 0, 160, 80], { text: words });
      if (before) plan.arrow(`${before.id}-to-${id}`, before.id, id);
    });
  }, { note });
  if (result.status === 'refused') return `Not done: ${result.problems.map(({ message }) => message).join(' ')}`;
  if (result.status !== 'suggested') return 'It is like that already.';
  // The editor shows the change and the note for the person to review.
  const decision = await ada.waitForReview(result.suggestionId);
  if (decision.outcome === 'accepted') return 'The person took it.';
  if (decision.outcome === 'accepted-in-part') {
    const left = decision.unacceptedIds.join(', ') || 'the background';
    return `The person took part of it and left out ${left}.`;
  }
  return decision.outcome === 'rejected' ? 'The person did not want it.' : `Nothing came of it: ${decision.outcome}.`;
}
```

A saved drawing can still have a suggestion waiting. If an edit is refused as `changed-since`, read the drawing again before retrying.

For a model with tools, `createHuapingTools` gives `huaping_list`, `huaping_read`, `huaping_edit` and `huaping_undo`.
Pass the drawing's `key` to the last three. Call `await tool.assess(args, call)` and ask the person before a `write`.
Then call `await tool.run(args, call)` with the same arguments. See [agents](docs/agents.md).
