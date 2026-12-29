# Jinshu design

The rules behind the format, the source and the components that the code alone does not explain. The
field-by-field format is in `format.md`; each component's props are in `docs/<Name>.md`.

## What Jinshu owns, and what the app owns

| | Jinshu | The app |
| --- | --- | --- |
| Resources | A block holds `src` (relative path, `https:`, `lx://`, or the app's own scheme) and display metadata; `resolveSrc` maps it at render time | Asset tables, transcoding, signed URLs |
| Choosing and uploading media | Asks the app's `media.pick` and `media.upload`, shows the local file and the progress | Where media comes from and where it is stored |
| Reading and watching | Reports facts: time a block was on screen, the ranges of media actually played, the reading position. `reduceObservations` adds them up | Whether that counts as read or watched, where progress is kept |
| Saving | Draft, revision, conflict detection, crash recovery | The server and its versions |

The document holds no executable content and no styling: no colors, fonts, sizes, alignment or
spacing. The theme and Jinshu's typographic rhythm decide how it looks, which is why a document an agent
wrote still looks right. Emphasis uses `highlight` with a semantic tone.

`@liulidesign/core/Markdown` stays the small read-only component for chat bubbles and short notes;
anything long, with media, live updates or editing uses Jinshu.

## The format

### What may contain what

| Container | Children |
| --- | --- |
| Document | Any blocks, at least one; an empty document is one empty paragraph |
| `paragraph`, `heading`, captions, callout `title`, details `summary`, table cells | Inlines; no line break in a heading |
| `quote` | At least one block; no `heading` or `columns` |
| `callout`, `details` | At least one block; no `columns` or `details` |
| List item | `runs`, and optionally child blocks: `paragraph`, `list`, `code`, `image`; at most 6 list levels |
| `columns` | 2 or 3 columns of at least one block each; no `columns` inside |
| Audio `transcript` | Paragraphs only |
| `code`, `math` | Plain text, no marks |

Headings are levels 1–4 and the document `title` is metadata, rendered on its own. A skipped heading level
is a warning, not an error.

### Marks

| Mark | Continues when typing at its edge | Excludes | Removed in |
| --- | --- | --- | --- |
| `bold` | yes | | headings (already bold; what a stored one holds stays in it) |
| `italic`, `underline`, `strike`, `highlight` | yes | | |
| `script` (`sub` or `super`) | yes | | headings |
| `code` | no | `highlight`, `script` | |
| `link` | no | | |

Line breaks, inline math and inline atoms carry no marks. Nesting in markup is always
`a > mark > b > i > u > s > sub/sup > code`.

### Values and limits

- Ids match `[a-z0-9_-]{1,32}` and are unique across blocks, list items, columns, table rows and inline
  atoms. Whoever creates content makes its id, at random rather than in sequence.
- Links: `https:`, `http:`, `mailto:`, `tel:` and in-page `#id`. Media `src`: no `javascript:`, `data:`,
  `file:` or `vbscript:`, and no relative path that climbs out of the root; `allowedSrcSchemes` narrows it
  further, and the URL `resolveSrc` returns is checked the same way.
- Image `width` and `height` are the source pixels, used only to reserve space before loading; `size`
  decides how large it shows. `widths` are relative and have one entry per column.
- A document has at most 5,000 blocks and 2 MB of canonical JSON, and a block at most 50,000 characters.
- Blocks nest at most 16 deep (quotes, callouts, details, columns and lists together), as View draws no
  deeper page. Markdown and HTML are read with quotes at most 10 deep: the text of a deeper one goes on in
  the tenth, and Markdown says so with a warning.

### Canonical form

Two documents mean the same thing exactly when their canonical forms are equal, and storage, comparison
and live updates all use it. `normalizeDocument` produces it: adjacent runs with the same marks merge,
empty runs go, marks are written in a fixed order, a field equal to its default is left out, mark
combinations the table above forbids are dropped, `\r\n` in code and math becomes `\n`, and list numbers
come from `start` instead of being stored per item. Fields that mean nothing where they stand go too (`start`
outside an ordered list, `checked` outside a task list), `highlightLines` and chapters are stored in order, and
a language tag is stored in its canonical case. It never rewrites `version` and never drops a key it
does not know.

### Text offsets

A position inside a block is a UTF-16 code unit offset, as in JS strings. A line break, an inline math and
an inline atom each count as one. A valid position never splits a surrogate pair. Selections, text
operations and suggestions all use this unit.

### How ids survive edits

| Edit | Ids |
| --- | --- |
| Split (Enter) | The first half keeps the id, the second gets a new one; Enter at the end of a heading makes a paragraph |
| Merge (Backspace at the start) | The earlier block keeps its id |
| Paste | New ids; cut and paste within one document keeps them |
| Change type (paragraph, heading, quote, list, callout, code) | Keeps the id; refused with `INVALID` when it would lose content, saying what |
| Delete | The id is never reused |
| Written by an agent or a program | The id written, unless it breaks the pattern, is used already or was; then a new one, with a warning. Until the agent reads again, an op naming the id it could not have is refused with `AMBIGUOUS_MATCH` rather than reach another block |
| Load | An id that breaks the pattern or repeats an earlier one gets a new one, the same on every load; the first holder keeps a repeated id and its links |

Reading progress, in-page links and agent edits all point at ids, so this table is part of the format.

### Markdown files

A Markdown file is another encoding of the same model, read on load and written on save. It holds a
strict profile: CommonMark with GFM tables, task lists, strikethrough and autolinks, `$math$` and `$$`
blocks, and the alert syntax `> [!NOTE]` for callouts. Jinshu adds no syntax of its own, so any
Markdown tool reads the file the same way. A Markdown file has no title: a leading `# Title` is a
heading block, marks kept, and `documentTitle(doc)` names the document from it; an import into JSON may
promote it with `title: 'leading-heading'`. Front matter is kept verbatim in `meta.frontMatter`, and raw HTML stays as literal text with a warning. The
generated reference lists what the profile holds and what each block loses.

The file has no ids. Reading derives each id from the block's content, and, given the previous
document, keeps the ids of unchanged blocks and of same-type blocks in the same place between them. The
cost: a block that is both edited and moved outside Jinshu gets a new id, so anything pointing at it is
lost. Writing what Jinshu itself wrote and reading it back gives the same document and the same bytes. A link to a heading is
written with the id a new reading gives that heading, so it still leads there after the heading was renamed or got an equal one above it.

An edit changes only its own words. The line breaks, links by name, marks, escapes, entities and raw HTML around them stay as they were
written, also in a list, a quote and a table, whose columns are not aligned anew. What no document holds (link definitions,
link titles, deep heading levels, cells past the header, the rest of a fence's first line) stays as long as its own text does.
A block that cannot be written so is written whole. The bytes belong to a state of the document: an undo gives back the file of that state. Only
link definitions, which stand between the blocks, keep their latest value through it.

What is written must read back as what the editor shows, in the whole file: raw HTML that stopped being HTML by an edit is written as text. Where no
way of writing does it, the save is refused and names the lines, as for a lost one. Before a changed file goes out it is also compared with the loaded one line by line, by code that knows nothing of how Markdown is read or written. A line gone without an
edit is put back; where it cannot be, the save is refused and names it (`would-drop`) until the person says to save without it. A line written otherwise, or not as it was on both sides of what was edited in it,
such as a list that takes another mark beside a new neighbor, is a warning in `problems`, and so is what the document never showed and a
change could not keep, such as the title of a code block made a paragraph.

A document and the file it came from are one value (`Content`) wherever it is stored, moved, set aside, compared or restored, so an address or a link title
that no block shows goes with it. A change of the file alone, as of a link definition, is a step of its own, which undo takes back first. Of two equal links, rows, columns or items the one that
went is told by where the edit was, not by comparing the texts; a draft whose file would leave that open is kept with the file as it would be written.

What is typed in Markdown mode is the file as it stands, though it may change no block. Of a text begun before
another window's change, only what this window changed is put in, also after a restart; a definition or a title both changed is asked about.

A save reads the file it wrote line by line, all of it, and makes blocks anew only of the parts whose lines are not in the file before, or whose links
other definitions may lead elsewhere. So a new word costs a fraction of opening the file.

### Pasted text

A pasted Markdown link keeps its words and address. Its title is a tooltip and is dropped.
A fence name and a picture title become a filename and a caption. In a Markdown document they
stand as text before the code and after the picture, where the file can keep them.

The plain text of a copy says what the person saw. What is made of its HTML must say the same, letter by letter in the same order, or the plain text goes in instead (`pastedCopy.ts`).
Only this may differ: spaces, unless two numbers would become one; capitals and the kind of quotes and dashes; bullets and list numbers; the numbers of the lines of a code; the letters a formula is drawn with;
a table's head said again; the address of a link; the name of a picture and what a field of a form holds. Cells are compared by column. A part that is hidden, or is a button, goes in where the text has it and not elsewhere.
HTML that comes without a text is held against what is visible in it, read by code of its own (`pastedWords.ts`), and so is Markdown against its own words. A place that takes no blocks, such as a cell, gets one line after the other.

## The source

### Draft and saved version

The draft lives in Logic and changes with every edit, by a person or an agent; the saved version lives
on the server and changes only through `save()`. Saving sends the draft's revision with the
`baseVersion` it was loaded from. Editing may continue while a save is in flight: `saveStatus` stays off
`saved` until a save covers the latest revision. A version mismatch is a conflict (`saveStatus:
'conflict'`, settled in the review bar rather than by saving again), resolved as mine (overwrite),
theirs (the stored version replaces the draft) or a copy (the draft is saved elsewhere, then theirs).
It lacks what is typed while it is made: then the conflict stays, and the page says so. An answer is for the conflict it was
given to: where a newer one is answered with theirs while a copy still waits for a file or a page, the copy holds the draft it was asked for, and a `mine`
whose draft was replaced meanwhile writes nothing (`none-waiting`). A save or refresh that meets
a conflict returns its `id`, so the app answers that one with `answerConflict`.

Every way out goes the same steps, be it a save, Save As, a copy in a conflict or leaving: pages hand in what is being typed, text that a page does not hand over within 4 s, that is refused, or that two pages typed over the same words, stops it
(`unfinished-text`) until the person settles it or goes on without it (`skipUnfinishedText`, which agrees to that alone), uploads are waited for while their block is there, until one is silent for 10 s, and what is written is read back. A file whose upload failed, is silent or was cut off by a restart keeps its block, which offers to
send or choose it again or to leave it out; `state.waiting` lists such blocks (`failed-upload`), and the editor says so in place of "Saved". It is asked about as well once the person goes back to a stored version that was saved without it, also in a later run. After a crash during a save the stored file is compared with what
was sent, so the source's own text is no conflict.

Taking theirs is one step of the person's, so undo brings the draft back. Loading, or restoring a draft,
starts the history again, and a batch based before it is stale.

What the app's functions answer is checked where it comes in. A `load` that answers anything else than a
document with its version rejects, and so does a stored text that is no document: opened as an empty one,
the next save would write over real work. What a loaded document cannot keep, such as a line break in a heading, is a warning in `problems`. A page asking for one is told `E_INVALID_DATA`. Markdown keeps up to ten levels of quotes and six levels of lists. Deeper content is read as text. A `save` that answers anything else has failed. A conflict that
names no stored document is read with `load`. Without a `save` nothing is ever saved: `saveStatus` stays `dirty`, the
editor shows "Unsaved" with no Save button, and leaving asks. An option the source does not have is refused by name.

A document of a later format version is read-only here, in the source as in the page: saved by this
version, it would lose what this version does not know.

A document that cannot be loaded says why in its place, in the editor as in the reader: it does not exist, its file
is gone, or loading failed. Only the last offers Retry; offline it loads again by itself once `lx.network` is back.

With `storage`, the draft, its base version, pending suggestions and, for Markdown, the base file's bytes
are written locally after each change: whole now and then, and in between only what changed since, so a
long document costs no more to keep than a short one. The two carry the same stamp, and changes to another
draft are ignored. Text in an open field is kept too, at most half a second behind; it joins the document
when the field is left, at a pause in typing, or 10 s without one. `state.unsaved` says what closing the app
would lose: `on-device` only once the device has answered for the latest change, `in-memory` without `storage` and while writing to it fails, which is tried again. The next
run opens the draft instead of the stored document and says so (`restored-draft` in `state.waiting`), with a way back that
undo takes back, and compares it with the stored file at once. It is not saved by itself until the person says to keep it or edits it.

Nothing deletes or writes over a draft but its own words being saved, or the person giving them up:

- An undo while a save is under way keeps the draft until the store holds the undone state too.
- A draft that cannot be read (`draftError`, `reading`) is left alone and read again until it can be; edits meanwhile are kept in memory, and the page says so.
- Text still in a field is kept with that place as it was when typing began. If someone changed the place before the text
  joined the document, it is not put over their words: once its page is gone it is kept aside (`displaced-edit` in `state.waiting`), and goes in below when the person says so.
- Unfinished Markdown waits for the next editor, also without a `storage`, and also when only the document's format has no place for some of it.
- Texts typed in two windows in one place are both kept, one of them aside.
- Another source on the same `storage` and key, as in a second process, is noticed before each write: its draft is kept aside (`aside-draft`, `elsewhere`), its
  latest only, and stored with this one, while its suggestions wait here too, and the next run asks about the files it had not brought in. Two writes at the very same moment can still replace each other, as storage has no lock.
- A draft that breaks the document's rules (`invalid`), or that was read after the person had begun to edit (`late`), is kept aside too, to save elsewhere or discard.

`documents.remove(key)` deletes a document: it waits for a save under way, holds the later ones, and calls the source's `remove`. When that
throws, all goes on as it was. Else it ends the source and deletes all the device has of it, so that nothing brings it back. Its pages say
it is missing.

When a document comes back under a new key (a file reopened through a new handle), `documents.moveDraft(fromKey, toKey)`
moves its draft there before the new key opens; it never replaces a draft the new key already has. An edit made meanwhile moves too, and
the old draft goes only once the new key holds the latest. When the storage fails, the draft is at one of the keys or at both, and the move can be asked for again.

With `saveMode: 'auto'`, the source saves 1.5 s after the last change of the draft, whoever made it; `agentSave` is about an agent asking for a save. It
never saves while a conflict is open, and no other save does but the answer `mine`: each looks at what forbids it, such as a conflict, a missing or a read-only file, at the moment it writes. `savePlanned` says that a save is due, and only then, or during a save, does the editor show "Saving…". Once a stored file disappears, its draft is the only copy until the person saves a copy or discards it. A later edit needs a draft again. A returning file is compared with the draft even if its version is unchanged. A copy does not bring a missing file back: `missing` stays, while the editor says no more of it until the file is looked for again, at the latest with the next save, which writes only once the file is there. A failed save shows as failed, keeps the draft dirty, and
is tried again after 5 s, then less often, up to every 2 minutes, or on the next edit. A page says with the first letter, also the first after they were sent, that a field, a dialog or an open formula or link panel holds words of its own, and `unsaved` and `saveStatus` follow at once. A save is called saved only when it wrote all that was in the draft and in open fields when it was asked; what `auto` saves without that has the words of a field as the source last heard them, if they go in, and stays unsaved. One save runs at a time: an edit during a save saves again after it. Every save waits for the uploads
of files the document shows; the latest file chosen for a place wins, whichever ends first. The
person leaving saves at once: an editor's channel closing, or, through `documents.bind`, the page
hiding or unloading; open editors are asked for the text still in their fields first.

### One file format per document

A source has a `format`, `json` (the default) or `markdown`. `load` may return the file's text, which
is parsed in that format, and `save` receives the draft serialized in it beside the document. A
Markdown document holds only what Markdown can: an op that adds anything else is refused with
`FORMAT`, and the editor does not offer it. Parsing a Markdown file again keeps the ids of blocks that
did not change, so reading positions and agent edits still point at them.

### One pipeline for every edit

Every change, from the editor, an agent, or the app, is an `OpBatch` with a `batchId`, an origin and the
revision it was based on. The source applies a batch in this order, and any failure rolls back the whole
batch:

1. Ops on the blocks a person is editing (`focusIds`, the union over open editors; an editor's focus
   goes when its channel closes), or that go by words still on their way from a page, such as a heading being
   renamed, are turned into suggestions when they come from an agent.
2. With a template, an agent may change only its slots.
3. `beforeApply`, once per op; it may accept, reject with a reason, or rewrite the op.
4. `checkDocument` on the result, including `allowedSrcSchemes`.
5. `validateBatch`, for the app's own rules over the whole result.

A batch is stale when a block it works on changed after its base, a move also when its place or a heading over that
changed, and so is what an agent puts in there. Each run of a source counts revisions from a number of its own, so a base read in an earlier run is stale too,
wherever the batch writes; only what a person adds at an end of the document still goes in.

An agent batch that rewrites the document, or after which more than 30% of it is gone, whatever ops took it, becomes a
suggestion unless `largeAgentEdits` is `'direct'`. It counts the blocks, and the blocks, items and rows; what went but reads the same elsewhere
is not gone. In a document of fewer than three blocks a share says little: there an edit is held that leaves no words.

Typesetting policy is the app's, applied through the same pipeline: `spaceCjkOps(doc, { blockIds? })` from
`@liulidesign/jinshu/schema` returns one op per place a space belongs between CJK and Latin text (inline code, math
and link targets untouched); the app sends them as one batch, or none when the list is empty.

### People and agents at once

- **Per-block rebase.** Ops address blocks by id. If a target block has not changed since the batch's
  `base`, the op applies; if it has, the op fails with `CHANGED_SINCE` and the block's current markup, so the
  agent re-reads and retries; a deleted target fails with `NOT_FOUND`. What comes into a list, quote, column or any
  other block, or goes out of it, changes that block too. A `base` from before the app started again is older than everything. A `merge` fails the same way when another block
  has come before its own, for an agent also when that one changed. A title written by two at once has the words
  of both; where they changed the same ones, the later write fails as `CHANGED_SINCE`, and the page hands the text back. The language
  and each key of `meta`, such as the front matter, go as a block does: a write over one changed since fails.
- **The block a person is editing is never rewritten under them.** Agent edits to it become suggestions,
  and the editor keeps local input first if an update races its focus report.
- **Undo by origin.** The undo button undoes the typing in the open field first, then a person's own
  steps only. Document fields, gestures, shortcuts and buttons share this history. The visible word is in the
  draft and autosave from the first letter. A pause during composition can save it in the same undo step.
  The input method can take Undo itself. Markdown shortcuts wait for the finished word, while slash search
  follows every letter.
  Undo and redo bring what they changed
  on screen and put the caret there, unless it is in view already; blocks selected whole stay selected. On touch with no field
  open they only show it, so no keyboard comes up. Undoing a move selects what was moved, never what made room for it.
  While the document is edited as Markdown, the button steps through what was typed there, then on through
  the document's steps, and the text follows each: what is on screen is what the document holds.
  Each agent batch has its own undo in the history. Undoing a batch plays the steps after it again where they wrote,
  so what they wrote stays, in the same text and under the same heading. A step that would lose its place, being about
  the very same words or in a block that goes, stops it: the page names everyone whose work it is and offers "Undo anyway". Those
  changes go along, and redo brings all back. Before the outcome is taken, it is held against what the steps themselves
  wrote and took: a word, link, formula, mark or setting of someone else that would go, or land under another heading or
  column name, stops it the same way. A block put beside one that was moved stays in its section when the move is undone. Redo
  brings back all of a step, where it was, or is refused, and can be asked for again. A batch that changes nothing is no step. A step the person then leaves alone is passed over,
  so the next undo takes the one before it. A `doc` the page holds has the same undo, kept by the editor while it is mounted.
  What a person types in one field without a pause of 500 ms is one undo step; anything else, such as a paste, is a step of its own. History keeps each batch with
  the ids it minted written in, so undo, redo and replaying later batches give the same ids. A step reads by a few of
  its words (`Wrote “oat milk”`, `Deleted a block: “Second”`), unless its writer gave a `note`.
- **Streaming.** `agent.stream()` parses markup block by block as it arrives; a block is final at its
  closing tag, and `finish()` hands all of it in for review, or into the draft with `mode: 'direct'`; there it waits for review when the headings over its place are others by then, or say something else than when it began. One stream per document at a time. `abort()` keeps what can be read as a suggestion, and so
  does `finish()` when the writing broke off inside a tag; the page then says that the agent stopped. That suggestion goes through `beforeApply` as any other. After the person's Stop `push` and `finish` answer `STOPPED`, as any edit does until the agent reads again.
  Every stream result returns the original answer in `text` and reports any omitted blocks in `problems`. Blank input changes nothing. Other text without markup is an error. Words around markup are omitted with a warning.
  Pages hear only of the blocks that changed, at most every 80 ms.
- **Ids of new blocks.** An id that is taken or malformed becomes another one, with a warning, and the links of the batch to it follow. This also
  meets a block that was deleted and is put back in a later batch: it gets a new id, and older links to it stay broken.
- **Nothing typed is dropped.** Each text the source refuses, or that cannot be sent, stays in a notice of its
  own that quotes it, to copy or insert below or, with a second press, discard, and counts as unsaved; words still in their field or in the document are
  not called lost. A person typing past what a block holds is told while the field is open. An edit over the channel's 64 KiB goes in pieces and lands as one step.

### Suggestions

A [suggestion](source.md#suggestion) groups [edits](format.md#edits) into `changes`. Each has an `id` and the `ops` that go together.
An agent's batch waits for review unless its `mode` is `direct`. A proposed `edit` runs on a copy so the source
can track the changed range as a `text` op. A new proposal for the same words replaces that agent's pending one.
Overlapping proposals from different authors are refused. Adjacent proposals can coexist.

A suggestion follows its words through a split or a moved column. It never jumps to matching words elsewhere.
If its words change, the suggestion becomes `outdated`. The person can still reject it, and its card shows the
original passage from `madeFor`. Moving a block, adding a row or changing a setting can still work after
someone edits the text. An insertion depends on the headings above it. A deletion or replacement that would
remove new words has `reason: 'newer-words'`. Undo can restore the original passage and make the suggestion
pending again.

To answer part of a suggestion, pass ids from `suggestion.changes` in `only`. The remaining changes stay pending
under the same suggestion id. A change that depends on a rejected one becomes `outdated`. An answer that names
a missing change is refused. Accepting or rejecting one or more changes creates one undo step. Undo brings them
back for review. When the accepted changes have one author, `acceptedFrom` identifies that author in the history.

Each answer has a revision. The agent sees it in `jinshu_read({ since })` under the original suggestion id,
with the affected block ids for a partial answer.

### Templates

A template is a document with named slots: `inline` (fill text), `blocks` (fill a container's children,
of any kind, items and rows included, with `maxBlocks`) or `attributes` (set fields, such as a video's `src`).
In a document that records the template's `id`, an agent's edit may change nothing else: one that does is refused with the slots there are, and
`jinshu_read` names them beforehand. A person may change all of it. A slot its block cannot have throws when
the source is created. A document the store does not have yet starts from the template: its first save has an
empty `baseVersion`. One that was stored and is gone is missing, as without a template, while the device has a draft of it; discarding that
draft starts a new one.

### Agents

Jinshu's agent surface is a capability, not an integration: `createJinshuTools({ documents, list })` returns
agent tools (name, summary, description, input schema, `assess`, which says of one call whether it only reads, `run`), and the host app connects
them to whatever runs its agent. The tools do not know which engine or transport is on the other side,
and take the caller's identity from the call the host makes, never from arguments. Agents never edit
through files: an open document's truth is the Logic draft, files would need hand-written ids and runs,
paths belong to the lxapp's sandbox, and many documents are not files.

The tools follow documents, not pages. A document's draft lives in Logic for as long as the app runs,
opened by key on demand; a page is one viewer of it, and a page and an agent that open the same key share
one draft. The app supplies the catalogue, and the tools serve calls whether or not a page is open:

```ts
export const tools = createJinshuTools({
  documents,                                 // the shared sources pages also open
  list: query => api.search(query),          // [{ key, title }]
  pageOf: key => `pages/lesson?doc=${key}`,  // optional: where a person opens it
});
```

`jinshu_list` searches that catalogue and says for each document whether it is on screen, has unsaved
changes or has items waiting for the person. Either order works:

- **Page first.** The agent sees where the person is, its changes appear live, and the person approves
  them in place.
- **Agent first.** The agent finds, reads and edits a document nobody has open. Its changes wait in the
  draft, which survives a restart, and a save request waits for the person. Tool results carry the
  document's page so the agent can offer to open it; opening it shows what changed and what is waiting.

`jinshu_read` wraps the document in an explicit untrusted-data boundary, since a document may contain
text written to steer a model. What an agent can do is limited to the five tools, `beforeApply`,
`validateBatch` and `agentSave`. A read, an outline or a search stops at about 32,000 characters, at the end
of a block, and says which block to go on from. A block is never cut, since an agent that writes it anew from a part would
delete the rest.

The page never offers an AI menu: the person talks to the agent elsewhere. The page's part is to show
what the agent does and to collect the person's decisions.

- **Where the person is.** `jinshu_read` includes the blocks under the person's caret or selection, so
  "make this paragraph shorter" needs no pointing. A block's menu can hand blocks to the agent as context
  through the app's `onAskAgent`.
- **What the agent is doing.** While an agent reads a range or streams into a place, that place shows
  the agent's name and that it is working, with a stop control for a stream.
- **What changed.** Blocks an agent changed directly are highlighted, and a bar pinned at the top of the
  scroll names the agent and the number of changes, with "view", which steps through the changed
  blocks, and "undo this change", which undoes that batch only. A document that was not on screen shows
  the agent's changes when it next opens.
- **In a reader.** The same bar and block marks, held at the top of the page's scroll, with View and
  Dismiss but no Undo, and a writing mark without Stop: a reader sees what the agent does and decides
  nothing. "Reading" marks are not shown. `hasAgentActivity={false}` turns it all off.
- **Undo belongs to the document.** The person takes back an agent's change in the page, where they see
  it; the agent's own UI offers no undo button. In conversation the person asks the agent, which calls
  `jinshu_undo` on its own batches. Either way there is one history.
- **What needs the person.** Pending suggestions, an agent's save request, edits turned into suggestions
  by the large-edit guard, and save conflicts wait in one bar with the notices about the person's own text and files, one at a time
  ("1 of 3"), the most urgent first; suggestions can also be answered all at once. A conflict comes before a draft that is back: it
  is the same decision. Nothing an agent asks for opens a modal.
- **What the person decided.** Every accept, reject, Stop, what came of a request to save, whoever saved then, a settled save conflict
  (`theirs` replaces the unsaved draft), and undo or redo of an agent's direct change is recorded with a
  revision; `jinshu_read({ since })` returns them, with the `batchId` of a taken-back change and what is
  still waiting (suggestions, a save request, a conflict; one agent's request at a time), so the agent does not build on a change
  the person took back or redo it.

### Media

Picking and uploading are Logic abilities, so the editor asks the source over its channel and the source
calls the app's `media.pick`. A result with `src` becomes a block at once. A result with a local `file`
becomes a block pointing at the local file while `media.upload` runs, with progress sent to the page; the
uploaded `src` then replaces it without entering the undo history, and replaces the local file wherever
history recorded it, so undo, redo and replay never bring back a dead local path. A block no longer
showing the local file, such as a replacement undone during the upload, is left as it is. Where the place was given
another address meanwhile, that one stays, and the uploaded file waits as `displaced-edit`.

## Pages

### Transport

A read-only page passes the document as data: `<JinshuView doc={doc} />`. Once a draft, an agent or an
editor is involved, the page names the source instead (`docKey`, with the `syncDoc` action as `channel` or in one
`JinshuProvider` around several components), and the source serves snapshots, block changes, suggestions,
streams, history, upload progress and where saving stands (`save-state`) over it, so an editor on the
channel needs no flags from the page; `documents.bind` also writes a `JinshuPageState` (title,
`saveStatus`, what waits, undo and redo) into the page's data for the page's own chrome. With a
`progress` store on the sources, a reader is sent its kept progress and sends what was read back over
the same channel. "Save and leave" puts open fields into the document and leaves only once
that save lands; a conflict or failure stays on the page. A reopened channel sends the revision it has; the source answers with the changes
since then or a snapshot. A component takes a `doc` or a `docKey`, never both,
and a `doc` is shown as given under a provider too. A page opens its channel as an `editor` or a
`reader`. Both are sent an agent's change as it lands. A change made while no editor was open waits for
the next editor, which can undo it; one made while no page was open is also told once to the first
reader, unless an editor showed it first or it was undone meanwhile.

### Live updates

After the first snapshot the source sends only the blocks that changed, with the order of the stretch where
blocks came, went or moved; the waiting suggestions and the history go the same way. A refused batch, or a change to every block, brings a snapshot again. A new document is
matched to the old one by block id, never rebuilt. A block that did not change keeps
its mounted view, so a playing video keeps playing, an open `details` stays open and the scroll position
holds. Changed blocks update in place.

### Long documents and engine limits

The page's scroll belongs to the app, so without `scrollable` the reader builds every block, up to about 3,500 nodes of them; past that only those
near the screen, and the page's scroll no longer names them, so an outline stops following and media no longer pauses out of sight; a longer document takes `scrollable`. The editor does
the same, counting its rows with it, and stays in its list from then on: each change of place builds all rows anew. An open
field then keeps its text and caret, and waits for the list a little longer. An open field more than a screen away is
taken down by the engine, and opens again with its caret as it comes back. Wired to that scroll through
the nav (`nav.onVisibleChange`), it pauses media whose block scrolls off screen; the runtime pauses all
playback while the page is hidden.

The reader's root is selectable, so everything in it selects however long the document; controls, bullets
and line numbers opt out, and a formula selects as its LaTeX. Code is drawn one line per text node, which keeps each
node under the 256-run limit.

A page takes 4,096 nodes, so blocks that are too dense for it have a small form: a formula as its LaTeX, code
without colors, a text without marks and links, chapters as one line. Which parts are small is one plan for the page
(`src/internal/plan.ts`), made once for each version of the document from what its blocks weigh
(`src/internal/cost.ts`) and the size of the screen, and never from what is on screen: scrolling changes no form.
Widths count in steps, so a window that is dragged weighs few blocks again.
The plan lays all parts down the page, columns side by side, and wherever two screens hold more than 3,400 nodes, or
three more than 3,850 (3,600 in the editor, which needs some for its field), it makes those small that take most beyond
the share of their height. A document that fits has none. What a press opens
counts from then on; an open formula stays drawn while it is edited.

How high a block stands is a guess until it is laid out, and on the low side: a block lower than thought brings more on
the screen than was planned. So where blocks a third as high would be too many, only the rows near the screen are built,
and the nodes of those each list holds are counted (`src/internal/load.ts`). A row past the limit is an empty box, laid
out to say so: the page counts again, and if one still finds no room before anything scrolls, is planned for lower blocks, down to a fifth
of their guessed height, for as long as the screen keeps its size.

The native list keeps a dragged block built wherever the page scrolls and says nothing at the lift, but it reports the
rows on screen, and a dragged one is out of their run. From then on it stays drawn and its nodes are set aside; only
where they and the blocks on screen are too many together is some or all of it shown in its small form.

A list, table, quote, callout or fold of over 600 nodes draws only the rows near the screen,
wherever it is nested, once the page as a whole holds more than fits, and a table of over 12 columns the columns near
it. The native list asks for up to three screens of rows; where they would be too many,
those furthest away are empty boxes of their last height. A table scrolls in a height of its own only when even its plain cells are too many for the screen, which takes
a wide table on a tall screen. A formula shows as its LaTeX in any case when it alone takes over 2,400 nodes, or
is nested over 12 levels deep, or fewer in blocks nested over 6 deep: a page takes 128 levels.
`src/nodeBudget.test.mjs` holds every weight to at least what is really drawn, and every height to between half of what it
is laid out at and a tenth more: a new kind of block goes into its list.

A suggestion's changes are worked out from the blocks
they touch, and a long change shows its first part with “Show all”. Copy writes Markdown for the selected blocks on demand.
Each block's Markdown is cached and writing stops at the clipboard limit.

Diffs are computed in Logic with `diffDocuments` and sent to the page, not
computed in the View. A changed title, and a Markdown file's front matter, count as changes and come first; Chinese text is compared by word.

### Observation

`JinshuView` reports facts in one callback, `onObserve(events)`; the app decides what they mean. Dwell
and position come from the scroll holding the reader, which reports to it through `nav.onVisibleChange`.

- `dwell`: how long a top-level block was on screen, the largest share of it shown at once (`seenRatio`)
  and the longest stretch in that time without scrolling (`idleMs`). A block reports when it leaves the
  screen, or at the next scroll once it has gathered a second. The View sees only scrolling: time with
  the page hidden or the person away is a long `idleMs` stretch, which the app caps as it sees fit.
- `played`: a continuous playback range, sent when it ends (pause, seek, end, leave), with the rate and
  `ended` on the last one.
- `position`: where the reader is, as the top-level block at the top of the screen and how far past its
  start, so it still points at the same place after the document changes.
- `block`: an event a custom block emitted, such as a quiz answer.

Each event carries a session id, new each time the reader mounts, and a sequence number.
`reduceObservations(progress, events)` drops duplicates, merges played ranges and keeps the latest position; `playedRatio` reads the
result. Media progress records its `src`, so replacing a video does not inherit the old one's progress.
`progress` gives them back to the view: the place to continue at, and where each video or audio stopped.

The View has no page-hide or unload signal: a played range ends when playback pauses, which hiding the
page does, but dwell since the last scroll is not reported when the page closes.

`mediaPolicy` limits playback per page: `seek` (`any`, `played-only`, `none`) and `maxRate`. A video
block's own `seek` and `maxRate` can only tighten it for that video. `played-only` starts from the ranges
in `progress` and grows as the person watches, not by jumping; the player's scrubber, chapters and speeds
all follow it, fullscreen included. A video's subtitle tracks with `vtt` text show as its captions.
Playback always pauses when the page is hidden.

`filePolicy` decides how file blocks show: `default` for a block that does not say, and `inline: 'never'`
to show every file as an attachment card whatever the block says. A file that cannot be shown inline,
such as an archive, is a card either way. It is configured on the source and
sent to the page, so the agent tools and the page agree.

### Navigation

`useJinshuNav()` returns a data handle shared by core's `Outline` and `JinshuView` or `JinshuEditor`:
`<Outline {...nav.outline()} />` lists the headings shown over `docKey` (`nav.outline(doc)` those of a document the page holds), marks the current one and takes an optional `status` per heading (`done`, `current`, `locked`)
that the app decides; `nav.scrollTo(id)` scrolls to any block. With `nav.onVisibleChange` on the scroll
holding the reader, the current heading follows scrolling. An in-page `#id` link scrolls with or without
a nav; a list item, table row or column scrolls to itself, also in one too long to be drawn whole, an inline
atom to the block holding it.

The reader has its own find (Mod+F, or `nav.openFind()` from a button of the app's), over all the text it
shows, folded text included.

## Editor interaction

The editor and the reader share one block renderer and start at the same top edge, so switching between
reading and editing shifts nothing. Editing chrome docks at the bottom and adapts to the pointer, not the
platform:

- **Fine pointer**: block handles appear on hover (`+` inserts below; the handle opens turn-into, move,
  duplicate, properties, ask the agent and delete), and a compact capsule at the bottom of the scroll
  holds quick image and table inserts, block type (`Paragraph ▾`), inline marks, link, equation and `+`
  insert, with source mode, find, history, the length where `tools` asks for it, and save state at its trailing end.
  Selecting words in a paragraph or heading floats the inline marks and link beside them, above the
  words or below where there is no room; it follows the field as it scrolls and goes when the
  selection collapses.
- **Coarse pointer**: at rest the bottom bar stays compact (`+` insert, utilities and save state); while
  editing text or code, the formatting and insert bar rides on top of the keyboard with a Done button at its end, and
  outdents and indents the open list item or the selected lines of code.
  A tap selects a block that is not text, a nested one too; its bar takes the dock, and a nested block's
  bar shows its path (`Columns › Image`) on a compact line above the actions, apart from them; tapping
  the level not selected switches to it, and the columns block keeps the way back to the child it was
  left from. With a mouse the bar floats over the block, laid out the same way.
- Several blocks are selected together: Escape selects the block being edited and Shift with an arrow takes
  in the next; a Shift+click reaches from the caret; on touch, Select blocks in the block menu, then a
  tap or the bar's Select all. What the keyboard takes is always what the document says, also after an undo or an agent's edit. They move, duplicate, copy, cut, go to the agent and are deleted as one, each in one undo step. Only
  Backspace, Delete and Cut remove them; no other key does. After that nothing is selected: the keys wait
  between the blocks, where an arrow goes into the next one and Enter starts a line.
- A list item is a unit, as a block is: with the caret in it or selected, it is duplicated, moved, copied, deleted, taken a
  level in or out and turned into another kind with what it holds, and the list goes on around what leaves it. Shift with an
  arrow at a list's end goes on to what the list stands in. A list style is the whole list's while only the caret is in
  it, and the selected items' when some are selected. To-dos are ticked by their box, or while writing with `Mod+Enter` or the menu. Only a tick, or marks the new kind cannot hold, stop a turn.
- Copy writes text and HTML, up to 2 MiB each. The device may accept less. Cut waits for the clipboard
  and only removes unchanged content. A refusal leaves the selection in place and shows a notice.
  The HTML includes a reference to one of the last 64 copies on this page. With that reference a paste
  brings back the original blocks or selected runs, including formulas, local links, colors and app data.
  A cut can keep its ids, a copy gets new ones, and a link among copied blocks leads to the copy.
  Where a block cannot stand, all its words go in as text. Other content beside a reference makes the
  whole paste an outside copy. When only text comes back, the latest exact match wins. An explicit
  plain paste bypasses both lookups.
- `/` at the start of a text, after a space or after an opening bracket opens the block menu, found by Chinese,
  English or pinyin, whole or initials; a space goes on with the search while every word finds a kind.
  After other words on the line nothing is chosen until an arrow, or enough of a kind's name, chooses it,
  so Enter there starts a new line. The words before the `/` are saved while the menu is open; the command is not.
- A text block edits as shorthand (`**bold**`, `*italic*`, `==mark==`, `[text](url)`, `$x$`). A
  delimiter ordinary prose uses stays text: `$20 or $30`, `C++`, `5*3*2`, `~20`, `10^2`, `a==b`,
  `__init__`. What the document says as text is shown as it is and stays text while the person types beside it: only what is typed can
  become a mark, and a backslash there escapes nothing typed after it, while a typed one does. A link that reads as its own address shows as the address alone, and leads where it reads after an edit. Where a mark sits so that its bare delimiters would read as text, such as inside a word, it
  is written in braces: `un{**believ**}able`. Files never hold the braces. The
  bottom bar formats the selected text or wraps the word at the caret. A marker at the start of a
  paragraph turns it into a block on the space typed right after it, and on nothing else, so a line that
  already reads `1. Intro` stays text: `# ` to `#### `, `- ` or `+ `, `1. ` or `1) `, `[] ` and `[x] ` with or without `- `, `> `,
  `[!NOTE] ` first in a quote (and `TIP`, `IMPORTANT`, `WARNING`, `CAUTION`) for a callout, `$$`, ```` ``` ````, `---`,
  and a `| a | b |` row then Enter for a table. JSON documents also take `!> ` for a callout. A Chinese
  keyboard's marks work the same (`＃ `, `＞ ` or `》 `, `－ ` or `—— `, `【】 `, `···`, `｜`). Undo
  first gives back the paragraph with the marker typed. A URL (`http(s)://` or `www.`) followed by a
  space or Enter becomes a link, with sentence punctuation after it left out; undo takes the link off
  and keeps the text. A pasted address becomes a link, or links the selected words. The link panel
  opens on the link at the caret, completes `example.com` and mail addresses, and stays open with the
  reason when an address cannot be a link.
- A command on the block being typed in (a tick, a move, another type, a new row) puts what was typed in first, as a step of its own.
- Enter starts a new paragraph below. In a list it adds an item, which takes the text after the caret and
  the items nested under it; on an empty item it ends the list
  there, the item becoming a paragraph, in one undo step. Arrow up and down move to the text block
  above or below; from the last line of any last block, down starts a paragraph, which is in the document only once something is written in it.
- With `word-count` in `tools`, the bottom bar counts the document's length beside the save state: Chinese, Japanese and Korean by
  character, other text by word.
- A paste from a web page or a word processor keeps headings, lists with their ticks, quotes, code, tables, formulas
  as LaTeX (where the page gives none, the words they show), links and
  marks (Word's list paragraphs become nested bullet or numbered lists, without the bullet or
  number Word drew). Pasted text is read as Markdown only when it clearly is, and then lines filled to one width
  join; any other text keeps its line breaks and indents, a paragraph at each empty line. "Paste as plain text" reads
  no Markdown at all. The words of a page are letters there too, `**so**`, `$x$` or `C:\_notes`; a single line or
  Markdown copied from a code editor is read as if typed. Text too long for one block becomes several. Blocks go in at the
  caret, in one undo step: before the block when it stands at its start, else between its two halves. The block keeps its id and kind, as
  does the second half of a heading, and only an empty one is replaced. One paragraph goes in at the caret with its marks;
  plain text stays text, but cells copied from a sheet become a table, a cell in quotes read as sheets write it;
  where a quote leaves open what a cell is, it all stays text. In a table cell they fill the cells from
  there on, in one undo step, each as the plain text of the copy has it, with the marks of an HTML cell that says the same, adding the rows and columns they need, up to 100 columns; a wider range goes in as text. No visible word of a
  page is lost, nor a sign beside a number or a tick, also where the page has it in a button or hides it from screen readers, and nothing it hides comes along: text loose in a list becomes an item, a table's caption a paragraph above it, and a cell that spans others
  leaves them empty. A copy with neither text nor anything else to put in changes nothing, and what is selected stays. A picture with a web address stays where it stood, as Markdown's does; one nothing here
  can show (a local file, embedded bytes) leaves its name in brackets, and one that only decorates or counts readers goes.
  Pasted HTML is untrusted: scripts, styles, video, audio and unknown elements are
  dropped or unwrapped to their text, and links and picture addresses pass the document's rules. Where the host gives
  only plain text, that is what is read.
- In a Markdown document the menus, the format bar and the property editors offer only what Markdown
  can hold.
- Source mode shows the whole document as one Markdown text. A JSON document offers it only when
  Markdown can hold everything in it, else the toggle is disabled and says why. The page sends Logic the
  sections that changed as they are typed, and Logic holds the text, with the draft. It goes into the
  document when the person saves or leaves, never at a pause: half-typed source, such as an open fence,
  reads as another document. Logic then parses it against the document it stands for and applies the changed
  blocks as one batch of the person's, so other blocks and their ids stay. Text that would lose something, or that
  covers a block someone else changed meanwhile, waits for the person's word, and for the latter “See changes” shows what applying it
  would change; text that cannot be read is
  refused. The caret keeps its place in the words both ways. When the page is cut off, the next editor opens it again.
- Changes to the same words wait while the keyboard composes. When it finishes, separate edits
  can be joined. If they overlap, the editor keeps the refused words for the person.
- Media blocks edit their caption, `alt` and size in place; tables add and remove rows and columns; code
  picks its language, and Tab indents its lines.
