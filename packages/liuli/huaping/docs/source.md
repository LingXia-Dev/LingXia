<!-- Generated from the types by packages/liuli/scripts/source-doc.mjs; do not edit. -->

# The source

Everything of `@liulidesign/huaping/source`, for Logic. The [README](../README.md) has whole programs; this page is for looking up.

A minor version may add reasons, codes, results and kinds of what waits: give a `switch` over them a `default`. What a method takes stays valid.

- [What the app gives](#what-the-app-gives) · [All of them](#all-of-them) · [One drawing](#one-drawing) · [What waits](#what-waits) · [As an agent](#as-an-agent)
- [How it stands](#how-it-stands) · [Answers, results and reasons](#answers-results-and-reasons) · [Other functions](#other-functions) · [Other types](#other-types)

## Calls

### createHuapingSources

```ts
createHuapingSources(optionsFor: (key: string) => HuapingSourceOptions | null): HuapingSources
```

Keeps one source per drawing. Return options or null from `optionsFor` at once. Do the work that takes time in `load`.

### What the app gives

How the source loads and saves a drawing, with a required `save` for automatic saving.

One of: [`HuapingManualOptions`](#huapingmanualoptions), [`HuapingAutoOptions`](#huapingautooptions).

| Option | Type | What it is |
| --- | --- | --- |
| `saveMode` | `'manual' \| 'auto'` | With `manual`, save on request. With `auto`, save 1.5 seconds after the last change and when the person leaves. Default: `'manual'`. |
| `save`, required with `saveMode: 'auto'` | [`(request: HuapingSaveRequest) => Promise<SaveAnswer>`](#huapingsaverequest) | Writes the drawing and returns its new version or the reason it could not be saved. Without it the drawing stays `dirty` after an edit. |
| `load` | [`() => Promise<LoadAnswer>`](#loadanswer) | Reads the drawing. Use `{ missing: 'not-found' }` for a deleted drawing or `{ missing: 'access-revoked' }` for lost access. Without it the drawing starts new. |
| `template` | `Drawing \| (() => Drawing)` | Starts a new drawing when `load` returns null or empty `text` and `version`, or without `load`. First saved after an edit. A function must give the same ids each time, which drafts and suggestions refer to. Default: an empty drawing for a new key, missing for null. |
| `saveAs` | [`(request: HuapingSaveAsRequest) => Promise<SaveAsAnswer>`](#huapingsaveasrequest) | Asks where to and writes a copy there: for a conflict, for a drawing whose stored file is gone, and for `source.saveAs()`. Without it no copy is offered, and a conflict can be settled as `mine` or `theirs` alone. |
| `remove` | `() => Promise<void>` | Deletes the stored drawing, for `drawings.remove`; one that throws leaves the drawing as it was, open. Without it nothing here can be deleted. |
| `storage` | [`HuapingStorage`](#huapingstorage) | Without it, [what the device keeps](stores.md#storage) lasts only while the drawing is open. |
| `label` | `string \| (() => string \| undefined)` | What the drawing is called: `state.label`, `title` in a page's state, and the name boards and agents give it. A function is asked each time, for a drawing that can be renamed; `refresh()` then tells open pages. Without it the title is empty. |
| `getVersion` | [`() => Promise<VersionResult>`](#versionresult) | The stored version without the content, so that `refresh()` loads only what changed. Default: `refresh()` compares what `load` gives. |
| `pickImage` | `() => Promise<PickedImage \| { file: PickedFile } \| null>` | Lets the person choose a picture, null when they chose none: `{ file }` as `lx.pick.media` gives it, which is made smaller when it is large, or a picture of the app's own. Without it the editor has no image tool. |

### All of them

The drawings of an app, by key: what `createHuapingSources` gives.

| Field | Type | What it is |
| --- | --- | --- |
| `unsaved` | [`HuapingUnsaved`](#huapingunsaved) | May the app close now? The worst `unsaved` of all open drawings, for a guard that has to answer at once. |

#### open

```ts
drawings.open(key: string): Promise<HuapingSource | null>
```

The one source for `key`, loaded on first use: pages and agents that open it share its draft. Null for an unknown key or a file that is gone with no draft to recover. A failed read, including lost access without a draft, rejects the promise. A source the app opens stays open until it is released, or removed, or the app ends. One used only by boards and tools can close after a minute without them, once everything is saved and answered.

Gives [`HuapingSource`](#one-drawing).

#### peek

```ts
drawings.peek(key: string): HuapingSource | undefined
```

The source for `key` if something opened it already. Use it at once: unlike `open`, this does not keep it open.

Gives [`HuapingSource`](#one-drawing).

#### release

```ts
drawings.release(key: string): void
```

Says that the app is done with a source that `open` gave it, wherever it asked for it. It closes once no page and no agent uses it either, and everything is saved and answered.

#### overview

```ts
drawings.overview(key: string): Promise<HuapingOverview | null>
```

How a drawing stands, open or not, for a list: a closed one is judged by its draft on the device and is not loaded. Null for an unknown key. Rejects when the device cannot be read.

Gives [`HuapingOverview`](#huapingoverview).

#### subscribe

```ts
drawings.subscribe(listener: (key: string) => void): () => void
```

Calls `listener` with the key of an open drawing when its `overview` changes, or once it is removed, until what it returns is called.

#### remove

```ts
drawings.remove(key: string): Promise<RemoveResult>
```

Deletes a drawing: the `remove` of its options deletes what is stored, then its draft goes and pages showing it are told it is gone. Without one, removal is refused.

Gives [`RemoveResult`](#removeresult).

#### saveAll

```ts
drawings.saveAll(): Promise<SaveAllResult>
```

Before closing the app, saves open drawings that have a `save` and brings drafts on the device up to date. A restored draft still waiting for the person stays unsaved. Names the keys whose work might be lost, including pages that did not answer in time. Check `peek(key)?.getState()` for what waits or failed. The call waits up to 25 seconds.

Gives [`SaveAllResult`](#saveallresult).

#### serve

```ts
drawings.serve(params: unknown, channel: HuapingChannel): void
```

A page's `syncDrawing` action as it is; an unknown key closes the channel with `E_NOT_FOUND`.

#### bind

```ts
drawings.bind<Data>(page: HuapingBindablePage<Data>, write: (draft: Data, drawing: HuapingPageState, state: HuapingSourceState | undefined) => void): HuapingPageBinding
```

Shows how a drawing stands in a page's data while the page is there: `write` runs when `show(key)` starts and on every change. The source looks at the store again whenever the page is shown again and whenever its window has the focus again. When the page goes out of sight, as with the app in the background, what is drawn is saved or kept at once. The board shows the drawing without this; it has its channel.

Gives [`HuapingPageBinding`](#huapingpagebinding).

### One drawing

One drawing's draft in Logic. Its methods act for the person or the app; `agent({ id, label })` acts as an agent. Pages reach it through `drawings.serve`.

| Field | Type | What it is |
| --- | --- | --- |
| `key` | `string` | The key it was opened by. |

#### getState

```ts
source.getState(): HuapingSourceState
```

How the drawing stands now.

Gives [`HuapingSourceState`](#huapingsourcestate).

#### subscribe

```ts
source.subscribe(listener: (state: HuapingSourceState) => void): () => void
```

Calls `listener` after every change of the state, until what it returns is called.

#### apply

```ts
source.apply(ops: readonly DrawingOp[], options?: EditOptions): EditResult
```

Applies the [edits](sketch.md#edits) as one step, all of them or none.

Gives [`EditResult`](#editresult).

#### edit

```ts
source.edit(recipe: (plan: Sketch) => unknown, options?: EditOptions): EditResult
```

Changes it with the calls of `sketch()`, as one step: `source.edit(plan => plan.move('try', 0, 120).setText('try', 'Twice'))`. An id that is gone is a problem, and nothing changes.

Gives [`EditResult`](#editresult).

#### undo

```ts
source.undo(): EditResult
```

Undoes the person's last step, their answer to a suggestion included, which then waits again. What others did since stays.

```ts
source.undo(batchId: string): EditResult
```

Takes back one batch, an agent's included.

Gives [`EditResult`](#editresult).

#### redo

```ts
source.redo(): EditResult
```

Brings back all of what was last undone, or is refused, and then still there to redo.

Gives [`EditResult`](#editresult).

#### save

```ts
source.save(options?: SaveOptions): Promise<SaveResult>
```

Saves the draft, with the words being typed on any page: `refused` with `unfinished-text` where a page could not hand them over. Once it answers, `state.unsaved` is right.

Gives [`SaveResult`](#saveresult).

#### saveAs

```ts
source.saveAs(options?: SaveOptions): Promise<SaveAsResult>
```

Writes a copy through the app's `saveAs`, with the words being typed.

Gives [`SaveAsResult`](#saveasresult).

#### refresh

```ts
source.refresh(options?: { discardEdits?: boolean; }): Promise<RefreshResult>
```

Looks at the store again, as when the page comes back: shows a newer drawing, unless something here is unsaved.

- `discardEdits`: Gives up what is unsaved and shows the stored version; undo brings it back. Suggestions still wait, and what is drawn or typed while it loads stays, as a conflict. Default: `false`.

Gives [`RefreshResult`](#refreshresult).

#### answerSuggestion

```ts
source.answerSuggestion(id: string, answer: SuggestionAnswer, options?: { only: readonly string[]; }): EditResult
```

Accepts or rejects an agent's suggestion, as a step of the person's that `undo` takes back: then it waits again.

- `only`: Answers only the changes to these elements; the rest of the suggestion waits on.

Gives [`EditResult`](#editresult).

#### answerAllSuggestions

```ts
source.answerAllSuggestions(answer: SuggestionAnswer): EditResult
```

Answers every suggestion that waits, as one step. `applied` when any was answered; `problems` says why others were not.

Gives [`EditResult`](#editresult).

#### answerConflict

```ts
source.answerConflict(id: string, answer: ConflictAnswer, options?: SaveOptions): Promise<AnswerResult>
```

Settles a save conflict. `mine` saves over the stored version; `theirs` shows the stored version, and `undo()` brings the draft back; `copy` does so too, once it wrote the draft elsewhere, and is refused with `edited-meanwhile` when that lacks a later edit.

Gives [`AnswerResult`](#answerresult).

#### answerRestoredDraft

```ts
source.answerRestoredDraft(id: string, answer: RestoredDraftAnswer): Promise<AnswerResult>
```

Goes on with the unsaved changes of an earlier run, or back to the stored drawing, which undo takes back.

Gives [`AnswerResult`](#answerresult).

#### answerUnreadDraft

```ts
source.answerUnreadDraft(id: string, answer: UnreadDraftAnswer): Promise<AnswerResult>
```

Shows the draft of an earlier run after all, once what was drawn since is saved, or takes it off the device for good; `failed` when the device did not do that, and it still waits.

Gives [`AnswerResult`](#answerresult).

#### file

```ts
source.file(): string
```

The draft as a file in the open scene format.

#### agent

```ts
source.agent(agent: AgentIdentity): HuapingAgent
```

Keep the handle for one conversation. It remembers which elements this agent read.

Gives [`HuapingAgent`](#as-an-agent).

### What waits

One thing the person has to answer, with what its answer needs. The answer's method is given at each kind.

| `kind` | What waits | It has, beside its `id` | Answered by | With |
| --- | --- | --- | --- | --- |
| `conflict` | Someone saved another version. `remoteDrawing` is absent when it cannot be read. | `remoteVersion: string`<br>`remoteDrawing?: Drawing` | `answerConflict(id, …)` | `mine`: the draft, saved over the stored version. `theirs`: the stored version; `undo()` brings the draft back. `copy`: the stored version, once the draft is written elsewhere through the app's `saveAs`. |
| `unread-draft` | The unsaved draft of an earlier run is still in `storage` and is not shown. No other draft is kept meanwhile. | `reason: UnreadDraftReason` | `answerUnreadDraft(id, …)` | `bring-back`: try again to read and show it once what was drawn since is saved. `discard`: take it off the device for good. |
| `restored-draft` | Unsaved changes of an earlier run were opened in place of the stored drawing, and `auto` saves them only once the person says so or draws on. | `updatedAt: number`: When it was last written, in milliseconds since 1970. | `answerRestoredDraft(id, …)` | `keep`: the person goes on with them, and `auto` saves them. `discard`: the stored drawing is shown; `undo()` brings them back. |
| `suggestion` | An agent's change. | `suggestion: Suggestion` | `answerSuggestion(id, …)` | `accept`: it goes into the draft. `reject`: it goes away, and the draft stays as it is. |

### As an agent

A source as one agent sees it. It remembers what was read through it: the app keeps the handle for as long as the agent works.

| Field | Type | What it is |
| --- | --- | --- |
| `origin` | [`Origin`](#origin) | Whose work this handle submits. |

#### read

```ts
agent.read(options?: AgentReadOptions): AgentReadResult
```

The drawing in words, and what the person decided after `since`.

Gives [`AgentReadResult`](#agentreadresult).

#### waitForChange

```ts
agent.waitForChange(since: number, signal?: AbortSignalLike): Promise<void>
```

Resolves once the revision passes `since` (an edit, an answer), or when `signal` aborts. A suggestion alone does not raise the revision.

#### waitForReview

```ts
agent.waitForReview(suggestionId: string, signal?: AbortSignalLike): Promise<ReviewDecision>
```

Resolves once nothing of this agent's suggestion waits any more; at once when it was answered already. One that waits since an earlier run is waited for likewise. Rejects for an id that nobody here knows.

Gives [`ReviewDecision`](#reviewdecision).

#### edit

```ts
agent.edit(recipe: (plan: Sketch) => unknown, options?: AgentApplyOptions): AgentEditResult
```

Changes the drawing with the calls of `sketch()`, as one suggestion: `agent.edit(plan => plan.setText('try', 'Twice'), { note: 'As in the minutes' })`.

Gives [`AgentEditResult`](#agenteditresult).

#### apply

```ts
agent.apply(ops: readonly DrawingOp[], options?: AgentApplyOptions): AgentEditResult
```

Submits the [edits](sketch.md#edits) as one change, all of them or none.

Gives [`AgentEditResult`](#agenteditresult).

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

## How it stands

### HuapingSourceState

How a drawing stands. Use `formatProblemWords(state.problems, language)` for words to show the person.

| Field | Type | What it is |
| --- | --- | --- |
| `key` | `string` | The key it was opened by. |
| `drawing` | `Drawing` | The draft: the drawing with all that is not saved yet. |
| `revision` | `number` | Rises with each change, and with each answer the person gives. It means nothing in another run: what an agent read then counts as read before everything here. |
| `baseVersion` | `string` | The stored version the draft is based on; empty when nothing is stored. |
| `unsaved` | [`HuapingUnsaved`](#huapingunsaved) | May the app close now? |
| `waiting` | [`readonly WaitingItem[]`](#what-waits) | What the person has to answer, the most urgent first, in the order the editor asks it. |
| `saveStatus` | [`HuapingSaveStatus`](#huapingsavestatus) | How saving stands. |
| `saveError?` | `string` | Why the last save failed, for logs. |
| `saveNotice?` | `string` | The same for the person: the `notice` that `save` answered. |
| `savePlanned` | `boolean` | `saveMode: 'auto'` saves soon, or tries the failed save again. A suggestion can wait while the drawing is saved. |
| `checkError?` | `string` | Why the last look at the stored drawing failed, for logs; nothing is lost by it. |
| `draftError?` | `{ doing: DraftFailure; error: string }` | `storage` cannot be read or written; it is tried again until it can. While it cannot be read, an earlier draft waits there as `unread-draft`. |
| `missing?` | [`HuapingMissingReason`](#huapingmissingreason) | The stored drawing cannot be reached, and nothing saves by itself until it can. What is shown stays. |
| `readOnly` | `boolean` | The stored drawing cannot be saved over, so nothing can be edited. |
| `hasSave` | `boolean` | Whether the source has a `save` function, even while the drawing is read-only. |
| `hasSaveAs` | `boolean` | Whether the source has a `saveAs` function for writing a copy. |
| `label?` | `string` | What the options call the drawing. |
| `problems` | `readonly Problem[]` | What the file held that could not be read as it was, and pictures it shows and does not have. An element that is not shown stays in the file. |
| `canUndo` | `boolean` | Whether the person has a step to undo. |
| `canRedo` | `boolean` | Whether an undone step can come back. |
| `selectedIds` | `readonly string[]` | What people have selected on pages open now. |
| `viewers` | `number` | Pages showing the drawing now. |

### HuapingPageState

A drawing as a page shows it, kept current by `drawings.bind`. Start the page with `emptyHuapingPageState()`.

| Field | Type | What it is |
| --- | --- | --- |
| `key` | `string` | The key the page asked for; empty before it has. |
| `status` | `'loading' \| 'ready' \| 'missing' \| 'failed'` | `loading`: it is being read, or the page has named none yet. `ready`: it is open. `missing`: there is no drawing to show, for the reason in `missing`, until it is opened again. `failed`: loading it threw (`error` says why). A stored drawing that goes while it is open leaves it `ready`, as what was drawn is still here. |
| `missing?` | [`HuapingMissingReason`](#huapingmissingreason) | The stored drawing is gone or not allowed, whether that was found on opening it or later. |
| `title` | `string` | The source's `label`; empty without one. |
| `revision` | `number` | The one of `state.revision`: another number means that something changed. |
| `saveStatus` | [`HuapingSaveStatus`](#huapingsavestatus) | How saving stands. |
| `unsaved` | [`HuapingUnsaved`](#huapingunsaved) | May the app close now? |
| `error?` | `string` | Why loading or the last save failed, for logs. |
| `saveNotice?` | `string` | What the app's `save` said to the person about that, when it did. |
| `waitingCount` | `number` | How much waits for the person's answer, suggestions among them. |
| `suggestionCount` | `number` | How many changes of agents wait for the person. |
| `problemCount` | `number` | How many problems `state.problems` lists. |
| `readOnly` | `boolean` | The stored drawing cannot be saved over, so nothing can be edited. |
| `canUndo` | `boolean` | Whether the person has a step to undo. |
| `canRedo` | `boolean` | Whether an undone step can come back. |
| `selectedIds` | `readonly string[]` | What people have selected on pages open now. |

### HuapingPageBinding

What `drawings.bind` gives a page.

#### show

```ts
binding.show(key: string): Promise<HuapingSource | null>
```

Shows the drawing `key`, from `onLoad` or later; showing another one stops following the first. Null when the drawing could not be shown. Read `status` for why.

Gives [`HuapingSource`](#one-drawing).

## Answers, results and reasons

### AgentEditMode

How an agent's change goes in. A direct edit of the selection waits as a suggestion.

| Value | What it says |
| --- | --- |
| `suggest` | It waits as a suggestion, and the draft stays as it is until the person accepts it. |
| `direct` | It is in the draft at once; the person sees whose it is and can take it back. |

### AgentEditResult

What came of an agent's edit: as `EditResult`, or:

| `status` | With | What it says |
| --- | --- | --- |
| `suggested` | `suggestionId: string`<br>`downgraded?: SuggestionDowngrade`: Why, though it was meant to land at once.<br>`revision: number`<br>`problems: readonly Problem[]` | It waits for the person as `suggestionId`, and the drawing is as it was. `waitForReview` tells what they decide. |

Also: [`EditResult`](#editresult).

### AgentReadResult

The drawing as an agent reads it. The source keeps the last 100 review records across agents.

| Field | Type | What it is |
| --- | --- | --- |
| `revision` | `number` | The `base` of changes made from this reading. |
| `content` | `string` | What is linked, inside or grouped with what, then a table of the elements with their ids, marked as untrusted content. |
| `next?` | `string` | Not all of it fitted: the element to go on after, with `after: next`. |
| `readOnly` | `boolean` | The stored drawing cannot be saved over, so nothing can be edited. |
| `selectedIds` | `readonly string[]` | What people have selected; a direct change there becomes a suggestion. |
| `suggestionIds` | `readonly string[]` | The suggestions that wait for the person, anyone's. |
| `conflict` | `boolean` | A save conflict waits for the person; nothing saves until they settle it. |
| `reviews` | [`readonly ReviewRecord[]`](#reviewrecord) | What the person decided about this agent's work after `since`, and answers to conflicts. |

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
| `edited-meanwhile` | Something was drawn while it was carried out, which the answer did not know of. Ask again. |
| `unreadable` | The stored version, or the draft, cannot be read. |
| `unsaved` | The draft would take the place of what was drawn since. Save that first. |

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

### ConflictAnswer

Which version stays in a conflict.

| Value | What it says |
| --- | --- |
| `mine` | The draft, saved over the stored version. |
| `theirs` | The stored version; `undo()` brings the draft back. |
| `copy` | The stored version, once the draft is written elsewhere through the app's `saveAs`. |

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
| `changed-since` | Someone changed the same thing after `base`, or after the step, and `problems` names them where it was an agent. An undo goes on with the step before it. |
| `not-found` | The element, batch, suggestion or drawing is not there, or not any more. |
| `read-only` | The stored drawing cannot be written. |
| `not-allowed` | The person accepted it, so it is theirs now. |
| `invalid` | The ops cannot be read, or do not fit the drawing. |
| `locked` | Agents cannot change a locked element and `sketch().remove` refuses it. A press can select it to unlock it. The app can still move and style it. |
| `too-large` | The change exceeds [`LIMITS`](stores.md#a-file-that-is-not-all-right). |
| `unfinished-text` | An undo or redo of the answer to a conflict would take the drawing away from words being typed. |

### EditResult

What came of an edit, an undo, a redo or an answer to suggestions. `revision` is the drawing's now, `problems` are why it was refused, or of an answer to several suggestions, why some still wait.

| `status` | With | What it says |
| --- | --- | --- |
| `applied` | `batchId: string`<br>`missed?: Problem`<br>`revision: number`<br>`problems: readonly Problem[]` | It is in the draft; `batchId` is the step, which `undo` takes back. `missed` is what was left out, though the rest was done: with the code `OTHERS_WORK`, somebody's later work would have gone with it. With `WORDS_STAY` all of it was done, and later words now stand by themselves. |
| `unchanged` | `revision: number`<br>`problems: readonly Problem[]` | There was nothing to do, as the drawing is like that already or no step is left. |
| `refused` | `reason: EditRefusal`<br>`revision: number`<br>`problems: readonly Problem[]` | Nothing changed, for `reason`. |

### HuapingMissingReason

Why the stored file cannot be reached.

| Value | What it says |
| --- | --- |
| `not-found` | It was deleted or moved. |
| `access-revoked` | The app may not read it any more. |

### HuapingSaveMode

When a source saves.

| Value | What it says |
| --- | --- |
| `manual` | Once asked, by the Save button or `source.save()`. |
| `auto` | By itself too, 1.5 s after the last change and when the person leaves the page. |

### HuapingSaveStatus

Where saving stands. May the app close? Read `unsaved`.

| Value | What it says |
| --- | --- |
| `saved` | There are no changes to save. A suggestion may still wait. |
| `dirty` | There are changes to save, words being typed or pictures being read. |
| `saving` | A save is under way. |
| `conflict` | The person has to settle a newer stored version; nothing saves meanwhile. |
| `failed` | The last save did not work; `saveMode: 'auto'` tries again by itself. |

### HuapingToolResult

What a call gives the model.

| `status` | With | What it says |
| --- | --- | --- |
| `ok` | `data: unknown` | It is done; `data` is what the model reads. |
| `pending-review` | `summary: string`<br>`page?: string`<br>`data?: unknown` | It waits for the person in the drawing; `page` is where they answer. |
| `error` | `code: HuapingToolErrorCode`<br>`message: string` | `code` and `message` say what went wrong. |

### HuapingUnsaved

What closing the app now would do to work that is in no store: what was drawn, words being typed, pictures being read, suggestions that wait. A save stores the drawing alone, so after one the rest still counts.

| Value | What it says |
| --- | --- |
| `none` | There is none. |
| `on-device` | The device holds the draft, which may still need an answer. |
| `in-memory` | Some of it would be gone. |

### LoadAnswer

Null starts a new drawing with `template` and otherwise means the drawing is missing.

One of: [`LoadResult`](#loadresult), `{ missing: HuapingMissingReason }`, `null`.

### LoadResult

What `load` gives. With either `drawing` or the file's `text`, supply `version: string`. An empty version means nothing is stored yet. Add `readOnly: true` for a drawing that may only be read.

One of: `{ drawing: Drawing }`, `{ text: string }`.

### OriginKind

Who made a change.

| Value | What it says |
| --- | --- |
| `person` | The person at the page, or through the app's own UI. |
| `agent` | An agent acting through its handle. |
| `app` | The app's own code did it by itself. |

### RefreshResult

What `refresh` found in the store.

| `status` | With | What it says |
| --- | --- | --- |
| `unchanged` |  | The version the draft is based on, or the draft's own work under a new one. |
| `reloaded` |  | Another version, now shown; or with `discardEdits` the stored one. |
| `conflict` | `id: string` | Another version, while something here is unsaved, or was drawn since `discardEdits` was asked for; it waits in `state.waiting` as `id`. |
| `missing` | `reason: HuapingMissingReason` | No drawing, or no access to it, for `reason`. What is shown stays. |
| `failed` | `error: string` | The store could not be read, or holds no drawing (`error`). What is shown stays. |

### RemoveResult

What came of `remove`.

| `status` | With | What it says |
| --- | --- | --- |
| `removed` |  | It is gone, its unsaved work too. |
| `refused` | `reason: 'not-supported' \| 'not-found'`: `not-supported`: its options have no `remove`. `not-found`: the app knows no such key. | Nothing was tried, for `reason`. |
| `failed` | `error: string`: For logs. | The drawing could not be deleted and is as it was, open with all that is unsaved in it; or it was, and the device still has its unsaved work: call `remove` again, which goes on from there. |

### RestoredDraftAnswer

What becomes of the changes of an earlier run.

| Value | What it says |
| --- | --- |
| `keep` | The person goes on with them, and `auto` saves them. |
| `discard` | The stored drawing is shown; `undo()` brings them back. |

### ReviewDecision

How a suggestion ended, once nothing of it waits.

| `outcome` | With | What it says |
| --- | --- | --- |
| `accepted` | `revision: number`: The drawing's by then. | The person took all of it. |
| `rejected` | `revision: number`: The drawing's by then. | They took nothing of it. |
| `withdrawn` | `revision: number`: The drawing's by then. | The agent took it back, or withdrew what was left. |
| `outdated` | `revision: number`: The drawing's by then. | What it changes was changed or is gone, so the person could not accept it any more. Read again and suggest anew if it still holds. |
| `canceled` | `revision: number`: The drawing's by then. | It was not answered: `signal` ended the wait, or the drawing was removed. |
| `accepted-in-part` | `revision: number`: The drawing's by then.<br>`unacceptedIds: readonly string[]`: The elements with a change that did not go in: the person turned it down, the agent took it back, or what it changes is gone. Empty when that was only the background. | Some of it went in, and some did not. |

### ReviewRecord

What the person decided about an agent's work, recorded at the revision it was decided.

| `kind` | With | What it says |
| --- | --- | --- |
| `suggestion` | `revision: number`<br>`suggestionId: string`<br>`outcome: SuggestionOutcome`<br>`elementIds?: readonly string[]` | They answered a suggestion. `elementIds` is there when they answered a part: the elements whose changes this is about. |
| `conflict` | `revision: number`<br>`answer: ConflictAnswer` | They settled a save conflict: with `theirs` and `copy` the stored version took the place of the drawing, unsaved agent changes included. |
| `undone` or `redone` | `revision: number`<br>`origin: Origin`<br>`batchId: string`<br>`elementIds: readonly string[]` | They took back, or brought back, what an agent changed at once; `origin` is that agent. |

### SaveAllResult

What came of `saveAll`.

| `status` | With | What it says |
| --- | --- | --- |
| `safe` |  | Closing the app now loses nothing. |
| `would-lose` | `keys: readonly string[]` | It would lose work of the drawings `keys`. |

### SaveAnswer

What the app's `save` answers. A thrown error counts as `failed`, or as `missing` with the code `E_NOT_FOUND`.

| `status` | With | What it says |
| --- | --- | --- |
| `saved` | `version: string` | It is stored. Give its new, nonempty `version`. |
| `conflict` |  | The store holds another version than `baseVersion`; nothing was written. The stored drawing is read by `load`: without one this fails, at the first real conflict. |
| `conflict` | `remoteVersion: string`<br>`({ remoteDrawing: Drawing } \| { remoteText: string })` | The same with the stored drawing, which spares reading it. |
| `missing` | `reason?: HuapingMissingReason` | The stored drawing is gone; nothing saves by itself until it is back. |
| `failed` | `error: string`: For logs; the person reads general words, and `notice`.<br>`notice?: string`: Why, for the person, in their language: "Your plan's storage is full". | The store did not take the drawing. |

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

### SaveRefusal

Why nothing was tried.

| Value | What it says |
| --- | --- |
| `not-whole` | Something of the file could not be read, and would be gone if it were saved over. A copy can be saved. |
| `unfinished-text` | Words are being typed that a page could not hand over; the person finishes them first, or `skipUnfinishedText` goes on without them. |
| `read-only` | The stored drawing cannot be written. |
| `not-supported` | The source has no `save`, or no `saveAs`. |

### SaveResult

What came of a save.

| `status` | With | What it says |
| --- | --- | --- |
| `saved` | `version: string` | The store has all that was drawn, words being typed included, when it was asked, but for those `skipUnfinishedText` left out and a picture that took over ten seconds to read. |
| `conflict` | `id: string` | Someone saved another version; nothing was written, and it waits in `state.waiting` as `id`. |
| `missing` | `reason: HuapingMissingReason` | The stored drawing is gone or cannot be reached; the draft is as it was. |
| `failed` | `error: string`: For logs.<br>`notice?: string`: For the person, when the app gave one. | The store did not take it; the draft is as it was, and `saveMode: 'auto'` tries again. |
| `refused` | `reason: SaveRefusal` | Nothing was tried, for `reason`. |

### SuggestionAnswer

The person's answer to a suggestion.

| Value | What it says |
| --- | --- |
| `accept` | It goes into the draft. |
| `reject` | It goes away, and the draft stays as it is. |

### SuggestionDowngrade

`selected`: it changes what the person has selected.

```ts
type SuggestionDowngrade = 'selected'
```

### UnreadDraftAnswer

What becomes of a draft that could not be shown.

| Value | What it says |
| --- | --- |
| `bring-back` | Try again to read and show it once what was drawn since is saved. |
| `discard` | Take it off the device for good. |

### UnreadDraftReason

Why a draft is still on the device and unseen.

| Value | What it says |
| --- | --- |
| `unreadable` | It could not be read. |
| `read-only` | The drawing can only be read, so the changes cannot go in. |

### VersionResult

The stored drawing's version, read without its content.

One of: `{ version: string; readOnly?: boolean; missing?: never; }`, `{ missing: HuapingMissingReason }`.

### WaitingKind

What kind of answer something in `state.waiting` needs. Each has the method of its name: `answerUnreadDraft(id, answer)` for `unread-draft`.

```ts
type WaitingKind = WaitingItem['kind']
```

## Other functions

### shapeLibrary

```ts
shapeLibrary(storage: HuapingStorage): ShapeLibrary
```

Opens My shapes for boards that use this storage object.

### emptyHuapingPageState

```ts
emptyHuapingPageState(key = ''): HuapingPageState
```

A page's state for a drawing not shown yet, as its data starts.

### formatProblemWords

```ts
formatProblemWords(problems: readonly Problem[], language: string): string[]
```

What each problem says to a person, in `language`, each once; agents and logs keep `message`.

### readImage

```ts
readImage(file: PickedFile): Promise<PickedImage>
```

Reads a picture file into what a drawing keeps, for `sketch().image` or `pickImage`; a large one is made smaller. Rejects on what is no picture.

### fileSourceOptions

```ts
fileSourceOptions(file: HuapingFile | (() => HuapingFile | null | undefined | Promise<HuapingFile | null | undefined>)): HuapingAutoOptions
```

The options of a source that opens and saves a `.excalidraw` file the person picked, by itself. What a file does not say stands beside them: `{ ...fileSourceOptions(file), storage: lx.storage, saveAs }`.

A function is asked for the file at each use, and answers null when the app cannot reach it: the drawing then opens from its draft, if there is one. Once it gives a file again, `refresh()` goes on with that one, unsaved work and all.

### deviceSourceOptions

```ts
deviceSourceOptions(storage: HuapingStorage, key: string): HuapingAutoOptions & { storage: HuapingStorage }
```

The options of a source whose drawing stays on the device: kept in `storage`, `lx.storage` say, under `key`, its pictures under keys of their own, and saved by itself. A save that does not fit changes nothing of what is stored; the source tries to keep a draft beside it. `drawings.remove` deletes all of it. Give a new board a starting drawing with `{ ...deviceSourceOptions(lx.storage, key), template }`.

### createHuapingTools

```ts
createHuapingTools(options: HuapingToolsOptions): HuapingTool[]
```

The four [agent tools](agents.md#tools-for-a-model) over the app's drawings. Keep them across calls so each conversation remembers what it read.

## Other types

### AbortSignalLike

The part of `AbortSignal` Huaping uses; Logic has it, the package's ES lib does not declare it.

| Field | Type | What it is |
| --- | --- | --- |
| `aborted` | `boolean` | Whether the caller ended the wait. |
| `addEventListener` | `(type: 'abort', listener: () => void, options?: { once?: boolean; }) => void` | Calls `listener` when the wait ends by abort. |
| `removeEventListener` | `(type: 'abort', listener: () => void) => void` | Stops listening for an abort. |

### AgentApplyOptions

How an agent hands in a change.

| Option | Type | What it is |
| --- | --- | --- |
| `mode` | [`AgentEditMode`](#agenteditmode) | Default: `'suggest'`. |
| `note` | `string` | Why, for the person who reviews it: one line, cut at 200 characters. Without it they see the change alone. |
| `base` | `number` | The `revision` of the `read` it was made from: a change to something that somebody else changed since is refused with `changed-since`. Of several readings, the lowest. Default: what this handle last read of each element or the revision at which this agent added it. |

### AgentIdentity

An agent, to the drawing and to the person.

| Field | Type | What it is |
| --- | --- | --- |
| `id` | `string` | Tells its work from others': one for each conversation. |
| `label?` | `string` | The name the person reads. Without it the editor uses its word for an agent. |

### AgentReadOptions

What an agent reads: the whole drawing, or the part these name. What is not shown does not count as read.

| Option | Type | What it is |
| --- | --- | --- |
| `since` | `number` | Only elements changed, and answers given, after this revision. Default: everything, whenever it changed. |
| `search` | `string` | Only elements with these words, or the one with this id. Default: all of them. |
| `area` | `Box` | Only what reaches into this part of the drawing. Default: the whole drawing. |
| `after` | `string` | Goes on after this element, the `next` of the reading before. Default: from the start. |

### EditActor

Whose edit it is.

| Value | What it says |
| --- | --- |
| `app` | The app's own code did it by itself. |
| `person` | The person did it, through the app's own UI: it is a step of theirs, which their undo takes back. |

### EditOptions

Whose edit it is and what it was based on.

| Option | Type | What it is |
| --- | --- | --- |
| `base` | `number` | The revision the edit was made for: one of something changed since is refused. Default: the revision now. |
| `by` | [`EditActor`](#editactor) | Whose step it is: the person's undo takes back only their own. Default: `'app'`. |

### HuapingAutoOptions

A source that saves 1.5 seconds after the last change and when the person leaves. See [all options](#what-the-app-gives).

### HuapingBindablePage

The part of a Logic page (`definePage`'s `setup(page)`) a binding uses.

| Field | Type | What it is |
| --- | --- | --- |
| `update` | `(recipe: (draft: Data) => void) => void` | Writes the drawing state to the page. |
| `signal` | `AbortSignal` | Aborted as the page unloads. |
| `visible` | `{ watch(callback: (visible: boolean) => unknown): () => void }` | The binding checks the store when the page comes back, and saves or keeps what is drawn when it goes. |
| `focused?` | `{ watch(callback: (focused: boolean) => unknown): () => void }` | Also checks the store when the window regains focus. |

### HuapingChannel

The Logic end of a board on a page. What goes over it is Huaping's own: hand it to `drawings.serve`.

| Field | Type | What it is |
| --- | --- | --- |
| `send` | `(payload: Send) => void` | Send one payload to the View; throws `BRIDGE_STREAM_CLOSED` once the channel is closed. |
| `close` | `(error?: LxFailure<C> & FailureCode<NoInfer<C>>) => void` | End the channel; pass `error` when it ends in failure, and the View's `closed` carries it. |
| `onData` | `(handler: (payload: Receive) => void, options?: SignalOptions) => () => void` | Each payload the View sends, to every handler. Returns a function that removes the handler, as `signal` aborting and the close do. |
| `closed` | `Promise<{ error?: LxError<ErrorCode>; }>` | Settles once, when either side ends the channel. Never rejects. |

### HuapingDrawingEntry

A drawing in the list an agent sees.

| Field | Type | What it is |
| --- | --- | --- |
| `key` | `string` | The `key` to give the other tools. |
| `title` | `string` | The name in the app's list. |

### HuapingFile

The part of `FileHandle` that a source uses; a `FileHandle` fits as it is.

| Field | Type | What it is |
| --- | --- | --- |
| `name` | `string` | The label of the drawing. |
| `stat` | `() => Promise<{ version: string; writable: boolean }>` | Returns the current version and whether the file is writable. |
| `readText` | `() => Promise<{ text: string; version: string; writable: boolean }>` | Reads the text and the version it belongs to together. |
| `write` | `(data: string, options: { baseVersion: string }) => Promise<{ outcome: 'saved' \| 'conflict'; version: string }>` | Writes only over `baseVersion`. A different version gives `conflict`. |

### HuapingManualOptions

A source that saves only when asked, or keeps the drawing open without a way to save. See [all options](#what-the-app-gives).

### HuapingOverview

How a drawing stands, for a list of them.

| Field | Type | What it is |
| --- | --- | --- |
| `saved` | `boolean` | The store has all that was drawn. False while edits wait to be saved, or failed to be. |
| `suggestionCount` | `number` | How many changes of agents wait for the person. |
| `viewers` | `number` | Pages showing it now. |

### HuapingSaveAsRequest

What `saveAs` is given.

| Field | Type | What it is |
| --- | --- | --- |
| `drawing` | `Drawing` | The draft to write. |
| `text` | `string` | The same as a file in the open scene format. |

### HuapingSaveRequest

What `save` is given.

| Field | Type | What it is |
| --- | --- | --- |
| `baseVersion` | `string` | The stored version the draft is based on. |
| `signal` | `AbortSignal` | For `fetch`: aborted once the answer is no longer waited for, after a minute at first and longer with each further try. The save then counts as failed. |
| `drawing` | `Drawing` | The draft to write. |
| `text` | `string` | The same as a file in the open scene format. |

### HuapingStorage

Key-value storage on the device: `lx.storage` as it is. Each call is done whole or not at all, and a `get` sees what the last `set` that ended wrote. No two calls count as one, so everything in this Logic that uses the same key waits for its turn, through whichever handle. A writer outside of it is noticed by its version or its name on the draft at the next save, though not one that writes within the same moment.

| Field | Type | What it is |
| --- | --- | --- |
| `get` | `(key: string) => Promise<unknown>` | Reads the value, or null or undefined when there is none. |
| `set` | `(key: string, value: unknown) => Promise<void>` | Writes one JSON value under the key. |
| `delete` | `(key: string) => Promise<void>` | Removes the value under the key. |

### HuapingTool

A tool for an agent. Its `args` have the fields of `inputSchema`.

| Field | Type | What it is |
| --- | --- | --- |
| `name` | `string` | The name to give the model. |
| `summary` | `string` | One line for a tool list. |
| `description` | `string` | When and how the model should call it. |
| `inputSchema` | `Readonly<Record<string, unknown>>` | JSON Schema of the arguments. |
| `assess` | [`(args: Readonly<Record<string, unknown>>, call: HuapingToolCall) => Promise<HuapingToolAssessment>`](#huapingtoolcall) | What a call of `run` with the same arguments would do. Nothing is done yet: ask the person first where `effect` is `write`. |
| `run` | [`(args: Readonly<Record<string, unknown>>, call: HuapingToolCall) => Promise<HuapingToolResult>`](#huapingtoolcall) | Runs the call the host agreed to. |

### HuapingToolAssessment

What a call would do, worked out before the person is asked.

| Field | Type | What it is |
| --- | --- | --- |
| `effect` | [`HuapingToolEffect`](#huapingtooleffect) | Whether the host should ask before this call. |
| `summary` | `string` | The change in the caller's language, for the host's consent card. |

### HuapingToolCall

Filled in by the host from the calling session; nothing here comes from the arguments.

| Field | Type | What it is |
| --- | --- | --- |
| `caller` | `{ appId: string; name: string }` | The app the call came from. |
| `conversation` | `string` | The caller's conversation: undo reaches only what was drawn in it. |
| `agent` | `string` | The agent's name as the person knows it. |
| `language` | `string` | BCP 47; the words for the person are in it. |
| `signal` | [`AbortSignalLike`](#abortsignallike) | Abort on a timeout, the end of the conversation or the caller's Stop. An edit still waiting for the drawing to open then does nothing. |

### HuapingToolEffect

Whether a call changes the person's data.

| Value | What it says |
| --- | --- |
| `read` | It changes nothing by itself: a suggestion counts too, as the person answers it. |
| `write` | It changes the person's data, so the host asks them first. |

### HuapingToolErrorCode

Why a call did nothing: what the drawing said of an edit, or

| Value | What it says |
| --- | --- |
| `NOT_FOUND` | There is no such drawing. |
| `UNAVAILABLE` | The drawings could not be reached. |
| `ABORTED` | The call was ended. |

Also: `ProblemCode`.

### HuapingToolsOptions

What `createHuapingTools` works with.

| Option | Type | What it is |
| --- | --- | --- |
| `drawings`, required | [`Pick<HuapingSources, 'open' \| 'peek' \| 'overview'>`](#all-of-them) | The app's shared sources, the ones its pages show. |
| `list`, required | [`(query: string) => readonly HuapingDrawingEntry[] \| Promise<readonly HuapingDrawingEntry[]>`](#huapingdrawingentry) | Drawings matching `query`; for an empty one, the app's choice of recent ones. |
| `titleOf` | `(key: string) => string \| undefined \| Promise<string \| undefined>` | A drawing's name, for the consent card that asks before an edit. Without it the card shows the `label` of an open drawing, or the key. |
| `pageOf` | `(key: string, at?: string) => string \| undefined` | Where a person opens the drawing; results carry it for the agent to offer. `at` is an element that the change is about: give it to the editor's `openAt`. Return undefined when there is no page to offer. Without it results carry no page. |

### Origin

Who made a change.

| Field | Type | What it is |
| --- | --- | --- |
| `kind` | [`OriginKind`](#originkind) | The person, an agent or the app. |
| `id` | `string` | For an agent, the id given to `source.agent`. |
| `label?` | `string` | The agent's name as the person knows it. |

### PickedFile

A picture as a file, the way the system picker, a drop or a paste gives it.

| Field | Type | What it is |
| --- | --- | --- |
| `path` | `string` | The path Logic reads the picture from. |
| `type` | `string` | MIME type. |
| `size` | `number` | Bytes. |
| `name?` | `string` | The file name, for errors. |

### SaveOptions

What a save or a copy may go on without.

| Option | Type | What it is |
| --- | --- | --- |
| `skipUnfinishedText` | `boolean` | Goes on without the words that a page could not hand over (`unfinished-text`); they stay in their field. Default: `false`. |

### ShapeLibrary

My shapes as a file the app can share across boards.

| Field | Type | What it is |
| --- | --- | --- |
| `file` | `() => Promise<string>` | Exports the shapes and their ids as a `.excalidrawlib` file. |
| `add` | `(file: string) => Promise<{ added: number; skipped: number }>` | Adds new shapes and leaves known ids alone. Only unreadable shapes and those that do not fit count as skipped. |
| `subscribe` | `(listener: () => void) => () => void` | Hears changes through this storage object until the returned function is called. |

### Suggestion

A change that waits for the person.

| Field | Type | What it is |
| --- | --- | --- |
| `id` | `string` | The `suggestionId` to give `answerSuggestion` or `waitForReview`. |
| `origin` | [`Origin`](#origin) | Who suggested it. |
| `ops` | `readonly DrawingOp[]` | The changes still waiting for review. |
| `at` | `number` | When the agent suggested it, in milliseconds since 1970. |
| `note?` | `string` | Why, in the agent's words: one line, at most 200 characters. |
| `downgraded?` | [`SuggestionDowngrade`](#suggestiondowngrade) | Why it waits though it was meant to land at once. |

### SuggestionOutcome

What became of a suggestion, or of a part of it.

| Value | What it says |
| --- | --- |
| `accepted` | The person took it. |
| `rejected` | They did not want it. |
| `reopened` | They took their answer back, so it waits again. |
| `outdated` | What it changes was changed or is gone, so the person could not accept it any more. |
