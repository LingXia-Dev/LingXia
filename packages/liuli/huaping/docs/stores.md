# Stores and files

Use one `createHuapingSources` for the drawings your pages and agents share.
Its function takes a nonempty key and returns options or null at once. Do the work that takes time in `load`.
For a store on a server see [the README](../README.md#a-saved-drawing). For every option and answer see [the source](source.md).

## On the device

`deviceSourceOptions` keeps the drawing in `lx.storage` and saves it automatically.
A new key opens an empty drawing or the `template` in `{ ...deviceSourceOptions(lx.storage, key), template }`.
The first change starts saving. A saved drawing always takes precedence over the template.
Keep the list of drawings in the app.

```ts
// logic/notes.ts
import { lx } from '@lingxia/logic';
import { createHuapingSources, deviceSourceOptions } from '@liulidesign/huaping/source';

export type Note = { readonly key: string; readonly title: string };
export const notes = createHuapingSources(key => deviceSourceOptions(lx.storage, `drawing/${key}`));

/** The app's own list. */
export async function listNotes(): Promise<readonly Note[]> {
  return ((await lx.storage.get('notes')) as readonly Note[] | undefined) ?? [];
}

export async function addNote(title: string): Promise<Note> {
  const note = { key: `n${Date.now()}`, title };
  await lx.storage.set('notes', [...(await listNotes()), note]);
  return note;
}

export async function deleteNote(key: string): Promise<boolean> {
  const result = await notes.remove(key);
  if (result.status === 'refused') return false;
  if (result.status === 'failed') {
    console.warn(result.error); // keep the key so deletion can be tried again
    return false;
  }
  await lx.storage.set('notes', (await listNotes()).filter(note => note.key !== key));
  return true;
}
```

The drawing goes under `drawing/${key}` and the pictures under keys of their own starting with `huaping:`.
Leave that prefix for Huaping. `lx.storage` takes 5 MiB per value and 20 MiB in all.
If a picture does not fit, the save fails and the previous drawing stays in the store.
A draft can still hold the rest. Check `state.unsaved` before closing.

`notes.remove(key)` deletes the stored drawing, tells its boards it is gone and clears the draft.
An unknown key gives `refused` with `not-found`. Without a `remove` callback it gives `refused` with `not-supported`. Both leave the draft alone.
If deleting the drawing fails, it stays open. If clearing the draft fails, the drawing is already gone.
Call `remove` again with the same key to finish before taking the note off the list.

## Storage

A source uses `storage` for unsaved drafts, waiting suggestions, My shapes, the last style the person chose
and whether the grid shows. Without it these last only while the drawing is open. `deviceSourceOptions` includes
the storage you pass it. If people sign in and out, give each their own storage with separate keys.
Make that object once per person and reuse it so their boards share changes.

## My shapes

Use `shapeLibrary(storage)` in Logic to add to My shapes or back it up. Give it the same object as the boards.

```ts
// logic/shapes.ts
import { lx } from '@lingxia/logic';
import { shapeLibrary } from '@liulidesign/huaping/source';

const shapes = shapeLibrary(lx.storage);

export async function seed(file: string) {
  const { added, skipped } = await shapes.add(file);
  return { added, skipped };
}

export function watchShapes(backup: (file: string) => void, failed: (error: unknown) => void) {
  return shapes.subscribe(() => void shapes.file().then(backup, failed));
}
```

`file()` gives the text of a `.excalidrawlib` file with an id for each shape.
`add(file)` puts new shapes first and returns their count as `added`. It rejects other files without writing anything.
`skipped` counts entries that could not be read or did not fit. A known id leaves the shape alone and counts toward neither number.
Opening or dropping a file in the editor works the same way. You can add a backup again safely.
An entry without an id gets a fresh one on each import.
Pictures stay out of My shapes. Call the function returned by `subscribe` to stop watching.

## A file

Give `fileSourceOptions` a function that finds the file's handle. Put what the file does not say beside those options.
It saves automatically when the file is writable. Add `saveMode: 'manual'` for a Save button.

```ts
// logic/files.ts
import { type FileHandle, lx } from '@lingxia/logic';
import { createHuapingSources, fileSourceOptions } from '@liulidesign/huaping/source';

/** The app's own list. A key stays when the file gets another handle, and so does the draft kept under it. */
interface Entry { readonly key: string; readonly handle: string }
const listFiles = async () => ((await lx.storage.get('files')) as readonly Entry[] | undefined) ?? [];

async function handleOf(key: string): Promise<FileHandle | null> {
  const entry = (await listFiles()).find(each => each.key === key);
  return entry ? lx.fs.handle(entry.handle).catch(() => null) : null;
}

export const fileDrawings = createHuapingSources(key => ({
  ...fileSourceOptions(() => handleOf(key)),
  storage: lx.storage,
  async saveAs({ text }) {
    const copy = await lx.pick.saveFile({ suggestedName: 'Copy.excalidraw', data: text });
    return { status: copy.status === 'ok' ? 'saved' : 'canceled' };
  },
}));

/** Lets the person pick a file, for a new entry or for one whose file is out of reach. Answers its key, or null. */
export async function pickDrawing(key?: string): Promise<string | null> {
  const picked = await lx.pick.file({ mode: 'readwrite', filters: [{ name: 'Drawing', extensions: ['excalidraw'] }] });
  if (picked.status !== 'ok') return null;
  const files = await listFiles();
  const { id } = picked.file;
  const mine = key ?? files.find(each => each.handle === id)?.key ?? id;
  await lx.storage.set('files', [{ key: mine, handle: id }, ...files.filter(each => each.key !== mine)]);
  await fileDrawings.peek(mine)?.refresh();
  return mine;
}
```

```ts
// pages/file/index.ts
import { definePage } from '@lingxia/logic';
import { fileDrawings, pickDrawing } from '../../logic/files';

export default definePage({
  data: { key: '' },
  setup(page) {
    return {
      actions: {
        syncDrawing: fileDrawings.serve,
        async openFile() {
          const key = await pickDrawing();
          if (key) page.set({ key });
        },
        async findFile() {
          await pickDrawing(page.data.key);
        },
      },
    };
  },
});
```

```tsx
// pages/file/index.tsx
import { useView } from '@lingxia/view';
import { Button } from '@liulidesign/core/Button';
import { HuapingEditor } from '@liulidesign/huaping/HuapingEditor';
import type page from './index';

export function render() {
  const { data, actions } = useView<typeof page>();
  return (
    <page>
      {data.key === '' ? (
        <Button label="Open a drawing" onClick={() => actions.openFile()} />
      ) : (
        <HuapingEditor
          channel={actions.syncDrawing}
          drawingKey={data.key}
          recoveryActions={<Button size="sm" label="Find the file" onClick={() => actions.findFile()} />}
          className="grow"
        />
      )}
    </page>
  );
}
```

The function is asked at each use, also after a restart. When it answers null the drawing opens from its draft, if there is one,
and `state.missing` is `access-revoked`: the board then shows `recoveryActions`. Once it gives a file again, `refresh()` goes on
with that one, unsaved work and all. So keep the key when the person picks the file again. Under a new key the draft would not be found.

A [bound page](../README.md#a-title-bar) checks the file again when the page returns or its window regains focus.
The file's `stat` gives the version and whether it is writable. A save checks the version again when it writes.
Huaping takes the indentation from the first indented line after the opening brace.

## A list of drawings

`drawings.overview(key)` tells how a drawing stands without loading it, also after a restart: whether edits wait to be saved, how many
suggestions wait, and how many pages show it. `drawings.subscribe` calls back when that changes.

```ts
// pages/notes/index.ts
import { definePage } from '@lingxia/logic';
import { type Note, listNotes, notes } from '../../logic/notes';

type Row = Note & { readonly mark: string };

export default definePage({
  data: { rows: [] as Row[] },
  setup(page) {
    const show = async () => {
      const rows = await Promise.all((await listNotes()).map(async (note): Promise<Row> => {
        const stands = await notes.overview(note.key).catch(() => null);
        return { ...note, mark: stands && !stands.saved ? 'Not saved' : stands?.suggestionCount ? `${stands.suggestionCount} to review` : '' };
      }));
      if (!page.signal.aborted) page.set({ rows });
    };
    return { onShow: () => void show(), onUnload: notes.subscribe(() => void show()) };
  },
});
```

To rename a drawing give its options `label: () => nameOf(key)` and call `drawings.peek(key)?.refresh()` after the change: open pages then show the new name.

A drawing opened with `drawings.open` stays in memory. Call `drawings.release(key)` once the app is done with it, as after going through many.
`peek` does not keep one open.

## What the store answers

`load` gives `{ text, version }` for a file in the open scene format or `{ drawing, version }` for a drawing.
Give `text: ''` and `version: ''` for a new one. Add `readOnly: true` to let the person look without drawing.

Any source can take `template`, a drawing or a function that returns one. It starts a new drawing when both strings
are empty, when `load` returns null or when you leave out `load`. A stored drawing takes precedence, even an empty
file with a version. The first edit makes the board eligible for saving. A function that throws fails the load.
See [a board on a server](../README.md#a-saved-drawing).

When the drawing is gone, return `{ missing: 'not-found' }` from `load` or throw an error with `code: 'E_NOT_FOUND'`.
Null also means missing without a template, after a stored version or when reading the other side of a conflict.
`drawings.open(key)` then gives null unless there is a drawing to recover from the draft.
In that case the draft opens and `state.missing` says what happened.
When the app loses access, return `{ missing: 'access-revoked' }`. A file error with `reason` set to `accessRevoked` or
`handleForgotten` means the same, even with `E_NOT_FOUND`. Without a draft, `open` rejects and the page shows why.
Pass a button in `recoveryActions` on the channel editor or view to let the person [pick the file again](#a-file).

A network error should throw. Then `open` rejects, and a binding's `show` gives null with `status: 'failed'`.

Give each stored version a different string, such as an ETag. `save` gets the version the draft started from
as `baseVersion`. Check it as part of the write. If it differs, leave the store alone and answer
`{ status: 'conflict' }`. Huaping reads the other version with `load`. To spare that read, include
`remoteVersion` and either `remoteText` or `remoteDrawing`. When the store holds a drawing the source sent
but got no answer for, the source can retry on that version without asking the person.

Return `{ status: 'saved', version }` with the new, nonempty version only after the write succeeds.
For `failed`, give `error` for logs and optionally `notice` for the person.
Automatic saving requires a `save` function. With `saveMode: 'auto'` the source retries a failed write after two seconds, doubling the delay up to a minute.
A write without an answer counts as failed after a minute, and its `signal` is aborted. The next try gets twice as long.
For a missing file answer `missing`. Automatic saves stop until the file is back.

`source.saveAs()` writes a copy through the app's `saveAs` and leaves the draft alone.
In a conflict, answering `copy` writes the draft elsewhere and then shows the stored version.
Without `saveAs` the choices are `mine` and `theirs`.

## Drafts

For a file or a server, give the options `storage: lx.storage` to keep unsaved work and waiting suggestions on the device.
The source schedules a draft write within a second. Until the device answers, closing may still lose work.
Use distinct drawing keys across collections that share `storage`, for example `plans/42` and `notes/42`.
Opening the same key twice through different collections that use the same `storage` object throws.
`deviceSourceOptions` handles its own drafts and uses the storage key you give it. Give each drawing a distinct storage key too.

An editor shows a restored draft and asks whether to keep it. Automatic saving waits until the person keeps it or draws on.
A draft the source cannot read, or cannot apply to a read-only drawing, waits as `unread-draft`.
While it waits, the source leaves it in place.

To ask in the app's own dialog, pass the kinds you take over as `appAsks` on the editor.
Use the id of the question you showed, even if the person takes time to answer.

```ts
// logic/questions.ts
import type { AnswerResult, EditResult, HuapingSource } from '@liulidesign/huaping/source';

type Choose = <Choice extends string>(question: string, choices: readonly Choice[]) => Promise<Choice>;

/** Asks the first thing that waits. Each `kind` is answered by the method of its name. */
export async function askNext(source: HuapingSource, choose: Choose): Promise<AnswerResult | EditResult | null> {
  const { waiting: [item], hasSaveAs } = source.getState();
  switch (item?.kind) {
    case 'conflict':
      return source.answerConflict(item.id, await choose('Which one stays?', hasSaveAs ? ['mine', 'theirs', 'copy'] : ['mine', 'theirs']));
    case 'restored-draft':
      return source.answerRestoredDraft(item.id, await choose('Keep the unsaved changes?', ['keep', 'discard']));
    case 'unread-draft':
      return source.answerUnreadDraft(item.id, await choose('Try to open the old draft again?', ['bring-back', 'discard']));
    case 'suggestion':
      return source.answerSuggestion(item.id, await choose(item.suggestion.note ?? 'Take this change?', ['accept', 'reject']));
    default:
      return null;
  }
}
```

For `askNext` take over all four kinds with `appAsks={['conflict', 'restored-draft', 'unread-draft', 'suggestion']}`.
For just `appAsks={['conflict']}`, ask only about conflicts. The editor still marks that something waits.

Read `state.waiting` again after an answer. A canceled copy can leave the question open.
A failed save can reveal a newer conflict with a different id. Even a refused answer can have written a copy
if the person drew more while it was being written (`edited-meanwhile`).

## A file that is not all right

If a field holds a value Huaping cannot use, such as a number for a color, the board shows a default.
The file keeps the original value until somebody changes that field. See `state.problems` for what could not be read.
When saving over the file would lose something, `source.save()` is refused as `not-whole`.
Supply `saveAs` so the person can save a copy.
For words to show the person, import `formatProblemWords` from `@liulidesign/huaping/source`
and pass `state.problems` and their language. Keep each problem's `message` for logs.

`LIMITS` allows 10,000 live elements, an estimated 8 MB of drawing data, 10 MB of picture data URLs
and 2,000 points per stroke. Labels count as elements. A larger drawing can open.
Edits that increase an exceeded limit can be refused as `too-large`. Moving or deleting elements can still work.

## A drawing the page holds

Without a source, `onChange` gives the page the drawing after each change.
A page action takes 64 KiB. To send just what changed to Logic, use `onOps`.

```ts
// pages/pad/index.ts
import { definePage } from '@lingxia/logic';
import { type DrawingOp, applyOps, emptyDrawing } from '@liulidesign/huaping/schema';

export default definePage({
  setup() {
    let drawing = emptyDrawing();
    return {
      actions: {
        async keep(ops: readonly DrawingOp[]) {
          drawing = applyOps(drawing, ops, { lenient: true }).drawing;
        },
      },
    };
  },
});
```

```tsx
// pages/pad/index.tsx
import { useView } from '@lingxia/view';
import { HuapingEditor } from '@liulidesign/huaping/HuapingEditor';
import type page from './index';

export function render() {
  const { actions } = useView<typeof page>();
  return (
    <page>
      <HuapingEditor onOps={actions.keep} label="Pad" className="grow" />
    </page>
  );
}
```

Start both sides from the same drawing, here an empty one. This copy lives only as long as the page.
A large change comes in several calls, each after the previous answer. A failed call can arrive again.
`lenient` skips operations that do not apply to the copy. A single element or picture still has to fit in one call.
For dropped or pasted picture files use a source. Without either callback, the editor asks before the person leaves a changed drawing.
