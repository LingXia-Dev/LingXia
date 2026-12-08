<!-- Generated from the doc file by scripts/generate.mjs; do not edit. -->

# Composer

Where a message is written and sent. Status: preview.

```ts
import { Composer } from '@liulidesign/core/Composer';
```

Composer is one surface holding the text and its buttons. While the draft fits on one line it is a single row: attach, text, send. Past one line the text takes the full width, growing to five lines and then scrolling, and the buttons sit under it. The send button wakes when there is something to send. The keyboard's send key sends too; with a hardware keyboard Shift and Return add a line. The app sends the text and empties the draft. It sits at the bottom of a conversation, where the page keeps it above the keyboard. `endContent` puts the app's buttons before send, a model picker or a mode. `dictation` adds the standard microphone there, its name and look following `isListening`; the app's speech recognition writes into the draft. `triggers` open a list at the caret when a word starts with their character, `/` for commands or `@` for people: what follows narrows it, the arrow keys move through it and Return or a press puts the suggestion in the draft.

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
        onSubmit={({ text }) => { said.set(`Sent "${text}"`); draft.set(''); }}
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
      onSubmit={({ text, pasted }) => { sent.set(`Sent "${text}" with ${files.value.length} files and ${pasted.length} pasted`); draft.set(''); files.set([]); }}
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
        isSending={isWriting.value} onStop={() => isWriting.set(false)} data-testid="stoppable" />
    </view>
  );
}
```

### Commands and people at the caret, and a voice button

```tsx
import { useLocal } from '@lingxia/view';
import { Composer } from '@liulidesign/core/Composer';

/** An assistant's composer: `/` lists commands and `@` people at the caret, and a voice button sits before send. */
export function Triggers() {
  const draft = useLocal('');
  const said = useLocal('');
  const isListening = useLocal(false);
  return (
    <view className="gap-2">
      <Composer
        bind={draft}
        label="Message the assistant"
        placeholder="Ask anything, / for commands, @ for people"
        onSubmit={({ text }) => { said.set(`Sent "${text}"`); draft.set(''); }}
        dictation={{ isListening: isListening.value, onListeningChange: next => { isListening.set(next); said.set(next ? 'Listening' : 'Stopped listening'); } }}
        triggers={[
          {
            char: '/',
            label: 'Commands',
            items: [
              { value: 'summarize', label: 'summarize', description: 'Sum up the conversation' },
              { value: 'translate', label: 'translate', description: 'Into another language' },
              { value: 'clear', label: 'clear', description: 'Start a new conversation', insert: '' },
            ],
            onChoose: suggestion => { if (suggestion.value === 'clear') said.set('Started a new conversation'); },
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
| `bind` | `LocalText<string>` |  | A text cell (`useLocal('')`) holding the draft; its `focus()` focuses the field. Use it or `value` with `onChange`. |
| `value` | `string` |  | The draft; pass `onChange` with it. |
| `onChange` | `((value: string) => void)` |  |  |
| `triggers` | `readonly ComposerTrigger[]` |  | Lists that open at the caret when a word starts with their character, `/` or `@`: the arrow keys move through one, Return or a press puts the suggestion in the draft. They take `bind`: the suggestion goes in at the caret through the cell, as one undo step with the caret after it. |
| `onStop` | `(() => void)` |  | While sending, the send button becomes a stop button that runs this, as when a reply is being written. |
| `stopLabel` | `string` |  | The stop button's name: "Stop". Defaults to "Stop" in the page's language. |
| `ref` | `ElementHandle` |  | A `useElement()` handle on the text box: to focus it from code, as a Popover's `initialFocus`. |
| `label` (required) | `string` |  | The field\'s accessible name: "Message", "Reply to Kai". Not drawn. |
| `placeholder` | `string` |  | A hint shown while the draft is empty. |
| `onSubmit` (required) | `(message: { text: string; pasted: readonly string[]; }) => void` |  | Runs with the draft, trimmed, and the long pastes held beside it, from the send button or the keyboard\'s send key. The app sends them and empties the draft; the pastes clear themselves. |
| `longPasteLength` | `number` | `1000` | A paste at least this many characters long is held beside the draft as a block, which a press previews and a button removes. |
| `sendLabel` | `string` |  | The send button\'s name: "Send". Defaults to "Send" in the page's language. |
| `isSending` | `boolean` | `false` | The send button shows a spinner and takes no press, or becomes the stop button with `onStop`; the draft stays editable. |
| `startContent` | `Child` |  | Before the text, or under it at the start once the draft takes more than a line: an IconButton that attaches a file or a picture. |
| `endContent` | `Child` |  | Before the send button: IconButtons for a model or the mode to send in. |
| `dictation` | `ComposerDictation` |  | The standard dictation button, after `endContent`: a microphone that the app's speech recognition turns on and off. |
| `attachments` | `Child` |  | What is attached, shown inside the composer over the text: Tokens or Thumbnails, each with its own way to remove it. |
| `onAttach` | `((event: AttachEvent) => void)` |  | A pasted picture or copied files, and files dragged onto the composer from the desktop, as copies in the app's temp storage (`lx://temp/…`): the app attaches them. The surface lights while a drag is over it; a paste that brings files inserts no text. |
| `isDisabled` | `boolean` | `false` |  |
| `disabledMessage` | `string` |  | Why it is disabled, shown under the field: "Only members can reply." |
| `className` | `string` |  |  |
| `data-testid` | `string` |  | On the field; the send button gets `<testid>-send`, a trigger's list `<testid>-panel`, a suggestion `<testid>-suggestion-<value>`. |

- `bind` + `triggers` | `value` + `onChange`: props from one side only.

## ComposerTrigger props

| Prop | Type | Default | Description |
| --- | --- | --- | --- |
| `char` (required) | `string` |  | The character that opens the list at the start of a word: `/` for commands, `@` for people. |
| `label` (required) | `string` |  | Names the list for assistive tech: "Commands", "People". |
| `items` (required) | `readonly ComposerSuggestion[] \| ((query: string) => readonly ComposerSuggestion[])` |  | The suggestions, matched by label against what was typed after the trigger; or a function of that text, for a list the app narrows itself. |
| `onChoose` | `((suggestion: ComposerSuggestion) => void)` |  | Runs after a suggestion goes into the draft. |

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
| dictate | `<IconButton>` | no | With `dictation`: a microphone IconButton before send, named "Dictate" or "Stop dictation", lit in the accent while it listens. |
| send | `<IconButton>` | yes | An IconButton named by `sendLabel`; disabled while the draft is empty, loading while sending. |
| end | `<view>` | no | The app's `endContent` and the send button, together in its place. |
| suggestions | `<view>` | no | A trigger's list at the caret, a menu's panel; the active suggestion is marked as a hovered item is. |

## What an app may override

- `className`: classes merged after the recipe's, so they win.
- The recipe, `composerRecipe` from `@liulidesign/core/Composer/recipe`: the classes of each part, to style an element of your own to match. The component does not read a changed copy.
- Scale tokens it reads, set in the app's stylesheet under `@theme`: `--text-footnote`, `--text-body`, `--shadow-raised`, `--radius-control`, `--radius-container`.
- Colour roles it paints with, set by the theme pack: `accent`, `accent-soft`, `line`, `line-strong`, `surface`, `surface-overlay`, `text`, `text-faint`, `text-muted`.

## Accessibility

- Pattern: none.
- Name: label.
- Description: none.
- States: disabled (from isDisabled; the send button also while the draft is empty); busy (from isSending, on the send button, unless `onStop` makes it the stop button).
- Return: Sends, with a hardware keyboard.
- Shift and Return: Adds a line.
- Tab: From the field to the end actions and the send button.
- Up and Down arrows: With a trigger's list open, move through it.
- Return: With a trigger's list open, puts the active suggestion in the draft.
- Escape: Closes a trigger's list until the caret leaves the word.
- Press target: md 40 px.
- The field is named by `label` and the button by `sendLabel`; neither name is drawn.
- The send button is unavailable while there is nothing to send, and reports busy while sending.
- A draft of only spaces is not sent.

| Contrast | Pair | Minimum | Light | Dark |
| --- | --- | --- | --- | --- |

Ratios are computed from @lingxia/view/theme and rounded down.

## Guidance

- Do: Empty the draft when the message has been taken, and keep it when sending fails.
- Do: Say in `placeholder` who or what it goes to: "Message Kai".
- Do: Give `onStop` when what is sent can be stopped, such as a reply being written.
- Do: To move focus to this field from code — after a failed submit, say — call `focus()` on the cell it is bound to: `const ok = await actions.send(); if (!ok) draft.focus();`.
- Don't: Use it for a long text with a title; that is a form with a TextArea.
- Don't: Disable it without saying why; give `disabledMessage`.

## Limits

- It shows what is attached and leaves choosing and uploading files to the app.

Related: MessageBubble, TextArea, IconButton, Token.
