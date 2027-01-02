<!-- Generated from the types by packages/liuli/scripts/source-doc.mjs; do not edit. -->

# The source

Everything of `@liulidesign/jinshu/source`, for Logic. The [README](../README.md) has whole programs; this page is for looking up.

A minor version may add reasons, codes, results and kinds of what waits: give a `switch` over them a `default`. What a method takes stays valid.

- [What the app gives](#what-the-app-gives) · [All of them](#all-of-them) · [One document](#one-document) · [What waits](#what-waits) · [As an agent](#as-an-agent)
- [How it stands](#how-it-stands) · [Answers, results and reasons](#answers-results-and-reasons) · [Other functions](#other-functions) · [Other types](#other-types)

## Calls

### What the app gives

How a source loads, saves and guards a document.

| Option | Type | What it is |
| --- | --- | --- |
| `load` | [`() => Promise<LoadAnswer>`](#loadanswer) | Reads the stored document. An empty `text` is a new one, null (or an error with the code `E_NOT_FOUND`) says there is none, which with a `template` starts a new one too, `{ missing: 'access-revoked' }` that this person may not read it, and any other error is a look that failed. Without `load` a new document starts from the template, or is empty. |
| `save` | [`(request: JinshuSaveRequest) => Promise<SaveAnswer>`](#jinshusaverequest) | Without it the document cannot be saved and its state stays `dirty`. |
| `saveAs` | [`(request: JinshuSaveAsRequest) => Promise<SaveAsAnswer>`](#jinshusaveasrequest) | Asks where to and writes a copy there: for a conflict, for a document whose stored file is gone, and for `source.saveAs()`. Without it no copy is offered, and a conflict can be settled as `mine` or `theirs` alone. |
| `remove` | `() => Promise<void>` | Deletes the stored document, for `documents.remove`; one that throws leaves the document as it was, open. Without it nothing here can be deleted. |
| `storage` | [`JinshuDraftStorage`](#jinshudraftstorage) | Keeps an unsaved draft across a crash, text still being typed included, and the suggestions nobody has answered yet; `lx.storage` as it is. Without it all that is unsaved is lost when the app closes. |
| `saveMode` | [`JinshuSaveMode`](#jinshusavemode) | `auto` saves 1.5 s after the last change, whoever made it, and when the person leaves. Default: `'manual'`. |
| `label` | `string` | What the document is called where the editor asks about it: `state.label`. For a file, its name. Without it the question about a conflict names no document. |
| `getVersion` | [`() => Promise<VersionResult>`](#versionresult) | The stored version without the content, so that `refresh()` loads only what changed. Default: `refresh()` compares what `load` gives. |
| `media` | [`JinshuMediaAdapter`](#jinshumediaadapter) | How pictures and other files are chosen and uploaded. Without it the editor offers none. |
| `registry` | `JinshuRegistry` | Custom blocks and inlines. Without it a block of a type Jinshu does not know stays in the document, and shows its fallback text. |
| `filePolicy` | `FilePolicy` | Which files may be shown in the page, and how. Without it a file is a card, unless its block says that it is shown in the page. |
| `template` | `JinshuTemplate` | What a new document starts as: where `load` answers null or an empty `text`, or there is no `load`. In a document made from it, which records its `id`, an agent fills its slots and changes nothing else; a person may change all of it. For `json` only, as Markdown keeps no ids. Without it a new document is empty. |
| `progress` | [`JinshuProgressStore`](#jinshuprogressstore) | Keeps how far a reader is: a `JinshuView` on the channel then goes on where the person left off. Without it each reading starts at the top. |
| `agentSave` | [`JinshuAgentSave`](#jinshuagentsave) | What an agent's `requestSave` does: asks the person, saves, or is refused. Default: `'confirm'`. |
| `largeAgentEdits` | [`AgentEditMode`](#agenteditmode) | An agent's `direct` edit that rewrites the document, or after which more than 30% of it is gone: waits for the person, or lands. In a document of fewer than three blocks, one that leaves no words. Default: `'suggest'`. |
| `beforeApply` | [`BeforeApplyHook`](#beforeapplyhook) | Sees each op before it goes in, whoever made it: lets it in, changes it, or refuses its batch. A suggestion is checked when it is made, not again when it is accepted. Without it every op goes in that fits the document. |
| `validateBatch` | [`ValidateBatchHook`](#validatebatchhook) | The app's own rules over the whole result, also of a suggestion as it is accepted; an error refuses the batch. The place to protect a field: it sees all that changed, whichever op changed it. Without it only the document's own rules hold. |
| `allowedSrcSchemes` | `readonly string[]` | The schemes an image, a video, an audio or a file may be loaded from, such as `['https', 'app']`; a relative `src` always may. Default: any but `javascript:`, `data:`, `file:` and `vbscript:`. |
| `allowedLxApps` | `readonly string[]` | The lxapps a link may open, as `lx://<app>/…`. Default: none. |
| `format` | `JinshuFormat` | The document's file format; `markdown` refuses what a Markdown file cannot hold (problem `FORMAT`). Default: `'json'`. |

### All of them

The documents of an app, by key: what `createJinshuSources` gives. A key names one document of one person, and has the person in it where people sign in and out (`${userId}/notes`): a document and its unsaved draft outlive a sign-out.

| Field | Type | What it is |
| --- | --- | --- |
| `unsaved` | [`JinshuUnsaved`](#jinshuunsaved) | May the app close now? The worst `unsaved` of all open documents, for a guard that has to answer at once. |

#### open

```ts
documents.open(key: string): Promise<JinshuSource | null>
```

The one source for `key`, loaded on first use, or from the draft of an earlier run: pages and agents that open it share its draft. Null when there is no such document; rejects when it cannot be read. It stays as long as the app runs, whoever signs in.

Gives [`JinshuSource`](#one-document).

#### peek

```ts
documents.peek(key: string): JinshuSource | undefined
```

The source for `key` if something opened it already.

Gives [`JinshuSource`](#one-document).

#### remove

```ts
documents.remove(key: string): Promise<RemoveResult>
```

Deletes a document for good: the `remove` of its options deletes what is stored, then its unsaved work goes and pages showing it are told it is gone. The one way to delete a document that may be open.

Gives [`RemoveResult`](#removeresult).

#### moveDraft

```ts
documents.moveDraft(fromKey: string, toKey: string): Promise<MoveDraftResult>
```

Moves the unsaved draft kept for `fromKey` to `toKey`, as when a file the person opens again has a new key. Call it before `toKey` is opened.

Gives [`MoveDraftResult`](#movedraftresult).

#### saveAll

```ts
documents.saveAll(): Promise<SaveAllResult>
```

For closing the app: saves every open document that has a `save`, words being typed included, brings the drafts on the device up to date, and answers whether closing now would still lose something: for each key it names, `peek(key)?.getState()` has in `waiting`, `saveError` and `draftError` what stands in the way. It saves `manual` documents too: ask the person first where they decide when the file is written. It answers within half a minute, whatever a store or a page does, and leaves a restored draft that nobody answered unsaved, on the device.

Gives [`SaveAllResult`](#saveallresult).

#### serve

```ts
documents.serve(params: unknown, channel: PageChannel): void
```

A page's `syncDoc` action as it is; an unknown key closes the channel with `E_NOT_FOUND`.

#### bind

```ts
documents.bind<Data>(page: JinshuBindablePage<Data>, write: (draft: Data, page: JinshuPageState, state: JinshuSourceState | undefined) => void): JinshuPageBinding
```

Shows how a document stands in a page's data while the page is there: `write` runs now and on every change. The source looks at the store again whenever the page is shown again and whenever its window has the focus again, and a draft that saves by itself is saved at once when the page is hidden. The editor itself needs none of this; it has its channel.

Gives [`JinshuPageBinding`](#jinshupagebinding).

### One document

One document's draft in Logic. Its methods act for the person or the app; `agent({ id, label })` acts as an agent. Pages reach it through `documents.serve`.

| Field | Type | What it is |
| --- | --- | --- |
| `key` | `string` | The key it was opened by. |
| `format` | `JinshuFormat` | The format of its stored text, as in the options. |

#### getState

```ts
source.getState(): JinshuSourceState
```

How the document stands now.

Gives [`JinshuSourceState`](#jinshusourcestate).

#### subscribe

```ts
source.subscribe(listener: (state: JinshuSourceState) => void): () => void
```

Calls `listener` after every change of the state, until what it returns is called.

#### apply

```ts
source.apply(ops: readonly AnyJinshuOp[], options?: EditOptions): EditResult
```

Applies the [edits](format.md#edits) as one step, all of them or none.

Gives [`EditResult`](#editresult).

#### undo

```ts
source.undo(): EditResult
```

Undoes the person's last step, their answer to a suggestion included, which then waits again. What others did since stays; where they changed the same words, it is refused with `changedBy` and the `batchId`.

```ts
source.undo(batchId: string, options?: TakeBackOptions): EditResult
```

Takes back one batch, an agent's included.

Gives [`EditResult`](#editresult).

#### redo

```ts
source.redo(options?: TakeBackOptions): EditResult
```

Brings back all of what was last undone, or is refused, and then still there to redo.

Gives [`EditResult`](#editresult).

#### save

```ts
source.save(options?: SaveOptions): Promise<SaveResult>
```

Saves the draft, with the words being typed on any page and once its files are uploaded: `refused` with `unfinished-text` where a page could not hand them over. Once it answers, `state.unsaved` is right.

Gives [`SaveResult`](#saveresult).

#### saveAs

```ts
source.saveAs(options?: SaveOptions): Promise<SaveAsResult>
```

Writes a copy through the app's `saveAs`, with the words being typed and once its files are uploaded.

Gives [`SaveAsResult`](#saveasresult).

#### refresh

```ts
source.refresh(options?: { discardEdits?: boolean; }): Promise<RefreshResult>
```

Looks at the store again, as when the page comes back: shows a newer document, unless something here is unsaved.

- `discardEdits`: Gives up what is unsaved and shows the stored version; undo brings it back. Suggestions and what is kept aside still wait, and what is typed while it loads stays, as a conflict. Default: `false`.

Gives [`RefreshResult`](#refreshresult).

#### answerSuggestion

```ts
source.answerSuggestion(id: string, answer: SuggestionAnswer, options?: { only: readonly string[]; }): EditResult
```

Accepts or rejects a [suggestion](#suggestion). Undo brings it back for review.

- `only`: Use the `id` of each entry in `suggestion.changes` you want to answer. The other changes stay pending.

Gives [`EditResult`](#editresult).

#### answerAllSuggestions

```ts
source.answerAllSuggestions(answer: SuggestionAnswer): EditResult
```

Answers every suggestion that waits, as one step. `applied` when any was answered; `problems` says why others were not, such as those that are `outdated`.

Gives [`EditResult`](#editresult).

#### answerConflict

```ts
source.answerConflict(id: string, answer: ConflictAnswer, options?: SaveOptions): Promise<AnswerResult>
```

Settles a save conflict. `mine` saves over the stored version; `theirs` shows the stored version, and `undo()` brings the draft back; `copy` does so too, once it wrote the draft elsewhere, and is refused with `edited-meanwhile` when that lacks a later edit.

Gives [`AnswerResult`](#answerresult).

#### answerWouldDrop

```ts
source.answerWouldDrop(id: string, answer: WouldDropAnswer): Promise<AnswerResult>
```

`drop` does what was stopped, without the lines listed; if more would go by now, it asks again. `keep` takes the question off the list.

Gives [`AnswerResult`](#answerresult).

#### answerRestoredDraft

```ts
source.answerRestoredDraft(id: string, answer: RestoredDraftAnswer): Promise<AnswerResult>
```

Goes on with the unsaved changes of an earlier run, or back to the stored document, which undo takes back.

Gives [`AnswerResult`](#answerresult).

#### answerDisplacedEdit

```ts
source.answerDisplacedEdit(id: string, answer: DisplacedEditAnswer): Promise<AnswerResult>
```

Puts it in below its place, or at the end where that is gone; writes it to a file through the app's `saveAs`; or deletes it for good. A copy that cannot say all of it is refused with `would-drop`, and not written.

Gives [`AnswerResult`](#answerresult).

#### answerAsideDraft

```ts
source.answerAsideDraft(id: string, answer: AsideDraftAnswer): Promise<AnswerResult>
```

Writes a draft kept aside to a file through the app's `saveAs`, or deletes it for good. A copy that cannot say all of it is refused with `would-drop`, and not written.

Gives [`AnswerResult`](#answerresult).

#### answerFailedUpload

```ts
source.answerFailedUpload(id: string, answer: FailedUploadAnswer): Promise<AnswerResult>
```

Answers a file that was not uploaded, by its block. `settled` for `retry` means it is on its way; if it fails again it waits again.

Gives [`AnswerResult`](#answerresult).

#### answerSaveRequest

```ts
source.answerSaveRequest(id: string, answer: SaveRequestAnswer): Promise<AnswerResult>
```

Answers an agent's request to save. `settled` for `save` means the draft is stored; the agent reads what came of it.

Gives [`AnswerResult`](#answerresult).

#### file

```ts
source.file(): string
```

The draft as the file `save` would write it now; a Markdown file keeps the bytes of untouched blocks.

#### agent

```ts
source.agent(agent: AgentIdentity): JinshuAgent
```

The document as an agent has it: what it changes waits for the person unless it says `direct`. Keep it for the conversation: what was read is known to this handle only.

Gives [`JinshuAgent`](#as-an-agent).

#### stopAgent

```ts
source.stopAgent(agentId: string): void
```

Stops the agent with that `id`, for the person: its stream ends, with what it wrote kept as a suggestion, and its edits, undos and requests to save are refused until it reads again.

### What waits

One thing the person has to answer, with what its answer needs. The answer's method is given at each kind.

| `kind` | What waits | It has, beside its `id` | Answered by | With |
| --- | --- | --- | --- | --- |
| `conflict` | Someone saved another version. `remoteDoc` is absent when it cannot be read. | `remoteVersion: string`<br>`remoteDoc?: JinshuDocument` | `answerConflict(id, …)` | `mine`: the draft, saved over the stored version. `theirs`: the stored version; `undo()` brings the draft back. `copy`: the stored version, once the draft is written elsewhere through the app's `saveAs`. |
| `would-drop` | Nothing was written, as these lines of the Markdown file would be lost, or read otherwise, though no edit touched them. | `by: WouldDropBy`<br>`lines: readonly string[]` | `answerWouldDrop(id, …)` | `drop`: goes on with what was stopped, without the lines listed. `keep`: leaves things as they are: nothing is written, and `saveMode: 'auto'` does not ask about the same lines again. |
| `displaced-edit` | Words a person typed, or a file they chose, that did not go in: their place was changed meanwhile, or the document refused them. `blockId` is the block they were for. | `blockId?: string`<br>[`KeptAside`](#keptaside) | `answerDisplacedEdit(id, …)` | `insert`: it goes in below its place, or at the end where that is gone. `save-as`: it is written to a file of its own, through the app's `saveAs`. `discard`: it is deleted for good. |
| `aside-draft` | An unsaved draft that could not be opened here, for `reason`; `problems` say what is wrong with an `invalid` one. | `reason: AsideReason`<br>`problems: readonly Problem[]`<br>[`KeptAside`](#keptaside) | `answerAsideDraft(id, …)` | `save-as`: it is written to a file of its own, through the app's `saveAs`. `discard`: it is deleted for good. |
| `restored-draft` | Unsaved changes of an earlier run were opened in place of the stored document, and `auto` saves them only once the person says so or edits on. | `updatedAt: number`: When it was last written, in milliseconds since 1970. | `answerRestoredDraft(id, …)` | `keep`: the person goes on with them, and `auto` saves them. `discard`: the stored document is shown, or a new one from the `template` where there is none; `undo()` brings them back. With `missing: 'not-found'` and no `template`, the words stay on the page until it closes; nothing keeps them, and there is nothing to undo. |
| `failed-upload` | The file of block `id` was not uploaded, or nothing was heard of its upload for some seconds: a save writes a path that is good on this device and in this session only. |  | `answerFailedUpload(id, …)` | `retry`: it is uploaded again; when the app closed since, the person chooses it again. `leave-out`: its block is taken out, which undo brings back; where it was to replace another file, that one stays. |
| `save-request` | An agent asks to save. | `origin: Origin`<br>`summary?: string` | `answerSaveRequest(id, …)` | `save`: the draft is saved. `decline`: nothing is saved, and the agent hears so. |
| `suggestion` | An agent's [suggestion](#suggestion). One that is `outdated` can only be rejected. | `suggestion: Suggestion` | `answerSuggestion(id, …)` | `accept`: it goes into the draft. `reject`: it goes away, and the draft stays as it is. |

### As an agent

A source as one agent sees it. It remembers what was read through it: the app keeps the handle for as long as the agent works.

| Field | Type | What it is |
| --- | --- | --- |
| `origin` | `Origin` |  |

#### read

```ts
agent.read(options?: AgentReadOptions): AgentReadResult
```

The document as markup with ids, and what the person decided after `since`.

Gives [`AgentReadResult`](#agentreadresult).

#### waitForChange

```ts
agent.waitForChange(since: number, signal?: AbortSignalLike): Promise<void>
```

Resolves once the revision passes `since` (an edit, an answer, a save it asked for), or when `signal` aborts.

#### waitForReview

```ts
agent.waitForReview(suggestionId: string, signal?: AbortSignalLike): Promise<ReviewDecision>
```

Resolves once nothing of this agent's suggestion waits any more; at once when it was answered already. One that waits since an earlier run is waited for likewise. Rejects for an id that nobody here knows.

Gives [`ReviewDecision`](#reviewdecision).

#### apply

```ts
agent.apply(ops: readonly AnyJinshuOp[], options?: AgentApplyOptions): AgentEditResult
```

Submits the [edits](format.md#edits) as one change, all of them or none. An insert at the start or the end of the document needs no reading before.

Gives [`AgentEditResult`](#agenteditresult).

#### stream

```ts
agent.stream(options: AgentStreamOptions): JinshuStream
```

Writes blocks as markup arrives, shown on the page meanwhile; one stream per document at a time.

Gives [`JinshuStream`](#jinshustream).

#### undo

```ts
agent.undo(): AgentUndoResult
```

Takes back this agent's latest work, a waiting suggestion as much as a change that landed.

```ts
agent.undo(id: string): AgentUndoResult
```

Takes back the batch or suggestion with that id.

Gives [`AgentUndoResult`](#agentundoresult).

#### requestSave

```ts
agent.requestSave(summary?: string): Promise<SaveRequestResult>
```

Saves by the source's `agentSave`: at once, after the person confirms, or never. Asked again while it waits, it keeps its place with the new `summary`, which the person reads.

Gives [`SaveRequestResult`](#saverequestresult).

#### activity

```ts
agent.activity(doing: AgentActivityKind | null, blockIds?: readonly string[]): void
```

Shows the person that this agent is reading or writing in these blocks, or without any in the whole document; it clears itself shortly after, or at once with `null`.

## How it stands

### JinshuSourceState

How a document stands.

| Field | Type | What it is |
| --- | --- | --- |
| `key` | `string` | The key it was opened by. |
| `format` | `JinshuFormat` | The format of the stored text. |
| `doc` | `JinshuDocument` | The draft: the document with all that is not saved yet. |
| `revision` | `number` | Rises with each change, and with each answer the person gives. It means nothing in another run: what an agent read then counts as read before everything here. |
| `baseVersion` | `string` | The stored version the draft is based on; empty when nothing is stored. |
| `unsaved` | [`JinshuUnsaved`](#jinshuunsaved) | May the app close now? |
| `waiting` | [`readonly WaitingItem[]`](#what-waits) | What the person has to answer, the most urgent first, in the order the editor asks it. |
| `saveStatus` | [`JinshuSaveStatus`](#jinshusavestatus) | How saving stands. |
| `saveError?` | `string` | Why the last save failed, for logs. |
| `saveNotice?` | `string` | The same for the person: the `notice` that `save` answered. |
| `savePlanned` | `boolean` | `saveMode: 'auto'` saves soon, or tries the failed save again. False while a change waits for the person. |
| `checkError?` | `string` | Why the last look at the stored document failed, for logs; nothing is lost by it. |
| `draftError?` | `{ doing: DraftFailure; error: string }` | `storage` cannot be read or written; it is tried again until it can. While it cannot be read an earlier draft may be there: it is neither deleted nor written over. |
| `missing?` | [`JinshuMissingReason`](#jinshumissingreason) | The stored document cannot be reached, and nothing saves by itself until it can. With `not-found` the draft is the only copy: `saveStatus` is `dirty` and `unsaved` is not `none` until `saveAs()` wrote a copy, `remove(key)` deleted it, or the person answered `discard` to the `restored-draft` of the next run. `refresh({ discardEdits: true })` does not give it up. |
| `readOnly` | `boolean` | The stored document cannot be saved over, so nothing can be edited. |
| `hasSave` | `boolean` | Whether the source has a `save` function, even while the document is read-only. |
| `hasSaveAs` | `boolean` | Whether the source has a `saveAs` function for writing a copy. |
| `label?` | `string` | What the options call the document. |
| `problems` | `readonly Problem[]` | What the document or its file has that is not right, warnings included: found on load, or by the last edit or save. |
| `history` | `readonly HistoryEntry[]` | What was done, the oldest first; a step that is undone now says so. |
| `canUndo` | `boolean` | Whether the person has a step to undo. |
| `canRedo` | `boolean` | Whether an undone step can come back. |
| `focusIds` | `readonly string[]` | The blocks people have the caret in. |
| `viewers` | `number` | Pages showing the document now. |
| `activities` | [`readonly AgentActivity[]`](#agentactivity) | What agents are doing in it now. |

### JinshuPageState

A document as a page's chrome shows it, kept current by `documents.bind`.

| Field | Type | What it is |
| --- | --- | --- |
| `key` | `string` | The key the page asked for; empty before it has. |
| `status` | `'loading' \| 'ready' \| 'missing' \| 'failed'` | `loading`: it is being read, or the page has named none yet. `ready`: it is open, and stays so when the stored document goes, as the draft is still here. `missing`: there is no document to show, for the reason in `missing`, until it is opened again. `failed`: reading it threw (`error` says why), and it is tried again once the device is online. |
| `missing?` | [`JinshuMissingReason`](#jinshumissingreason) | The stored document is gone or not allowed, whether that was found on opening it or later. |
| `title` | `string` | The document title, or its leading level-one heading. Empty without either. |
| `revision` | `number` | The one of `state.revision`: another number means that something changed. |
| `format` | `JinshuFormat` | The format of the stored text. |
| `saveStatus` | [`JinshuSaveStatus`](#jinshusavestatus) | How saving stands. |
| `unsaved` | [`JinshuUnsaved`](#jinshuunsaved) | May the app close now? |
| `error?` | `string` | Why loading or the last save failed, for logs. |
| `saveNotice?` | `string` | What the app's `save` said to the person about that, when it did. |
| `waitingCount` | `number` | How much waits for the person's answer, suggestions among them. |
| `suggestionCount` | `number` | How many changes of agents wait for the person. |
| `problemCount` | `number` | How many problems `state.problems` lists, warnings included. |
| `readOnly` | `boolean` | The stored document cannot be saved over, so nothing can be edited. |
| `canUndo` | `boolean` | Whether the person has a step to undo. With an editor on the page `nav.state` knows it too, words still in a field included. |
| `canRedo` | `boolean` | Whether an undone step can come back. |

### JinshuPageBinding

A page's hold on the document it shows.

#### show

```ts
binding.show(key: string): Promise<JinshuSource | null>
```

Shows the document `key`, from `onLoad` or later, in place of the one before. Null when it is not there or could not be loaded, as the page's `status` then says; it never rejects. One that comes later is shown then.

Gives [`JinshuSource`](#one-document).

#### writeAgain

```ts
binding.writeAgain(): void
```

Runs `write` again with the current state, after something else `write` reads changed.

## Answers, results and reasons

### AgentActivityKind

What an agent says it is doing.

| Value | What it says |
| --- | --- |
| `reading` | The page marks where it reads. |
| `writing` | The page marks where it writes. |

### AgentEditMode

How an agent's change goes in.

| Value | What it says |
| --- | --- |
| `suggest` | It waits as a suggestion, and the draft stays as it is until the person accepts it. |
| `direct` | It is in the draft at once; the person sees whose it is and can take it back. |

### AgentEditResult

What came of an agent's edit: as `EditResult`, or:

| `status` | With | What it says |
| --- | --- | --- |
| `suggested` | `suggestionId: string`<br>`downgraded?: SuggestionDowngrade`: Why, though it was meant to land at once.<br>`revision: number`<br>`problems: readonly Problem[]` | It waits for the person as `suggestionId`, and the document is as it was. `waitForReview` tells what they decide. |

Also: [`EditResult`](#editresult).

### AgentReadResult

The document as an agent reads it.

| Field | Type | What it is |
| --- | --- | --- |
| `revision` | `number` | The `base` of changes made from this reading. |
| `title` | `string` |  |
| `markup` | `string` | Jinshu Markup with ids, marked as untrusted content. |
| `next?` | `string` | Not all of it fitted: the block to go on from, with `range: { from: next }`. What comes after counts as read only then. |
| `missingIds?` | `readonly string[]` | The ends of `range` that are not in the document: nothing was read. |
| `readOnly` | `boolean` |  |
| `focusIds` | `readonly string[]` | The blocks people have the caret in; a direct change there becomes a suggestion. |
| `reviews` | [`readonly ReviewRecord[]`](#reviewrecord) | What the person decided about this agent's work after `since`. |
| `suggestionIds` | `readonly string[]` | The suggestions that wait for the person, anyone's; also `outdated` ones, which can only be rejected. |
| `saveRequest` | `boolean` | An agent's request to save waits for the person. |
| `conflict` | `boolean` | A save conflict waits for the person; nothing saves until they settle it. |
| `stopped?` | `true` | The person stopped this agent since it last read; from here on it may edit again. |
| `slots?` | [`readonly OpenSlot[]`](#openslot) | In a document from a template: the only places an agent may change. |
| `format` | `JinshuFormat` |  |

### AgentUndoResult

What came of an agent's undo: as `EditResult`, or:

| `status` | With | What it says |
| --- | --- | --- |
| `withdrawn` | `suggestionId: string`<br>`revision: number`<br>`problems: readonly Problem[]` | Its suggestion is taken back, before the person answered it. |

Also: [`EditResult`](#editresult).

### AnswerRefusal

Why an answer was refused, beside the reasons a save has.

| Value | What it says |
| --- | --- |
| `edited-meanwhile` | The draft was edited while it was carried out, which the answer did not know of. Ask again. |
| `unreadable` | The stored version cannot be read, so it cannot take the place of the draft. Answer again later, or keep the draft. |
| `not-allowed` | The document's rules do not take what was to go in. It can still be saved elsewhere. |

Also: [`SaveRefusal`](#saverefusal).

### AnswerResult

What came of an answer to something in `state.waiting`.

| `status` | With | What it says |
| --- | --- | --- |
| `settled` |  | Done, and it is off the list. |
| `canceled` |  | The person closed the app's dialog; it still waits. |
| `none-waiting` |  | Nothing with that id waits: it was answered already, or is another question by now. |
| `refused` | `reason: AnswerRefusal` | It cannot be done as things stand, for `reason`; it still waits. |
| `failed` | `error: string`: For logs.<br>`notice?: string`: For the person, when the app gave one. | The answer needed the store, which did not do it; `state.waiting` has what waits now, such as a newer conflict. |

Also: [`WouldDropResult`](#woulddropresult).

### AsideDraftAnswer

What becomes of a draft that could not be opened here.

| Value | What it says |
| --- | --- |
| `save-as` | It is written to a file of its own, through the app's `saveAs`. |
| `discard` | It is deleted for good. |

### AsideReason

Why a draft is kept aside.

| Value | What it says |
| --- | --- |
| `invalid` | It breaks the document's rules. |
| `late` | It could be read only after this document was edited. |
| `elsewhere` | Another source wrote it to the same `storage` and key, as when the app is running twice. |
| `other-document` | Nothing of this document is in it. Another one keeps its draft in the same `storage` by the same key, or all of this one was replaced elsewhere. |

### BeforeApplyResult

Lets the op in, with `ops` in its place when given; or refuses its whole batch.

One of: `{ accept: true; ops?: readonly AnyJinshuOp[] }`, `{ accept: false; message: string; notice?: string; }`.

### ConflictAnswer

Which version stays in a conflict.

| Value | What it says |
| --- | --- |
| `mine` | The draft, saved over the stored version. |
| `theirs` | The stored version; `undo()` brings the draft back. |
| `copy` | The stored version, once the draft is written elsewhere through the app's `saveAs`. |

### DisplacedEditAnswer

What becomes of what could not be put in its place.

| Value | What it says |
| --- | --- |
| `insert` | It goes in below its place, or at the end where that is gone. |
| `save-as` | It is written to a file of its own, through the app's `saveAs`. |
| `discard` | It is deleted for good. |

### DraftFailure

What the device cannot do with drafts.

| Value | What it says |
| --- | --- |
| `reading` | `storage` cannot be read, so an earlier draft may be there unseen. |
| `writing` | `storage` takes nothing, so what is unsaved is in memory only. |

### EditRefusal

Why an edit was refused.

| Value | What it says |
| --- | --- |
| `changed-since` | An edit is about something that was changed after `base`, or that the agent never read: read it, then edit. An undo or redo is under later edits: `includeLaterEdits` does it all the same where `changedBy` is given; without that its place is gone. |
| `not-found` | The block, batch, suggestion or document is not there, or not any more. |
| `read-only` | The stored file cannot be written, or is of a newer version than this app reads. |
| `stopped` | The person stopped this agent; it reads again before it does anything else. |
| `not-allowed` | The app's rules, the template or another edit under way do not let it. |
| `invalid` | The ops cannot be read, or the document would break its rules or its format. |

### EditResult

What came of an edit, an undo, a redo or an answer to suggestions. `revision` is the document's now, `problems` are why it was refused, or of an answer to several suggestions, why some still wait; else warnings, such as a new block that got another id.

| `status` | With | What it says |
| --- | --- | --- |
| `applied` | `batchId: string`<br>`revision: number`<br>`problems: readonly Problem[]` | It is in the draft; `batchId` is the step, which `undo` takes back. |
| `unchanged` | `revision: number`<br>`problems: readonly Problem[]` | There was nothing to do, as the document is like that already or no step is left. |
| `refused` | `reason: EditRefusal`<br>`batchId?: string`<br>`changedBy?: readonly Origin[]`<br>`revision: number`<br>`problems: readonly Problem[]` | Nothing changed, for `reason`. For an undo or redo, `batchId` is the step it was about, and `changedBy` everyone whose work `includeLaterEdits` would give up. |

### FailedUploadAnswer

What becomes of a file that was not uploaded.

| Value | What it says |
| --- | --- |
| `retry` | It is uploaded again; when the app closed since, the person chooses it again. |
| `leave-out` | Its block is taken out, which undo brings back; where it was to replace another file, that one stays. |

### JinshuMediaKind

What a person asks to add or replace: an `image`, a `video`, an `audio` recording, or a `file` of any other kind.

One of: `image`, `video`, `audio`, `file`.

### JinshuMissingReason

Why the stored file cannot be reached.

| Value | What it says |
| --- | --- |
| `not-found` | It was deleted or moved. |
| `access-revoked` | The app may not read it any more. |

### JinshuSaveMode

When a source saves.

| Value | What it says |
| --- | --- |
| `manual` | Once asked, by the Save button or `source.save()`. |
| `auto` | By itself too, 1.5 s after the last change and when the person leaves the page. |

### JinshuSaveStatus

Where saving stands. May the app close? Read `unsaved`.

| Value | What it says |
| --- | --- |
| `saved` | The store has all that is in the draft; with `missing`, a copy was saved or the person gave the draft up. |
| `dirty` | There are changes to save. |
| `saving` | A save is under way. |
| `conflict` | The person has to settle a newer stored version; nothing saves meanwhile. |
| `failed` | The last save did not work; `saveMode: 'auto'` tries again by itself. |

### JinshuToolResult

What a call gives the model.

| `status` | With | What it says |
| --- | --- | --- |
| `ok` | `data: unknown` | It is done; `data` is what the model reads. |
| `pending-review` | `summary: string`<br>`page?: string`<br>`data?: unknown` | It waits for the person in the document; `page` is where they answer. |
| `error` | `code: JinshuToolErrorCode`<br>`message: string` | Nothing was done, for `message`. |

### JinshuUnsaved

What closing the app now would do to work that is in no store: edits, what is being typed as far as pages have told it, suggestions, work kept aside and files not uploaded. A save stores the draft alone, so after one the rest still counts.

| Value | What it says |
| --- | --- |
| `none` | There is none. |
| `on-device` | `storage` has answered that it holds all of it, and the next run opens it. |
| `in-memory` | Some of it would be gone. |

### LoadAnswer

What the app's `load` answers. Null says the same as `{ missing: 'not-found' }`.

One of: [`LoadResult`](#loadresult), `{ missing: JinshuMissingReason }`, `null`.

### LoadResult

The stored document: parsed, or the file's text in the source's `format`. `version` is never empty, except beside an empty `text`: nothing is stored yet then.

One of: `{ doc: JinshuDocument; version: string; readOnly?: boolean; }`, `{ text: string; version: string; readOnly?: boolean; }`.

### MoveDraftResult

What came of `moveDraft`.

| `status` | With | What it says |
| --- | --- | --- |
| `moved` |  | `toKey` has it now. |
| `unchanged` |  | `fromKey` has no unsaved draft, or both keys are the same. |
| `refused` | `reason: 'has-draft' \| 'no-storage'`: `has-draft`: `toKey` has unsaved work of its own. `no-storage`: one of the two keys is unknown, or its options have no `storage`. | Nothing moved, for `reason`; the draft is still at `fromKey`. |
| `failed` | `error: string`: For logs. | The storage could not be read or written. The draft is at `fromKey`, at `toKey` or at both: call it again. |

### OutdatedReason

`newer-words`: it would take away words written since it was made; `changed`: what it works on reads otherwise or is gone.

One of: `changed`, `newer-words`.

### PickResult

What a picker gives: where the media is already, or a local file that `upload` takes from here.

One of: `{ src: string; name?: string; poster?: string; durationMs?: number; width?: number; height?: number; mimeType?: string; sizeBytes?: number; }`, `{ file: PickedFile }`.

### RefreshResult

What `refresh` found in the store.

| `status` | With | What it says |
| --- | --- | --- |
| `unchanged` |  | The version the draft is based on, or the draft's own work under a new one. |
| `reloaded` |  | Another version, now shown; or with `discardEdits` the stored one. |
| `conflict` | `id: string` | Another version, while something here is unsaved, or was typed since `discardEdits` was asked for; it waits in `state.waiting` as `id`. |
| `missing` | `reason: JinshuMissingReason` | No document, or no access to it, for `reason`. What is shown stays. |
| `failed` | `error: string` | The store could not be read, or holds no document (`error`). What is shown stays. |

### RemoveResult

What came of `remove`.

| `status` | With | What it says |
| --- | --- | --- |
| `removed` |  | It is gone, its unsaved work too. |
| `refused` | `reason: 'not-supported' \| 'not-found'`: `not-supported`: its options have no `remove`. `not-found`: the app knows no such key. | Nothing was tried, for `reason`. |
| `failed` | `error: string`: For logs. | The document could not be deleted and is as it was, open with all that is unsaved in it; or it was, and the device still has its unsaved work: call `remove` again, which goes on from there. |

### RestoredDraftAnswer

What becomes of the changes of an earlier run.

| Value | What it says |
| --- | --- |
| `keep` | The person goes on with them, and `auto` saves them. |
| `discard` | The stored document is shown, or a new one from the `template` where there is none; `undo()` brings them back. With `missing: 'not-found'` and no `template`, the words stay on the page until it closes; nothing keeps them, and there is nothing to undo. |

### ReviewDecision

How a suggestion ended, once nothing of it waits.

| `outcome` | With | What it says |
| --- | --- | --- |
| `accepted` | `revision: number`: The document's by then. | The person took all of it. |
| `rejected` | `revision: number`: The document's by then. | They took nothing of it. |
| `withdrawn` | `revision: number`: The document's by then. | The agent took it back, or suggested other words for the same place. |
| `outdated` | `revision: number`: The document's by then. | What it changes was changed or is gone, so the person could not accept it any more. Read again, and suggest anew if it still holds. |
| `canceled` | `revision: number`: The document's by then. | It was not answered: `signal` ended the wait, or the document was removed. |
| `accepted-in-part` | `revision: number`: The document's by then.<br>`unacceptedIds: readonly string[]`: The blocks with a change that did not go in: the person turned it down, the agent took it back, or what it changes is gone. Empty when that was only the title or another field of the document. | Some of it went in, and some did not. |

### ReviewRecord

What the person decided about an agent's work, recorded at the revision it was decided.

| `kind` | With | What it says |
| --- | --- | --- |
| `suggestion` | `revision: number`<br>`suggestionId: string`<br>`outcome: SuggestionOutcome`<br>`blockIds?: readonly string[]` | They answered a suggestion. `blockIds` is there when they answered a part: the blocks whose changes this is about. |
| `conflict` | `revision: number`<br>`answer: ConflictAnswer` | They settled a save conflict: with `theirs` and `copy` the stored version took the place of the draft, unsaved agent changes included. |
| `undone` or `redone` | `revision: number`<br>`origin: Origin`<br>`batchId: string`<br>`blockIds: readonly string[]` | They took back, or brought back, what an agent changed at once; `origin` is that agent. |
| `save-request` | `revision: number`<br>`origin: Origin`<br>`outcome: SaveRequestOutcome` | What came of `origin`'s request to save, once that is known; any save that stores the draft answers it. |
| `stop` | `revision: number`<br>`origin: Origin` | They stopped `origin`: its edits, undos and requests to save are refused until it reads again. |

### SaveAllResult

What came of `saveAll`.

| `status` | With | What it says |
| --- | --- | --- |
| `safe` |  | Closing the app now loses nothing. |
| `would-lose` | `keys: readonly string[]` | It would lose work of the documents `keys`. |

### SaveAnswer

What the app's `save` answers. A thrown error counts as `failed`, or as `missing` with the code `E_NOT_FOUND`.

| `status` | With | What it says |
| --- | --- | --- |
| `saved` | `version: string` | It is stored, now as `version`, which is never empty. |
| `conflict` |  | The store holds another version than `baseVersion`; nothing was written. The stored document is read by `load`: without one this fails, at the first real conflict. |
| `conflict` | `remoteVersion: string`<br>`({ remoteDoc: JinshuDocument } \| { remoteText: string })` | The same with the stored document, which spares reading it. |
| `missing` | `reason?: JinshuMissingReason` | The stored document is gone; nothing saves by itself until it is back. |
| `failed` | `error: string`: For logs; the person reads general words, and `notice`.<br>`notice?: string`: Why, for the person, in their language: "Your plan's storage is full". |  |

### SaveAsAnswer

What the app's `saveAs` answers. A thrown error counts as `failed`.

| `status` | With | What it says |
| --- | --- | --- |
| `saved` |  | The copy is written. |
| `canceled` |  | The person closed the app's dialog. |
| `failed` | `error: string`: For logs.<br>`notice?: string`: Why, for the person, in their language. | It is not written. |

### SaveAsResult

What came of a copy. The draft stays as it is.

| `status` | With | What it says |
| --- | --- | --- |
| `saved` |  | The copy is written. |
| `canceled` |  | The person closed the app's dialog. |
| `failed` | `error: string`: For logs.<br>`notice?: string`: For the person, when the app gave one. | The app's `saveAs` did not write it. |
| `refused` | `reason: SaveRefusal` | Nothing was tried, for `reason`. |

Also: [`WouldDropResult`](#woulddropresult).

### SaveRefusal

Why nothing was tried.

| Value | What it says |
| --- | --- |
| `unfinished-text` | What is being typed is not in the document: a page did not hand it over within some seconds, someone changed that place, a rule refused it, or as Markdown it would lose something. The editor says so; the person finishes it first, or `skipUnfinishedText` goes on without it. |
| `read-only` | The stored file is read-only, of which `saveAs` still writes a copy; or the document is of a newer version than this app reads. |
| `not-supported` | The source has no `save`, or no `saveAs`. |

### SaveRequestAnswer

The person's answer to an agent that asks to save.

| Value | What it says |
| --- | --- |
| `save` | The draft is saved. |
| `decline` | Nothing is saved, and the agent hears so. |

### SaveRequestRefusal

Why an agent's request was refused, beside the reasons a save has.

| Value | What it says |
| --- | --- |
| `would-drop` | Lines of the Markdown file would be lost; the person is asked about them. |
| `denied` | The app denies such requests. |
| `busy` | Something has to be done first, such as a suggestion, a conflict, an upload or another agent's request. |
| `stopped` | The person stopped the agent and it has not read again. |

Also: [`SaveRefusal`](#saverefusal).

### SaveRequestResult

What came of an agent's `requestSave`. `message` says it for the agent.

| `status` | With | What it says |
| --- | --- | --- |
| `saved` |  | The store has the draft. |
| `waiting` |  | The person is asked; a later `read` has the answer in `reviews`, once a save has ended. |
| `refused` | `reason: SaveRequestRefusal`<br>`message: string` | Nothing was tried, for `reason`. |
| `failed` | `error: string`<br>`message: string` | It was tried, and the store does not have it; `error` is for logs. |

### SaveResult

What came of a save.

| `status` | With | What it says |
| --- | --- | --- |
| `saved` | `version: string` | The store has all that was in the draft, and in open fields, when it was asked, but for what `skipUnfinishedText` left out. Suggestions and work kept aside are not in it: see `state.unsaved`. |
| `conflict` | `id: string` | Someone saved another version; nothing was written, and it waits in `state.waiting` as `id`. |
| `missing` | `reason: JinshuMissingReason` | The stored document is gone or cannot be reached; the draft is as it was. |
| `failed` | `error: string`: For logs.<br>`notice?: string`: For the person, when the app gave one. | The store did not take it; the draft is as it was, and `saveMode: 'auto'` tries again. |
| `refused` | `reason: SaveRefusal` | Nothing was tried, for `reason`. |

Also: [`WouldDropResult`](#woulddropresult).

### StreamResult

What came of a stream: as `EditResult`, or `suggested`. `text` is all that was pushed. `problems` name what was left out, as errors also when the rest is `suggested`. Blank input is `unchanged`.

| `status` | With | What it says |
| --- | --- | --- |
| `applied` | `text: string`<br>`batchId: string`<br>`revision: number`<br>`problems: readonly Problem[]` | It is in the draft; `batchId` is the step, which `undo` takes back. |
| `unchanged` | `text: string`<br>`revision: number`<br>`problems: readonly Problem[]` | There was nothing to do, as the document is like that already or no step is left. |
| `refused` | `text: string`<br>`reason: EditRefusal`<br>`batchId?: string`<br>`changedBy?: readonly Origin[]`<br>`revision: number`<br>`problems: readonly Problem[]` | Nothing changed, for `reason`. For an undo or redo, `batchId` is the step it was about, and `changedBy` everyone whose work `includeLaterEdits` would give up. |
| `suggested` | `text: string`<br>`suggestionId: string`<br>`reason?: StreamCutoff`<br>`downgraded?: SuggestionDowngrade`: Why, though it was meant to land at once.<br>`revision: number`<br>`problems: readonly Problem[]` | It waits for the person as `suggestionId`; with a `reason`, only the part that could be read. |

### SuggestionAnswer

The person's answer to a suggestion.

| Value | What it says |
| --- | --- |
| `accept` | It goes into the draft. |
| `reject` | It goes away, and the draft stays as it is. |

### SuggestionDowngrade

A direct edit waits for review when the person is writing there or in a heading above it (`focus`) or when it changes too much of the document (`large`).

One of: `focus`, `large`.

### VersionResult

The stored document's version, read without its content.

One of: `{ version: string; readOnly?: boolean; missing?: never; }`, `{ missing: JinshuMissingReason }`.

### WaitingKind

What kind of answer something in `state.waiting` needs. Each has the method of its name: `answerRestoredDraft(id, answer)` for `restored-draft`.

```ts
type WaitingKind = WaitingItem['kind']
```

### WouldDropAnswer

Whether lines of a Markdown file may go.

| Value | What it says |
| --- | --- |
| `drop` | Goes on with what was stopped, without the lines listed. |
| `keep` | Leaves things as they are: nothing is written, and `saveMode: 'auto'` does not ask about the same lines again. |

### WouldDropResult

Nothing was written, as these `lines` of the Markdown file would be lost. They wait in `state.waiting` as `id`: `answerWouldDrop(id, …)`.

| Field | Type | What it is |
| --- | --- | --- |
| `status` | `'refused'` |  |
| `reason` | `'would-drop'` |  |
| `id` | `string` | What to answer, by `answerWouldDrop`. |
| `lines` | `readonly string[]` | As they stand in the file. |

## Other functions

### createJinshuSources

```ts
createJinshuSources(optionsFor: (key: string) => JinshuSourceOptions | null): JinshuSources
```

Keeps one source per document key for as long as Logic runs; no page owns one. The function is asked once for a key: where people sign in and out, the key has the person in it.

### deviceSourceOptions

```ts
deviceSourceOptions(storage: JinshuDraftStorage, key: string): JinshuSourceOptions
```

The options of a source whose document stays on the device: kept in `storage`, `lx.storage` say, under `key`, and saved by itself. Its unsaved draft lies beside it, so `key` is all that has to be its own. What nothing was saved for yet is a new document. `documents.remove` deletes all of it. What else it takes stands beside: `{ ...deviceSourceOptions(lx.storage, key), template }`.

### fileSourceOptions

```ts
fileSourceOptions(file: JinshuFile): JinshuSourceOptions
```

The options of a source that opens and saves a Markdown file the person picked, by itself. What a file does not say stands beside them: `{ ...fileSourceOptions(file), storage: lx.storage, saveAs }`.

### createJinshuTools

```ts
createJinshuTools(options: JinshuToolsOptions): JinshuTool[]
```

Jinshu's five agent tools over the app's documents, for the host app's agent integration. The caller's identity comes from the call, never from arguments; `assess` tells what a call would do before it runs.

### emptyJinshuPageState

```ts
emptyJinshuPageState(key = ''): JinshuPageState
```

A page's state for a document not shown yet, as its data starts.

### formatHistoryEntry

```ts
formatHistoryEntry(entry: HistoryEntry, language: string): string
```

What a step of `state.history` did, in `language`, for a list of the app's own: the words the editor's list has. Who did it is its `origin`.

### formatProblemWords

```ts
formatProblemWords(problems: readonly Problem[], language: string): string[]
```

What each problem says to a person, in `language`, each once; agents and logs keep `message`.

## Other types

### AbortSignalLike

The part of `AbortSignal` Jinshu uses; Logic has it, the package's ES lib does not declare it.

| Field | Type | What it is |
| --- | --- | --- |
| `aborted` | `boolean` |  |
| `addEventListener` | `(type: 'abort', listener: () => void, options?: { once?: boolean; }) => void` |  |
| `removeEventListener` | `(type: 'abort', listener: () => void) => void` |  |

### AgentActivity

What an agent is doing in the document now, for the page's marker.

| Field | Type | What it is |
| --- | --- | --- |
| `id` | `string` | Its own, while it lasts. |
| `origin` | `Origin` | Which agent. |
| `kind` | [`AgentActivityKind`](#agentactivitykind) | What it does. |
| `blockIds` | `readonly string[]` | Where; empty means the whole document. |
| `streamId?` | `string` | Set while a `stream()` writes; `stopAgent` ends it. |

### AgentApplyOptions

How an agent hands in a change.

| Option | Type | What it is |
| --- | --- | --- |
| `mode` | [`AgentEditMode`](#agenteditmode) | Default: `'suggest'`. |
| `note` | `string` | Why, for the person who reviews it: one line, cut at 200 characters. Without it they see the change alone. |
| `base` | `number` | The `revision` of the `read` it was made from: a change to something that was changed since, by this agent too, is refused with `changed-since`. Of several readings, the lowest. Default: what this handle last read or wrote of each block; one it never read is refused likewise. |

### AgentIdentity

An agent, to the document and to the person.

| Field | Type | What it is |
| --- | --- | --- |
| `id` | `string` | Tells its work from others': one for each conversation. |
| `label?` | `string` | The name the person reads. Default: `id`. |

### AgentReadOptions

What an agent reads: the whole document, or the part these name. What is not shown does not count as read.

| Option | Type | What it is |
| --- | --- | --- |
| `since` | `number` | Only blocks changed, and answers given, after this revision; blocks deleted since are named. Default: everything, whenever it changed. |
| `search` | `string` | Only top-level blocks with these words, and the one on each side. Default: all of them. |
| `range` | `{ from?: string; to?: string }` | Top-level blocks from one to another, both included. With an end that is gone nothing is read: `missingIds` names it. Default: all of them, as far as they fit. |
| `outline` | `boolean` | The headings, or without any each block with its first words. Only the headings count as read. Default: `false`. |

### AgentStreamOptions

Where an agent writes a stream, and how it goes in.

| Option | Type | What it is |
| --- | --- | --- |
| `at`, required | `Position` | Where the first block goes; the others follow it. |
| `mode` | [`AgentEditMode`](#agenteditmode) | `suggest` waits for the person once it is written; `direct` goes into the draft then. Default: `'suggest'`. |

### BeforeApplyContext

What `beforeApply` sees beside the op: who made it, the block it is about, and the document before its batch.

| Field | Type | What it is |
| --- | --- | --- |
| `origin` | `Origin` | Who made the edit: the person, an agent or the app. |
| `block?` | `JinshuBlock` | The block the op names, which is not all it may change: a `rewrite` names none, and what goes with a block that is deleted is not named. Absent for a new one, or for the document itself. |
| `doc` | `JinshuDocument` | The document before the batch. |

### BeforeApplyHook

See `beforeApply` of the source's options.

```ts
type BeforeApplyHook = (op: AnyJinshuOp, context: BeforeApplyContext) => BeforeApplyResult
```

### EditActor

Whose edit it is.

| Value | What it says |
| --- | --- |
| `app` | The app's own code did it by itself. |
| `person` | The person did it, through the app's own UI: it is a step of theirs, which their undo takes back. |

### EditOptions

Whose edit it is, and what it was made for.

| Option | Type | What it is |
| --- | --- | --- |
| `base` | `number` | The revision the edit was made for: one of something changed since, or that someone is typing in, is refused. Default: the document as it is now. |
| `by` | [`EditActor`](#editactor) | Whose step it is: the person's undo takes back only their own. Default: `'app'`. |
| `note` | `string` | What it was for, for the person: `state.history` has it. One line, cut at 200 characters. Without it the history says what was changed. |

### JinshuAgentSave

What an agent's `requestSave` does.

| Value | What it says |
| --- | --- |
| `confirm` | It asks the person. |
| `allow` | It saves at once. |
| `deny` | It is refused. |

### JinshuBindablePage

The part of a Logic page (`definePage`'s `setup(page)`) a binding uses.

| Field | Type | What it is |
| --- | --- | --- |
| `update` | `(recipe: (draft: Data) => void) => void` | Changes the page's data. |
| `signal` | `AbortSignal` | Aborted as the page unloads. |
| `visible` | `{ watch(callback: (visible: boolean) => unknown): () => void }` | Whether the page is on screen. |
| `focused?` | `{ watch(callback: (focused: boolean) => unknown): () => void }` | Whether its window has the focus. |

### JinshuDocumentEntry

A document as `jinshu_list` names it.

| Field | Type | What it is |
| --- | --- | --- |
| `key` | `string` | The key it is opened by. |
| `title` | `string` | What the person calls it. |

### JinshuDraftStorage

Local key-value storage for crash recovery: `lx.storage` fits as it is.

| Field | Type | What it is |
| --- | --- | --- |
| `get` | `(key: string) => Promise<unknown>` | What is kept under `key`; undefined when nothing is. |
| `set` | `(key: string, value: any) => Promise<void>` | Keeps `value`, which is plain JSON, and resolves once it would survive a crash. |
| `delete` | `(key: string) => Promise<void>` | Forgets `key`. |

### JinshuFile

The part of `FileHandle` that a source uses; a `FileHandle` fits as it is.

| Field | Type | What it is |
| --- | --- | --- |
| `name` | `string` | Its file name. |
| `stat` | `() => Promise<{ version: string; writable: boolean }>` | Returns the current version and whether the file is writable. |
| `readText` | `() => Promise<{ text: string; version: string; writable: boolean }>` | Its text, and the version that is. |
| `write` | `(data: string, options: { baseVersion: string }) => Promise<{ outcome: 'saved' \| 'conflict'; version: string }>` | Writes it, unless the file is another than `baseVersion` by now. |

### JinshuMediaAdapter

How the editor gets media. The app owns the choice: a project's asset library, the system picker (`lx.pick.media`), a recorder. Without an adapter the editor offers no media entries.

| Field | Type | What it is |
| --- | --- | --- |
| `pick` | `(request: { kind: JinshuMediaKind; replacing?: JinshuBlock; }) => Promise<PickResult \| null>` | Runs when the author asks to insert or replace media; `null` means they canceled. |
| `upload?` | `( file: PickedFile, onProgress: (ratio: number) => void, ) => Promise<{ src: string; poster?: string; durationMs?: number; width?: number; height?: number; mimeType?: string; sizeBytes?: number; }>` | Saves a local file and returns its permanent address. Without `upload`, the document stores the path for this session and the picture is gone after a restart. Dropped and pasted files require `upload` too. A new block shows the local file during upload. A replacement shows the old file until the new one arrives. A save waits until the upload finishes or `onProgress` has been silent for 10 seconds. Edits to the name or poster stay. If the address changes or another version replaces the block, the uploaded file waits as `displaced-edit`. |

### JinshuProgressStore

Reading progress by document key; one store can serve every document.

| Field | Type | What it is |
| --- | --- | --- |
| `load` | `(key: string) => JinshuProgress \| null \| undefined \| Promise<JinshuProgress \| null \| undefined>` | What was kept for the document; undefined or null for one nobody has read. |
| `save` | `(key: string, progress: JinshuProgress) => unknown` | Keeps it in place of the last. |

### JinshuSaveAsRequest

What `saveAs` is given: the current draft and its serialized text in the source's `format`.

| Field | Type | What it is |
| --- | --- | --- |
| `doc` | `JinshuDocument` | The draft. |
| `text` | `string` | The whole file to write. |

### JinshuSaveRequest

What `save` is given: the draft, its file in the source's `format`, and the version it was loaded from.

| Field | Type | What it is |
| --- | --- | --- |
| `doc` | `JinshuDocument` | The draft, for a store that keeps the parsed JSON. |
| `text` | `string` | The draft serialized in `format`: canonical JSON, or Markdown keeping the bytes of untouched blocks. |
| `baseVersion` | `string` | The stored version the draft is based on; empty when nothing is stored, as in a document that starts from `template`. |

### JinshuStream

An agent's writing, block by block as it arrives.

| Field | Type | What it is |
| --- | --- | --- |
| `streamId` | `string` | Names it in `state.activities`. |
| `push` | `(chunk: string) => { blocks: readonly JinshuBlock[]; problems: readonly Problem[] }` | Takes the next piece of markup; `blocks` is what can be read so far. |
| `finish` | [`() => StreamResult`](#streamresult) | Hands in what was written. Every result includes all the text sent to `push`. |
| `abort` | [`() => StreamResult`](#streamresult) | Ends it early: what can be read of it waits for the person. |

### JinshuTool

A tool for an agent.

| Field | Type | What it is |
| --- | --- | --- |
| `name` | `string` |  |
| `summary` | `string` | One line for a tool list. |
| `description` | `string` |  |
| `inputSchema` | `Readonly<Record<string, unknown>>` | JSON Schema of the arguments. |
| `assess` | [`(args: Record<string, unknown>, call: JinshuToolCall) => Promise<JinshuToolAssessment>`](#jinshutoolcall) | What a call of `run` with the same arguments would do. Nothing is done yet: ask the person first where `effect` is `write`. |
| `run` | [`(args: Record<string, unknown>, call: JinshuToolCall) => Promise<JinshuToolResult>`](#jinshutoolcall) |  |

### JinshuToolAssessment

What a call would do, worked out before the person is asked.

| Field | Type | What it is |
| --- | --- | --- |
| `effect` | [`JinshuToolEffect`](#jinshutooleffect) |  |
| `summary` | `string` | What it would do, in the caller's language, for the host to show the person. |

### JinshuToolCall

Filled in by the host from the calling session; nothing here comes from the arguments.

| Field | Type | What it is |
| --- | --- | --- |
| `caller` | `{ appId: string; name: string }` |  |
| `conversation` | `string` | The caller's conversation: undo reaches only what was written in it, and an edit only what was read in it. |
| `agent` | `string` | The agent's name as the person knows it. |
| `language` | `string` | BCP 47; the words for the person are in it. |
| `signal` | [`AbortSignalLike`](#abortsignallike) | Aborted by a timeout, the end of the conversation or the caller's Stop: the call is then answered at once and does nothing. |

### JinshuToolEffect

Whether a call changes the person's data.

| Value | What it says |
| --- | --- |
| `read` | It changes nothing by itself: a suggestion counts too, as the person answers it. |
| `write` | It changes the person's data, so the host asks them first. |

### JinshuToolErrorCode

Why a call did nothing: what the document said of an edit, or

| Value | What it says |
| --- | --- |
| `FAILED` | The save did not work. |
| `UNAVAILABLE` | The document could not be reached. |
| `ABORTED` | The call was ended. |

Also: `ProblemCode`.

### JinshuToolsOptions

What `createJinshuTools` works with.

| Option | Type | What it is |
| --- | --- | --- |
| `documents`, required | [`JinshuSources`](#all-of-them) | The app's shared sources, the ones its pages show. |
| `list`, required | [`(query: string) => readonly JinshuDocumentEntry[] \| Promise<readonly JinshuDocumentEntry[]>`](#jinshudocumententry) | Documents matching `query`; for an empty one, the app's choice of recent ones. |
| `pageOf` | `(key: string, at?: string) => string \| undefined` | Where a person opens the document; results carry it for the agent to offer. `at` is the top-level block that the change is about: give it to `openAt` there. Without it results carry no page. |
| `registry` | `JinshuRegistry` | Use the sources' `registry` to describe custom blocks and inlines to the model. Without it the guide lists only built-in types. |
| `filePolicy` | `FilePolicy` | The sources' `filePolicy`, which the tools then explain too. Without it they say that a file may be shown in the page. |

### KeptAside

Work that is in no document. It stays on the device until it is answered.

| Field | Type | What it is |
| --- | --- | --- |
| `id` | `string` | What to answer. |
| `updatedAt` | `number` | When it was last written, in milliseconds since 1970. |
| `doc` | `JinshuDocument` | The work as a document of its own. |
| `text` | `string` | All of it as a file in the source's `format`: a Markdown one has the link titles and definitions that `doc` cannot say. |

### OpenSlot

A slot of the template, by its name there, with the id its block has in the document.

| Field | Type | What it is |
| --- | --- | --- |
| `name` | `string` |  |
| `blockId` | `string` | The id of a block of the template, or of a list item or column in it. |
| `kind` | `'inline' \| 'blocks' \| 'attributes'` | What is open: `inline` its text, or a fold's or callout's title; `blocks` what it holds: blocks, items, columns or rows; `attributes` its other fields, such as `src`. |
| `description` | `string` | Tells the agent what goes there. |
| `maxBlocks?` | `number` | For `blocks`: how many blocks, items, columns or rows it may hold. |

### PickedFile

A file as `lx.pick.media` and `lx.pick.file` return it, so an adapter passes it on unchanged.

| Field | Type | What it is |
| --- | --- | --- |
| `path` | `string` | Where it is in this session, as `lx://…`. |
| `name` | `string` | Its file name. |
| `size` | `number` | Bytes. |
| `type` | `string` | MIME type. |

### SaveOptions

What a save or a copy may go on without.

| Option | Type | What it is |
| --- | --- | --- |
| `skipUnfinishedText` | `boolean` | Goes on without the words that `unfinished-text` is about; they stay in their field. Lines of the file never go with them: those have `answerWouldDrop`. Default: `false`. |

### SaveRequestOutcome

What came of an agent's request to save, once the person was asked.

| Value | What it says |
| --- | --- |
| `saved` | The draft is stored. |
| `declined` | The person said no, or gave the changes up. |
| `failed` | They said yes and the store did not take it. |

### StreamCutoff

Why only a part was written.

| Value | What it says |
| --- | --- |
| `broken-off` | The markup ended in the middle. |
| `stopped` | The person stopped the agent. |
| `aborted` | `abort()` ended it. |

### SuggestedChange

One change groups [edits](format.md#edits) that must be accepted or rejected together.

| Field | Type | What it is |
| --- | --- | --- |
| `id` | `string` | Stays the same while the others are answered. |
| `ops` | `readonly AnyJinshuOp[]` | Rewording is a `text` op, whose places follow other edits. |

### Suggestion

An agent's proposed [edits](format.md#edits). Each entry in `changes` is a [SuggestedChange](#suggestedchange). An `outdated` suggestion can only be rejected until its original content returns. Its offsets refer to `madeFor`.

| `status` | With | What it says |
| --- | --- | --- |
| `pending` | `id: string`: The id to give when answering the suggestion.<br>`origin: Origin`: Who proposed the edits.<br>`base: number`: The revision it was made from.<br>`changes: readonly SuggestedChange[]`: Each can be answered by itself, in any order.<br>`note?: string`: The author's description of the proposed change.<br>`downgraded?: SuggestionDowngrade`: Why a direct agent edit became this suggestion: the person was writing there or in a heading above it, or it was too large.<br>`partOf?: string`: Set once the person answered some of its changes on their own: the suggestion, by id, this is what is left or a part of. | The person can accept or reject it. |
| `outdated` | `id: string`: The id to give when answering the suggestion.<br>`origin: Origin`: Who proposed the edits.<br>`base: number`: The revision it was made from.<br>`changes: readonly SuggestedChange[]`: Each can be answered by itself, in any order.<br>`note?: string`: The author's description of the proposed change.<br>`downgraded?: SuggestionDowngrade`: Why a direct agent edit became this suggestion: the person was writing there or in a heading above it, or it was too large.<br>`partOf?: string`: Set once the person answered some of its changes on their own: the suggestion, by id, this is what is left or a part of.<br>`reason: OutdatedReason`: Why the edits no longer fit.<br>`madeFor: JinshuDocument`: The original content. The offsets in the proposed edits refer to this version. | The person can still reject it or restore the original content. |

### SuggestionOutcome

What became of a suggestion, or of a part of it.

| Value | What it says |
| --- | --- |
| `accepted` | The person took it. |
| `rejected` | They did not want it. |
| `reopened` | They took their answer back, so it waits again. |
| `outdated` | What it changes was changed or is gone, so the person could not accept it any more. |

### TakeBackOptions

What an undo or a redo may take with it.

| Option | Type | What it is |
| --- | --- | --- |
| `includeLaterEdits` | `boolean` | Does it also where others changed the same words since: their changes there go with it, until this is taken back in turn. Default: `false`. |

### ValidateBatchContext

What `validateBatch` sees beside the two documents.

| Field | Type | What it is |
| --- | --- | --- |
| `origin` | `Origin` | Who made the edit: the person, an agent or the app. |
| `suggestedBy?` | `Origin` | The agent whose suggestion the person accepts with it: `origin` is the person then. |
| `batch` | `OpBatch` |  |

### ValidateBatchHook

See `validateBatch` of the source's options: what is wrong with `nextDoc`, or nothing. A problem's `notice` is what the person reads.

```ts
type ValidateBatchHook = ( nextDoc: JinshuDocument, previousDoc: JinshuDocument, context: ValidateBatchContext, ) => readonly Problem[]
```

### WouldDropBy

What was stopped.

| Value | What it says |
| --- | --- |
| `save` | A save. |
| `save-as` | `saveAs`. |
| `copy` | `answerConflict` with `'copy'`. |
| `displaced-edit` | `answerDisplacedEdit` with `'save-as'`. |
| `aside-draft` | `answerAsideDraft` with `'save-as'`. |
