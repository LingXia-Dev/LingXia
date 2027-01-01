<!-- Generated from the doc file by scripts/generate.mjs; do not edit. -->

# Composer

Where a message is written and sent. Status: preview.

```ts
import { Composer } from '@liulidesign/core/Composer';
```

Composer is one surface holding the text and its buttons. While the draft fits on one line it is a single row: attach, text, send. Past one line the text takes the full width, growing to five lines and then scrolling, and the buttons sit under it. The send button wakes when there is something to send and dictation is idle. The keyboard's send key sends too; with a hardware keyboard Shift and Return add a line. The app sends the text and empties the draft. It sits at the bottom of a conversation, where the page keeps it above the keyboard. `endContent` puts the app's buttons before send, a model picker or a mode. `dictation` adds a microphone there. It lights while listening and becomes a spinner while the app recognizes speech. You can still type. The send button and key wait for the last words to reach the draft. `triggers` open a list at the caret when a word starts with their character, `/` for commands or `@` for people: what follows narrows it, the arrow keys move through it and Return or a press puts the suggestion in the draft.

## Examples

### Write and send

```tsx
import { useLocal } from '@lingxia/view';
import { MessageBubble } from '@liulidesign/core/MessageBubble';
import { Composer } from '@liulidesign/core/Composer';

/** Write and send: the button wakes when there is something to send, and the draft empties once it is sent. */
export function Reply() {
  const draft = useLocal('');
  const sent = useLocal<readonly string[]>(['See you at eight.']);
  return (
    <view className="gap-3">
      <view className="gap-1">
        {sent.value.map((text, index) => <MessageBubble key={`sent-${index}`} side="end" text={text} />)}
      </view>
      <Composer
        bind={draft}
        label="Message"
        placeholder="Message Kai"
        onSubmit={({ text }) => { sent.set([...sent.value, text]); draft.set(''); }}
        data-testid="reply"
      />
    </view>
  );
}
```

### With a way to attach

```tsx
import { useLocal } from '@lingxia/view';
import { IconButton } from '@liulidesign/core/IconButton';
import { Composer } from '@liulidesign/core/Composer';

/** With a way to attach, and a draft that fits on one line: attach, text and send in a row. */
export function RowWithAttach() {
  const draft = useLocal('On my way.');
  const said = useLocal('');
  return (
    <view className="gap-2">
      <Composer
        bind={draft}
        label="Message"
        placeholder="Message Kai"
        onSubmit={({ text }) => { said.set(`Sent “${text}”`); draft.set(''); }}
        startContent={<IconButton label="Attach a file" icon="attach" variant="ghost" onClick={() => said.set('Asked for a file')} />}
        data-testid="short"
      />
      {said.value !== '' && <text role="status" className="text-footnote text-muted">{said.value}</text>}
    </view>
  );
}
```

### A draft past one line

```tsx
import { useLocal } from '@lingxia/view';
import { IconButton } from '@liulidesign/core/IconButton';
import { Composer } from '@liulidesign/core/Composer';

/** A draft past one line: the text takes the full width, to five lines and then scrolling, and the buttons go under it. */
export function WithAttach() {
  const draft = useLocal('Leaving at eight from the east gate.\nBring the tent and the stove.\nI have the maps and water for two days.\nKai has the first-aid kit.\nBack on Sunday before dark.\nCall if the road is closed.');
  const said = useLocal('');
  return (
    <view className="gap-2">
      <Composer
        bind={draft}
        label="Message"
        placeholder="Message Kai"
        onSubmit={({ text }) => { said.set(`Sent ${text.split('\n').length} lines`); draft.set(''); }}
        startContent={<IconButton label="Attach a file" icon="attach" variant="ghost" onClick={() => said.set('Asked for a file')} />}
        data-testid="long"
      />
      {said.value !== '' && <text role="status" className="text-footnote text-muted">{said.value}</text>}
    </view>
  );
}
```

### With attachments, and a long paste held as a block

```tsx
import { useLocal } from '@lingxia/view';
import { IconButton } from '@liulidesign/core/IconButton';
import { Token } from '@liulidesign/core/Token';
import { Composer } from '@liulidesign/core/Composer';

/** What is attached sits inside the composer, over the text; a long paste becomes a block beside it. */
export function Attached() {
  const draft = useLocal('The route and the packing list.');
  const files = useLocal<readonly string[]>(['Route.gpx', 'Packing list.pdf']);
  const sent = useLocal('');
  return (
    <view className="gap-2">
    <Composer
      bind={draft}
      label="Message"
      placeholder="Message Kai"
      onSubmit={({ text, pasted }) => { sent.set(`Sent “${text}” with ${files.value.length} files and ${pasted.length} pasted`); draft.set(''); files.set([]); }}
      startContent={<IconButton label="Attach a file" icon="attach" variant="ghost" onClick={() => files.set([...files.value, `File ${files.value.length + 1}.pdf`])} />}
      onAttach={({ files: added }) => files.set([...files.value, ...added.map(file => file.name ?? 'Pasted image')])}
      attachments={files.value.length === 0 ? undefined : files.value.map(name => (
        <Token key={name} label={name} onRemove={() => files.set(files.value.filter(each => each !== name))} />
      ))}
      data-testid="attached"
    />
    {sent.value !== '' && <text role="status" className="text-footnote text-muted">{sent.value}</text>}
    </view>
  );
}
```

### A stop button while sending

```tsx
import { useLocal } from '@lingxia/view';
import { Composer } from '@liulidesign/core/Composer';

/** While a reply is being written the send button stops it; the next draft can be written meanwhile. */
export function Stoppable() {
  const draft = useLocal('');
  const isWriting = useLocal(true);
  return (
    <view className="gap-2">
      <text className="text-footnote text-muted" data-testid="stoppable-status">{isWriting.value ? 'Writing a reply…' : 'Stopped'}</text>
      <Composer bind={draft} label="Message" placeholder="Message" onSubmit={() => isWriting.set(true)}
        sending={isWriting.value} onStop={() => isWriting.set(false)} data-testid="stoppable" />
    </view>
  );
}
```

### Dictate a message and wait for the last words

```tsx
import { useEditor, useLocal, useTimer } from '@lingxia/view';
import { Composer, type ComposerDictationStatus } from '@liulidesign/core/Composer';

/** The wait stands in for the last words arriving after the microphone stops. */
export function Dictation() {
  const draft = useLocal('');
  const field = useEditor();
  const status = useLocal<ComposerDictationStatus>('idle');
  const wait = useTimer();
  const finish = () => {
    field.replaceRange(draft.value.length, draft.value.length, 'See you at eight.');
    status.set('idle');
  };
  return (
    <Composer ref={field} bind={draft} label="Message" onSubmit={() => draft.set('')}
      dictation={{
        status: status.value,
        onStart: () => status.set('listening'),
        onStop: () => { status.set('recognizing'); wait.after(1200, finish); },
        onCancel: () => { wait.cancel(); status.set('idle'); },
      }}
      data-testid="dictation" />
  );
}
```

### Commands and people at the caret, and a voice button

```tsx
import { useLocal } from '@lingxia/view';
import { Composer, type ComposerDictationStatus } from '@liulidesign/core/Composer';

/** An assistant's composer: `/` lists commands and `@` people at the caret, and a voice button sits before send. */
export function Triggers() {
  const draft = useLocal('');
  const said = useLocal('');
  const status = useLocal<ComposerDictationStatus>('idle');
  return (
    <view className="gap-2">
      <Composer
        bind={draft}
        label="Message the assistant"
        placeholder="Ask anything, / for commands, @ for people"
        onSubmit={({ text }) => { said.set(`Sent “${text}”`); draft.set(''); }}
        dictation={{
          status: status.value,
          onStart: () => { status.set('listening'); said.set('Listening'); },
          onStop: () => { status.set('idle'); said.set('Stopped listening'); },
        }}
        triggers={[
          {
            char: '/',
            label: 'Commands',
            items: [
              { value: 'summarize', label: 'summarize', description: 'Sum up the conversation' },
              { value: 'translate', label: 'translate', description: 'Into another language' },
              { value: 'clear', label: 'clear', description: 'Start a new conversation', insert: '' },
            ],
            onSelect: suggestion => { if (suggestion.value === 'clear') said.set('Started a new conversation'); },
          },
          {
            char: '@',
            label: 'People',
            items: [
              { value: 'ana', label: 'Ana Lima', description: 'Design' },
              { value: 'kai', label: 'Kai Chen', description: 'Trips' },
              { value: 'noor', label: 'Noor Haddad', description: 'Finance' },
            ],
          },
        ]}
        data-testid="prompt"
      />
      {said.value !== '' && <text role="status" className="text-footnote text-muted">{said.value}</text>}
    </view>
  );
}
```

## Props

| Prop | Type | Default | Description |
| --- | --- | --- | --- |
| `bind` | `Local<string>` |  | A text cell (`useLocal('')`) holding the draft. |
| `value` | `string` |  | The draft; pass `onChange` with it. |
| `onChange` | `((value: string) => void)` |  | Required with `value`. With `bind`, the optional callback runs once after the cell is updated. |
| `onStop` | `(() => void)` |  | While sending, the send button becomes a stop button that runs this, as when a reply is being written. |
| `stopLabel` | `string` |  | The stop button's name: "Stop". Defaults to "Stop" in the page's language. |
| `ref` | `Editor` |  | A `useEditor()` handle on the text box: to focus it or edit the draft from code, as a Popover's `initialFocus`. |
| `triggers` | `readonly ComposerTrigger[]` |  | Lists that open at the caret when a word starts with their character, `/` or `@`: the arrow keys move through one, Return or a press puts the suggestion in the draft, as one undo step with the caret after it. |
| `label` (required) | `string` |  | The field\'s accessible name: "Message", "Reply to Kai". Not drawn. |
| `placeholder` | `string` |  | A hint shown while the draft is empty. |
| `onSubmit` (required) | `(message: ComposerMessage) => void` |  | Runs with the draft, trimmed, and the long pastes held beside it, from the send button or the keyboard\'s send key. The app sends them and empties the draft; the pastes clear themselves. |
| `longPasteLength` | `number` | `1000` | A paste at least this many characters long is held beside the draft as a block, which a press previews and a button removes. |
| `sendLabel` | `string` |  | The send button\'s name: "Send". Defaults to "Send" in the page's language. |
| `sending` | `boolean` | `false` | The send button shows a spinner and takes no press, or becomes the stop button with `onStop`; the draft stays editable. |
| `startContent` | `Child` |  | Before the text, or under it at the start once the draft takes more than a line: an IconButton that attaches a file or a picture. |
| `endContent` | `Child` |  | Before the send button: IconButtons for a model or the mode to send in. |
| `dictation` | `ComposerDictation` |  | A microphone after `endContent`. Typing stays open, but the send button and key wait for dictation to be idle. |
| `attachments` | `Child` |  | What is attached, shown inside the composer over the text: Tokens or Thumbnails, each with its own way to remove it. |
| `onAttach` | `((event: AttachEvent) => void)` |  | A pasted picture or copied files, and files dragged onto the composer from the desktop, as copies in the app's temp storage (`lx://temp/…`): the app attaches them. The surface lights while a drag is over it; a paste that brings files inserts no text. |
| `disabled` | `boolean` | `false` | A live microphone can still be stopped and recognition canceled. |
| `disabledMessage` | `string` |  | Why it is disabled, shown under the field: "Only members can reply." |
| `className` | `string` |  |  |
| `data-testid` | `string` |  | On the field; the send button gets `<testid>-send`, a trigger's list `<testid>-panel`, a suggestion `<testid>-suggestion-<value>`. |

- `bind` | `value`: props from one side only.

## ComposerDictation props

| Prop | Type | Default | Description |
| --- | --- | --- | --- |
| `status` (required) | `ComposerDictationStatus` |  | `listening` while the microphone is on, then `recognizing` until the last words are in the draft. Return to `idle` however it ends, failure included. |
| `onStart` (required) | `() => void` |  | A press while idle. Runs again on another press until `status` changes. |
| `onStop` (required) | `() => void` |  | A press while listening. The person has finished speaking. |
| `onCancel` | `(() => void)` |  | A press while recognizing. Discard the pending text and return to `idle`. Without this the button ignores presses then. |

## ComposerTrigger props

| Prop | Type | Default | Description |
| --- | --- | --- | --- |
| `char` (required) | `string` |  | The character that opens the list at the start of a word: `/` for commands, `@` for people. |
| `label` (required) | `string` |  | Names the list for assistive tech: "Commands", "People". |
| `items` (required) | `readonly ComposerSuggestion[] \| ((query: string) => readonly ComposerSuggestion[])` |  | The suggestions, matched by label against what was typed after the trigger; or a function of that text, for a list the app narrows itself. |
| `onSelect` | `((suggestion: ComposerSuggestion) => void)` |  | Runs after a suggestion goes into the draft. |

## ComposerSuggestion props

| Prop | Type | Default | Description |
| --- | --- | --- | --- |
| `value` (required) | `string` |  | Tells it from the others. |
| `label` (required) | `string` |  | What the list shows and what is matched against what follows the trigger: "summarize", "Ana Lima". |
| `description` | `string` |  | A quieter line beside the label: what a command does, a person's role. |
| `insert` | `string` | `the trigger, the label and a space: "@Ana Lima "` | What replaces the trigger and the typed text. |

## Anatomy

| Part | Element | Required | Description |
| --- | --- | --- | --- |
| root | `<view>` | yes | The surface, and under it the reason while disabled. |
| surface | `<view>` | yes | The one bordered box; focus turns all of its border to a 2 px accent edge. |
| attachments | `<view>` | no | What is attached, over the text. |
| start | `<view>` | no | A button that attaches: before the text, or under it at the start. |
| field | `<view>` | yes | The text's place: between the buttons, or the full width over them. |
| editor | `<textarea>` | yes | The text, named by `label`, one to five lines. |
| dictate | `<IconButton>` | no | The microphone before send, named "Dictate" or "Stop dictation". The spinner in its place is named "Recognizing speech" or, with `onCancel`, "Cancel dictation". |
| status | `<text>` | yes | A hidden line that announces "Recognizing speech" once when recognition starts. |
| send | `<IconButton>` | yes | An IconButton named by `sendLabel`, disabled while the draft is empty or dictation is active. While sending it shows a spinner or becomes Stop. |
| end | `<view>` | no | The app's `endContent` and the send button, together in its place. |
| suggestions | `<view>` | no | A trigger's list at the caret, a menu's panel; the active suggestion is marked as a hovered item is. |

## What an app may override

- `className`: classes merged after the component's own, so they win.
- Scale tokens it reads, set in the app's stylesheet under `@theme`: `--text-footnote`, `--text-body`, `--shadow-raised`, `--radius-control`, `--radius-container`.
- Color roles it paints with, set by the theme: `accent`, `accent-soft`, `line`, `line-strong`, `surface`, `surface-overlay`, `text`, `text-faint`, `text-muted`.

## Accessibility

- Pattern: none.
- Name: label.
- Description: none.
- States: disabled (from `disabled` except for stopping or canceling dictation. Send is also disabled with an empty draft or active dictation.); busy (from `recognizing` on the dictation button and `sending` on the send button unless it becomes Stop).
- Return: Sends from a hardware keyboard when dictation is idle.
- Shift and Return: Adds a line.
- Tab: From the field to the end actions and the send button.
- Up and Down arrows: With a trigger's list open, move through it.
- Return: With a trigger's list open, puts the active suggestion in the draft.
- Escape: Closes a trigger's list until the caret leaves the word.
- Press target: md 40 px.
- The field is named by `label` and the button by `sendLabel`; neither name is drawn.
- The dictation button keeps its place in the Tab order while busy, even without `onCancel`. Focus stays where it was when recognition starts.
- A draft of only spaces is not sent.

| Contrast | Pair | Minimum | Light | Dark |
| --- | --- | --- | --- | --- |

Ratios are computed from @lingxia/view/theme and rounded down.

## Guidance

- Do: Empty the draft when the message has been taken, and keep it when sending fails.
- Do: Say in `placeholder` who or what it goes to: "Message Kai".
- Do: Give `onStop` when what is sent can be stopped, such as a reply being written.
- Do: Set `dictation.status` to `listening` while recording, even when words arrive live. Use `recognizing` while processing a recording or waiting for the last words. Go straight to `idle` if all the words are in.
- Do: Insert words with `replaceRange` on the `useEditor()` handle passed as `ref`. Setting the cell while focused restarts undo and moves the caret to the end.
- Do: Give `dictation.onCancel` or set a time limit so a stalled recognizer cannot block sending. The button ignores presses for the first 500 ms of `recognizing` so a double tap on Stop cannot discard the words. On failure return to `idle` and show a Toast.
- Do: To move focus to this field from code — after a failed submit, say — give it a `useEditor()` handle as `ref` and call its `focus()`: `const ok = await actions.send(); if (!ok) field.focus();`.
- Don't: Use it for a long text with a title; that is a form with a TextArea.
- Don't: Disable it without saying why; give `disabledMessage`.

## Limits

- It shows what is attached and leaves choosing and uploading files to the app.

Related: MessageBubble, TextArea, IconButton, Token.
