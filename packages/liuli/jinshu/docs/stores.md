# Stores and files

Where a document is kept: on the device, in a file the person picks, or on a server as in the [README](../README.md#a-saved-document).
Every option and answer is in [the source](source.md).

## On the device

`deviceSourceOptions` gives all options for a document in `lx.storage`. It saves by itself.

```ts
// logic/notes.ts
import { lx } from '@lingxia/logic';
import { createJinshuSources, deviceSourceOptions } from '@liulidesign/jinshu/source';

export type Note = { readonly key: string; readonly title: string };
export const notes = createJinshuSources(key => deviceSourceOptions(lx.storage, `note/${key}`));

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
  if (result.status === 'failed') return false; // the device did not do all of it: called again, it goes on from there
  await lx.storage.set('notes', (await listNotes()).filter(note => note.key !== key));
  return true;
}
```

`remove` deletes the stored document and what is left of its draft, and pages that show it say that it is gone. For a store of
your own, give the source a `remove` that deletes what is stored, such as `remove: () => api.delete(key)`; without one nothing is deleted,
and the answer is `refused` as `not-supported`.

## A file

`fileSourceOptions` gives all options for a Markdown file from `lx.pick` or `lx.fs`. It saves by itself too. With
`saveMode: 'manual'` beside them only the Save button does, and `saveAll()` as the app closes: ask before that where the person is to say
when their file is written. A source is asked for by key, so the app remembers which file a key
stands for.

```ts
// logic/files.ts
import { type FileHandle, lx } from '@lingxia/logic';
import { createJinshuSources, fileSourceOptions } from '@liulidesign/jinshu/source';

const files = new Map<string, FileHandle>();

export const fileDocuments = createJinshuSources(key => {
  const file = files.get(key);
  if (!file) return null; // no such document
  return {
    ...fileSourceOptions(file),
    storage: lx.storage,
    async saveAs({ text }) {
      const copy = await lx.pick.saveFile({ suggestedName: 'Copy.md', data: text });
      return { status: copy.status === 'ok' ? 'saved' : 'canceled' };
    },
  };
});

/** The key of the file the person picked, or null. */
export async function pickDocument(): Promise<string | null> {
  const picked = await lx.pick.file({ mode: 'readwrite', filters: [{ name: 'Markdown', extensions: ['md'] }] });
  if (picked.status !== 'ok') return null;
  files.set(picked.file.id, picked.file);
  return picked.file.id;
}

/** After a restart: finds the file again by its key. False when it is gone. */
export async function findDocument(key: string): Promise<boolean> {
  try {
    files.set(key, await lx.fs.handle(key));
    return true;
  } catch {
    return false;
  }
}
```

```ts
// pages/file/index.ts
import { definePage } from '@lingxia/logic';
import { fileDocuments, pickDocument } from '../../logic/files';

export default definePage({
  data: { key: '' },
  setup(page) {
    return {
      actions: {
        syncDoc: fileDocuments.serve,
        async openFile() {
          const key = await pickDocument();
          if (key) page.set({ key });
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
import { JinshuEditor } from '@liulidesign/jinshu/JinshuEditor';
import type page from './index';

export function render() {
  const { data, actions } = useView<typeof page>();
  return (
    <page>
      {data.key === '' ? (
        <Button label="Open a file" onClick={() => actions.openFile()} />
      ) : (
        <JinshuEditor channel={actions.syncDoc} docKey={data.key} scrollable className="grow basis-0 min-h-0" />
      )}
    </page>
  );
}
```

The draft of a file is found by its key. Keep the key in the app's list of recent files, and `await findDocument(key)` before the
document is shown: under another key, what was unsaved would stay on the device unseen. Where the same file has got another key,
`fileDocuments.moveDraft(oldKey, newKey)` takes the draft along; call it before the new key is opened.

A file changed by another program is noticed when the window has the focus again, where a page is [bound](../README.md#a-title-bar)
to it, and at the latest by the next save.

## Markdown or JSON

`format` says what `text` is. `'json'`, the default, holds every block and mark. `'markdown'` is for files that people open
elsewhere too, and holds what Markdown can say:

- An edit that Markdown has no form for is refused with the problem `FORMAT`, and the editor offers only what fits: see the Markdown section of
  [the format](format.md).
- Blocks that nobody touched keep every byte; one that was edited may be written anew as a whole. What a document cannot hold, such as the definition or the title
  of a link, stays in the file too. When a save would lose such lines all the same, nothing is written: the person is asked, and
  the save is `refused` as `would-drop`.
- Markdown has no ids. They are made on each read, and a block keeps its own as long as its text or its place is the same; one that
  another program both moved and changed gets a new one. To compare two texts with `JinshuDiff`, read the second with
  `markdownToDocument(text, { previous: before })`, so that the same blocks have the same ids.

## What the store answers

`load` gives `{ text, version }`, where `text` is the file as it is stored; an empty one is a new document. `{ doc, version }` does as
well, for a store that holds the parsed JSON. Null, an error with the code `E_NOT_FOUND`, or null in place of the options says that there is no
such document: the page says so and `documents.open(key)` is null. With a `template`, a null from `load`
starts a new document from it, so say of a key you do not know that there is none with null in place of the options.
`{ missing: 'access-revoked' }` says that the document is there, but not for this person any more. When `load` throws anything else, `open`
rejects, while `show` of a bound page gives null and its state is `failed`. A file that cannot be read is an error too, never an empty document.

`version` is any string that changes with the file, never an empty one: an ETag, a revision, a hash. It comes back to `save` as `baseVersion`, and the store
answers `{ status: 'conflict' }` when it holds another one by then. What the source itself sent is no conflict: where only an
answer got lost, it goes on from there. `getVersion` answers the version alone, so that looking for a newer one costs little.

A save that failed is tried again by itself with `saveMode: 'auto'`. `error` in an answer is for logs, and `notice` is what the
person reads.

`saveAs` lets the person save a copy: of their own version in a conflict, and of a document whose stored file is gone or
cannot be saved over. Without it, a conflict offers to give the person's version up instead.

## Drafts

With `storage`, what is not saved is kept on the device within a second, words still being typed included, and so are suggestions that
nobody has answered. The draft is found by the key, and all sources with the same `storage` share its keys. So a key names one
document of one person: `${userId}/${id}` where people sign in, and `template/${id}` where an app has a second `createJinshuSources`.
A draft that turns out to be of another document is never put into this one; it waits beside it, for the person to save elsewhere or discard.

After a crash the draft is shown when the document is opened, and the page asks whether it stays. Until the person answers or
writes on, nothing saves it. What cannot be put in its place is kept too, and asked about: a draft that breaks the document's
rules, or words typed where somebody else changed the text. To ask in the app's own words, take a kind of
question off the editor with `appAsks`. `state.waiting` has all that waits, and each kind is answered by the method of its name:

```ts
// pages/shared/index.ts
import { definePage, type } from '@lingxia/logic';
import { type ConflictAnswer, emptyJinshuPageState } from '@liulidesign/jinshu/source';
import { documents } from '../../logic/documents';

/** The conflict as the page shows it: the answer names it, so that it settles no later one. */
export type Asked = { readonly key: string; readonly id: string; readonly canCopy: boolean };

export default definePage({
  params: type<{ key: string }>(),
  data: { doc: emptyJinshuPageState(), asked: null as Asked | null },
  setup(page) {
    const shown = documents.bind(page, (data, doc, state) => {
      const conflict = state?.waiting.find(({ kind }) => kind === 'conflict');
      data.doc = doc;
      data.asked = conflict && state ? { key: doc.key, id: conflict.id, canCopy: state.hasSaveAs } : null;
    });
    return {
      onLoad: async ({ key }) => void (await shown.show(key)),
      actions: {
        syncDoc: documents.serve,
        async settle({ key, id, choice }: { key: string; id: string; choice: ConflictAnswer }) {
          const result = await documents.peek(key)?.answerConflict(id, choice);
          return result?.status === 'failed' ? result.error : null; // the question still stands
        },
      },
    };
  },
});
```

```tsx
// pages/shared/index.tsx
import { useView } from '@lingxia/view';
import { Button } from '@liulidesign/core/Button';
import { JinshuEditor } from '@liulidesign/jinshu/JinshuEditor';
import type page from './index';

export function render() {
  const { data: { doc, asked }, actions } = useView<typeof page>();
  return (
    <page>
      {asked && (
        <view className="flex-row items-center gap-2 p-3">
          <text className="grow text-body">This document was changed on another device</text>
          <Button label="Keep mine" onClick={() => actions.settle({ ...asked, choice: 'mine' })} />
          <Button label="Take theirs" variant="ghost" onClick={() => actions.settle({ ...asked, choice: 'theirs' })} />
          {asked.canCopy && <Button label="Save mine as a copy" variant="ghost" onClick={() => actions.settle({ ...asked, choice: 'copy' })} />}
        </view>
      )}
      {doc.key !== '' && <JinshuEditor appAsks={['conflict']} channel={actions.syncDoc} docKey={doc.key} scrollable className="grow basis-0 min-h-0" />}
    </page>
  );
}
```

The save mark of the editor still says that something waits, but nobody else asks: a kind you take over is yours to ask on every page.
`write` runs again after each answer, so what the page shows is what waits now. An answer that is `refused` or `failed` changed nothing.
While offline, `mine` in a conflict is such an answer, and the person's own version stays in the document and on the device.

## A document the page holds

Without a source, a page loads and saves a document through its own actions. `doc` takes what `useRead` has, null while
loading:

```ts
// pages/held/index.ts
import { definePage, lx } from '@lingxia/logic';
import { createDocument, type JinshuDocument } from '@liulidesign/jinshu/schema';

export default definePage({
  actions: {
    loadText: async (): Promise<JinshuDocument> => ((await lx.storage.get('held')) as JinshuDocument | undefined) ?? createDocument({ blocks: [] }),
    saveText: async (doc: JinshuDocument): Promise<void> => lx.storage.set('held', JSON.parse(JSON.stringify(doc))),
  },
});
```

```tsx
// pages/held/index.tsx
import { useLocal, useRead, useView } from '@lingxia/view';
import { JinshuEditor, type JinshuSaveStatus } from '@liulidesign/jinshu/JinshuEditor';
import type { JinshuDocument } from '@liulidesign/jinshu/schema';
import type page from './index';

export function render() {
  const { actions } = useView<typeof page>();
  const stored = useRead(actions.loadText);
  const draft = useLocal<JinshuDocument | null>(null);
  const saveStatus = useLocal<JinshuSaveStatus>('saved');
  const doc = draft.value ?? stored.value;
  const save = async () => {
    if (!doc) return;
    saveStatus.set('saving');
    try {
      await actions.saveText(doc);
      if (saveStatus.value === 'saving') saveStatus.set('saved'); // an edit made meanwhile is not saved yet
    } catch (error) {
      saveStatus.set('failed');
      throw error;
    }
  };
  const edit = (next: JinshuDocument) => {
    draft.set(next);
    saveStatus.set('dirty');
  };
  return (
    <page>
      <JinshuEditor doc={doc} onChange={edit} saveStatus={saveStatus.value} saveAction={save} />
    </page>
  );
}
```

A page action takes 64 KB, which such a document has to fit in. Agents, review, conflicts and drafts kept on the device need a source.
