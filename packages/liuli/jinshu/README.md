# @liulidesign/jinshu

Jinshu (锦书) is a block document that people and AI agents edit together: a JSON format with stable ids,
a Logic-side source that owns the draft, saving, history and review, and GPU page components that read,
edit and compare it. It follows `@liulidesign/core` in every convention: one import path per component,
a recipe beside each, colors from the app's theme roles, words from a catalogue the app can override.

Scope: one person and their agents edit a draft held in one Logic process. Another device or person
saving the same document meets a version conflict at save, resolved as mine, theirs or a copy; there is
no real-time co-editing. Text is edited as shorthand (`**bold**`, `[text](#id)`) drawn styled while
typing, because View text input is plain text: there is no rich-text field to type into.

Status: preview. The schema and source are unit-tested in Node; each component has a reference page in
`docs/`, and `jinshu-showcase` in the repository's examples is a document app built on it.

## What it needs

- A GPU View lxapp with `@lingxia/view` and `@liulidesign/core`.
- The document lives in Logic. Pages only render it and send edits back over a channel, so several pages
  can show one document and stay in step.

## Use

In Logic, keep one source per document key; pages bind to it and serve it to their components:

```ts
import { definePage, lx } from '@lingxia/logic';
import { createJinshuSources, emptyJinshuPageState } from '@liulidesign/jinshu/source';

// One source per key for as long as Logic runs; pages and agent tools share it. Opening one restores
// an unsaved draft, else calls `load`. `null` for a key the app does not know.
export const documents = createJinshuSources(key => ({
  load: () => api.load(key),                                     // { doc, version }
  save: ({ doc, text, baseVersion }) => api.save(key, doc, baseVersion),  // { status: 'saved', version }, or 'conflict' / 'failed'
  storage: lx.storage,                                           // unsaved drafts survive a crash
}));

export default definePage({
  data: { doc: emptyJinshuPageState() },
  setup(page) {
    // Keeps `data.doc` (title, saveStatus, waiting, canUndo…) current while the page shows the document;
    // hiding or leaving the page saves an auto-saving draft.
    const shown = documents.bind(page, (d, doc) => void (d.doc = doc));
    return {
      onLoad: query => void shown.show(query.doc),
      actions: { syncDoc: documents.serve },                     // an unknown key closes with E_NOT_FOUND
    };
  },
});
```

In the page, give the channel to a reader or an editor:

```tsx
import { JinshuEditor } from '@liulidesign/jinshu/JinshuEditor';

export function render({ actions }) {
  return (
    <page>
      <JinshuEditor channel={actions.syncDoc} docKey="lesson-42" />
    </page>
  );
}
```

The editor hears where saving stands over the channel, so its Save button, saved mark and leave guard
need no props; `data.doc` is for the page's own chrome. `JinshuView` reads the same channel, or takes a
`doc` directly when nothing edits it. Give the sources a `progress` store (`{ load(key), save(key,
progress) }`) and a reader on the channel resumes where the person stopped and reports what was read,
with no page wiring.

<!-- components:start -->
3 components, each at its own import path, and all of their exports from `@liulidesign/jinshu`:

| Import | Exports | What it is |
| --- | --- | --- |
| `@liulidesign/jinshu/JinshuView` | JinshuProvider, useJinshuNav, extractOutline, JinshuView | A Jinshu document, read: text, media, tables and the app's own blocks, with resume and reading observations |
| `@liulidesign/jinshu/JinshuEditor` | JinshuEditor | A Jinshu document, edited block by block, with history, saving, and a review of what an agent changed or asks |
| `@liulidesign/jinshu/JinshuDiff` | JinshuDiff | What changed between two versions of a Jinshu document, block by block, with words struck and inserted |
<!-- components:end -->

| Import | What it is |
| --- | --- |
| `@liulidesign/jinshu/schema` | The format: types, builders (`paragraph`, `heading`, `table`…), `checkDocument`, `applyOps`, markup, diff, `defineBlock` |
| `@liulidesign/jinshu/source` | Logic side: `createJinshuSources`, `createJinshuTools` |

These two have only their own paths, not the root: `source` runs in Logic, never in a page, and
`schema`'s builders (`list`, `table`, `image`…) read as components beside them.

The reference for each component is in `docs/<Name>.md` and the format in `docs/format.md`, both
generated, with `catalog.json` holding the components for agents. `docs/design.md` explains the rules
behind them.

## The format

A document is a list of typed blocks: paragraph, heading, quote, callout, details, list, code, math,
table, columns, divider, image, video, audio, file, and custom `x-<scope>-<name>` blocks. Text is a
list of flat runs whose marks are keys (`{ text, bold: true, link }`), never a nested tree.

- Every block, list item, table row, column and inline atom has an id, so an edit, a link, a comment or
  a reading position points at content that moves without breaking.
- Agents see the document as Jinshu Markup, an XML subset that reads like the document itself, ids
  included, and converts to and from the JSON without loss.
- A key the format does not list is an error, and so is a document from a newer format version.
- `loadDocument` reads a stored document: it normalizes it and gives a bad or repeated id a new one, the
  same on every load. There is no migration step: custom blocks and atoms carry no upgrade hook.

`docs/format.md` lists every field, its type, default and allowed values.

## Markdown or JSON

`format` picks the file a document is stored as. `json` (the default) holds every block and mark;
`markdown` holds what ordinary Markdown can say, for files people also open elsewhere.

```ts
createJinshuSources(key => ({
  format: 'markdown',
  defaultText: '# Notes\n\nFirst line.\n',
  load: () => api.load(key),                                  // { text, version } or { doc, version }
  save: ({ text, baseVersion }) => api.save(key, text, baseVersion),
}));
```

- `save` receives the file text (`text`) beside the document; `source.file()` returns the same
  text without saving. A Markdown file keeps the bytes of every block that did not change.
- In a Markdown document, edits outside the profile are refused with `FORMAT`, and the editor offers
  only what fits. The profile is the Markdown section of `docs/format.md`.
- Markdown has no ids: they are derived on each read, kept for blocks that did not change. An id of
  a block whose text changed outside Jinshu is new, so a link, comment or reading position on it is lost.

## Command line

The package ships a `jinshu` command for scripts and CI, running the same schema code. The format
follows the extension: `.md` Markdown, `.json` Jinshu JSON, `.xml` Jinshu Markup.

```sh
npx @liulidesign/jinshu check lesson.md           # problems with code and id; exit 1 on an error
npx @liulidesign/jinshu check doc.json --profile markdown   # also what Markdown cannot hold
npx @liulidesign/jinshu outline lesson.md
npx @liulidesign/jinshu diff old.json new.json    # block by block, words included; exit 1 when they differ
npx @liulidesign/jinshu apply lesson.md ops.json --write    # one atomic batch; `-` reads ops from stdin
```

`apply` takes a JSON array of ops (or `{ "ops": [...] }`), prints the result in the file's format, or
writes it with `--write` or `-o <file>` (another extension converts). A batch with any failing op
changes nothing and exits 1; a Markdown file keeps the bytes of every block the ops did not touch.
Every command takes `--json`; exit code 2 is a usage or I/O error. It needs Node 22.15 or later and no
build step: the command loads the TypeScript source as it ships.

## Edits, history and review

Every change is an operation batch (`insert`, `replace`, `edit`, `update`, `move`, `delete`, table row
and column ops, text and mark ops), applied atomically and recorded with its origin: a person, an agent,
or the app. A batch that fails validation changes nothing and returns its problems.

- **Who acts**: the source's own methods act as the person (`undo`, `redo`, `review`, `save`);
  `source.agent(origin)` is a handle an agent acts through (`read`, `apply`, `stream`, `undo`,
  `requestSave`), so its edits carry its origin and its undo reaches only its own.
- **Undo** goes by batch and by origin, so a person can undo an agent's change without losing their own.
- **Suggestions**: an agent edit in `suggest` mode waits for review in place, accepted or rejected
  one at a time or all at once. An agent edit to the block a person is editing becomes a suggestion
  on its own, as do rewrites and edits that delete more than 30% of the document.
- **Saving**: `saveMode` is `manual` or `auto`; `agentSave` decides whether an agent may save
  (`allow`), must ask (`confirm`), or may not (`deny`). A version conflict is resolved as mine, theirs
  or a copy.
- **Streaming**: `source.agent(origin).stream()` writes blocks as an agent produces them; aborting keeps
  what arrived as a suggestion.

## Agents

`createJinshuTools({ documents })` returns five agent tools with fixed names and parameters, the
same in every app: `jinshu_list`, `jinshu_read`, `jinshu_edit`, `jinshu_undo`, `jinshu_save`. Jinshu
provides the capability; the host app connects it to whatever runs its agent. Each is a `JinshuTool`
(name, summary, description, input schema, effect, `run`): the host offers them to the model, asks the
person first when `effect` says so, and runs a call with the caller's identity from its own session:

```ts
export const tools = createJinshuTools({
  documents,                                                    // the sources pages use
  list: query => api.search(query),                             // [{ key, title }]
  pageOf: key => `pages/lesson?id=${key}`,                      // optional: where a person opens it
  registry,                                                     // optional: your custom blocks
});

// In the host's agent integration, for a call the model made:
const tool = tools.find(t => t.name === name);
const result = await tool.run(args, { caller, conversation, agent, approved, language, signal });
```

`jinshu_read` returns markup with ids, optionally just the outline, a range, a search, or what changed
since a revision; `jinshu_edit` needs the revision it read (`base`) and returns problems instead of
throwing.

## Images, video, audio and files

The app decides where media comes from: a course library, the photo picker, a recorder, a cloud drive.
Without a `media` adapter the editor offers no media entries.

```ts
createJinshuSources(key => ({
  load: () => api.load(key),
  media: {
    async pick({ kind }) {
      const res = await lx.pick.media({ kinds: [kind], limit: 1 });
      return res.status === 'ok' ? { file: res.files[0] } : null;     // or { src, width, height } from your library
    },
    async upload(file, onProgress) {                                   // optional; without it the local path is kept
      return api.upload(file.path, onProgress);                        // { src, width, height, … }
    },
  },
}));
```

The block shows the local file at once and the upload's progress, then switches to the uploaded `src`.

## Custom blocks

```ts
import { createRegistry, defineBlock } from '@liulidesign/jinshu/schema';

const quiz = defineBlock<{ question: string; options: string[]; answerIndex: number }>({
  type: 'x-school-quiz',
  version: 1,
  attributesSchema: { type: 'object', required: ['question', 'options', 'answerIndex'], properties: { /* … */ } },
  content: 'none',
  aiDescription: 'A single-choice question with one correct answer.',
  fallbackText: attributes => attributes.question,
});

createJinshuSources(key => ({ load: () => api.load(key), registry: createRegistry({ blocks: [quiz] }) }));
```

Render it with `customBlocks={{ 'x-school-quiz': QuizView }}` on `JinshuView` and `JinshuEditor`. The
agent tools describe it to the model from `aiDescription` and its schema. A reader without the renderer
shows `fallbackText`.

## Conventions, beyond core's

- The document is data: the app formats nothing into it, and nothing in it depends on the platform.
- Every edit has an origin; agents never write around the source.
- The reader keeps a person's place: a block that did not change keeps its playback position, open
  state and scroll offset when an update arrives.
