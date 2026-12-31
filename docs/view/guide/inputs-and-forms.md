# Inputs and forms

Text fields, switches, sliders and pickers: how to show them, read them and send what people filled in.
This page is a small sign-up form:

```tsx
import { useLocal } from '@lingxia/view';
import type { View } from './$types';

export function render({ actions }: View) {
  const email = useLocal('');
  const code = useLocal('');
  const plan = useLocal('basic');
  const news = useLocal(true);
  const seats = useLocal(3);
  const busy = useLocal(false);
  const field =
    'px-3 py-2 rounded-lg border border-line-strong bg-surface focus:border-accent';
  const submit = async () => {
    busy.set(true);
    try {
      await actions.signUp({
        email: email.value,
        code: code.value,
        plan: plan.value,
        news: news.value,
        seats: seats.value,
      });
    } finally {
      busy.set(false);
    }
  };
  return (
    <page className="p-4 gap-3">
      <input
        bind={email}
        aria-label="Email"
        placeholder="you@example.com"
        type="email"
        autoComplete="email"
        autoCapitalize="none"
        enterKeyHint="next"
        className={field}
      />
      <input
        bind={code}
        aria-label="Invite code"
        placeholder="6 digits"
        inputMode="numeric"
        maxLength={6}
        autoComplete="one-time-code"
        enterKeyHint="done"
        onSubmit={submit}
        className={field}
      />
      <view role="radiogroup" aria-label="Plan" className="gap-1 text-sm">
        {['basic', 'pro'].map(value => (
          <button
            key={value}
            role="radio"
            aria-checked={plan.value === value}
            onClick={() => plan.set(value)}
            className={
              plan.value === value
                ? 'p-2 rounded-lg bg-accent-soft'
                : 'p-2 rounded-lg'
            }
          >
            {value === 'basic' ? 'Basic' : 'Pro'}
          </button>
        ))}
      </view>
      <slider
        bind={seats}
        min={1}
        max={20}
        step={1}
        aria-label="Seats"
        className="text-accent"
      />
      <switch bind={news} className="text-sm">
        Product news
      </switch>
      <button
        disabled={busy.value || !email.value}
        onClick={submit}
        className="rounded-lg bg-accent-solid p-3 text-on-accent-solid
          disabled:bg-line disabled:text-muted"
      >
        {busy.value ? 'Signing up…' : `Sign up for ${seats.value} seats`}
      </button>
    </page>
  );
}
```

Its Logic, `index.ts`:

```ts
import { definePage } from '@lingxia/logic';

type SignUp = {
  email: string;
  code: string;
  plan: string;
  news: boolean;
  seats: number;
};

export default definePage({
  actions: {
    async signUp(form: SignUp) {
      if (form.code.length !== 6) throw new Error('The invite code has 6 digits');
    },
  },
});
```

There is no `<form>` element. Keep each value in a `useLocal`, check it in TypeScript, and call a Logic
action to send it. Turn the button off while the action runs, as above.

## Keep what someone enters

Give the control a `useLocal` as `bind`. It shows the value and writes every change into it:

```tsx
import { useLocal } from '@lingxia/view';

export function render() {
  const name = useLocal('');
  return (
    <page className="p-4">
      <input bind={name} aria-label="Name" className="border border-line-strong" />
    </page>
  );
}
```

If you want to store the value elsewhere, pass `value` and take the changes yourself:

| Element | Value | Callback |
| --- | --- | --- |
| `<input>`, `<textarea>` | `string` | `onChange(value, event)` |
| `<checkbox>`, `<switch>` | `boolean` | `onChange(checked)` |
| `<select>` | `string` (an option's `value`) | `onChange(value)` |
| `<slider>` | `number` | `onChange(value)` |

With neither, the control keeps its own value and still calls `onChange`. It starts at `defaultValue`.

Give a text field `border border-line-strong`. Its own look is only a `surface` fill, which has no
visible edge on a card or a sheet of the same color.

## Check what people type

With `bind`, `onChange` runs after the change is in the `useLocal`, called the *cell* below. Set the cell again to correct it. This
field takes digits only:

```tsx
import { useLocal } from '@lingxia/view';

export function render() {
  const code = useLocal('');
  return (
    <page className="p-4">
      <input bind={code} aria-label="Code"
        onChange={text => code.set(text.replace(/\D/g, ''))}
        className="border border-line-strong" />
    </page>
  );
}
```

What you take out leaves no undo step, and the caret stays where it was in the text.

`onChange` always gets the whole text. While someone types a word in Chinese or Japanese, the keyboard's
input method *composes* it, and `event.composing` is true until the word is finished. Wait for that
before you act on the text, for example with a search.

## Choose the keyboard

`type` says what the field is for, and `inputMode` picks only the keyboard:

| `type` | Gives |
| --- | --- |
| `text` | the normal keyboard |
| `password` | hidden text, and the keyboard learns nothing from it |
| `email`, `tel`, `search` | the matching keyboard; `search` is announced as a search field and draws no magnifier |
| `number` | digits with a decimal point; add `inputMode="numeric"` for digits only |
| `date`, `time` | a picker instead of a keyboard |

These props help as well:

- `autoComplete` lets the system fill in what it knows. It takes HTML's tokens, such as `username`,
  `current-password`, `new-password`, `email` and `one-time-code`.
- `autoCapitalize`: `none`, `sentences`, `words` or `characters`.
- `placeholder`: a hint while the field is empty. It does not replace the `aria-label`. Color it with
  `placeholder:text-*`.
- `maxLength`: the most characters.
- `spellCheck`: spelling suggestions on or off.
- `readOnly`: the text can be selected and copied, not changed.

## Send with the Return key

`onSubmit({ value })` runs when Return submits the field. `enterKeyHint` sets the label on that key:
`enter`, `next`, `previous`, `done`, `go`, `search` or `send`. In an `<input>`, `next` and `previous` move to the next or
previous field, and submit when there is none.

In a `<textarea>`, Return starts a new line, unless the hint is `send`, `go`, `done` or `search`. For a
chat:

```jsx
<textarea bind={draft} aria-label="Message" enterKeyHint="send" onSubmit={send} />
```

Shift+Return then starts a new line.

## Put the cursor in a field

`autoFocus` does so when the field first appears, unless another field has the focus. Later, call
`focus()` on a `useEditor()` handle that you gave the field as `ref`.

### After a server error

When the action refuses, show the error and put the cursor back:

```tsx
import { errorText, useAction, useEditor, useLocal } from '@lingxia/view';
import type { View } from './$types';

export function render({ actions }: View) {
  const password = useLocal('');
  const field = useEditor();
  const signIn = useAction(actions.signIn);
  const submit = async () => {
    if (!(await signIn.run({ password: password.value })).ok) field.focus();
  };
  return (
    <page className="p-4 gap-2">
      <input
        type="password"
        bind={password}
        ref={field}
        onSubmit={submit}
        aria-label="Password"
        className="border border-line-strong"
      />
      {signIn.error && (
        <text role="alert" className="text-sm text-danger">
          {errorText(signIn.error, 'Wrong password.')}
        </text>
      )}
    </page>
  );
}
```

To refuse, Logic throws. `run` then gives `{ ok: false, error }`:

```ts
import { definePage } from '@lingxia/logic';

export default definePage({
  actions: {
    async signIn(form: { password: string }) {
      if (form.password !== 'open sesame') throw new Error('Wrong password');
    },
  },
});
```

Decide by the action's result. `data` in the handler is still that of the old render.

## Numbers, dates and times

```tsx
import { useLocal } from '@lingxia/view';

export function render() {
  const day = useLocal('');
  const amount = useLocal('');
  return (
    <page className="p-4 gap-2">
      <input bind={day} type="date" min="2024-01-01" aria-label="Start date"
        placeholder="Start date" className="border border-line-strong" />
      <input bind={amount} type="number" min={1} max={500} step={0.5}
        aria-label="Amount" placeholder="Amount"
        className="border border-line-strong" />
    </page>
  );
}
```

With `type="number"`, `min`, `max` and `step` bring the text into range and onto a step when someone
leaves the field or submits it, and `onChange` gets the corrected text. The value stays a string, so
parse it yourself.

With `type="date"` or `type="time"`, a tap opens a picker in your theme, the same on every platform. The
value is `YYYY-MM-DD`, or `HH:MM` or `HH:MM:SS`. `min` and `max` take the same form. `disabledDays` grays
out days: `{ weekdays, dates }`, where weekday 1 is Monday and 7 is Sunday.

To open the picker from a button of your own, call `showPicker()` on the field's `useEditor()` handle.

## Checkbox and switch

`<switch>` takes its label as text. `<checkbox>` can hold text, icons, images and layout. All of it can
be pressed and is part of the name. With content, a checkbox draws no box, so show the state yourself
from its value. Without visible text, give either an `aria-label`.

For a checkbox over a group that is only partly chosen, set `indeterminate`. It draws a dash, and a
screen reader says "mixed". A press calls `onChange(true)`. Clear `indeterminate` yourself when all or
none are chosen.

Change the look of a switch by its parts, `track:` and `thumb:`. `checked:` before a part applies while
it is on:

```tsx
import { useLocal } from '@lingxia/view';

export function render() {
  const wifi = useLocal(true);
  return (
    <switch
      bind={wifi}
      className="track:w-11 track:h-6 checked:track:bg-success thumb:size-5
        active:thumb:w-6"
    >
      Wi-Fi
    </switch>
  );
}
```

## Let people choose one

**From a few that all show**, use radio buttons: a `<view role="radiogroup" aria-label>` with
`<button role="radio" aria-checked>` in it, as in the first example. You draw the mark. The arrow keys
move between the choices.

**From a longer list**, use `<select>`. It opens a list under the field, or a sheet from the bottom on
touch:

```jsx
<select bind={country} aria-label="Country" options={[
  { value: 'at', label: 'Austria', group: 'Europe' },
  { value: 'jp', label: 'Japan', group: 'Asia' },
]} />
```

It takes 1 to 64 options, each `{ value, label, disabled?, group? }`. Keep the options of one `group`
next to each other; they are listed under that heading. A `<select>` draws no arrow of its own. Place one
in the padding at its end.

## Slider

`<slider>` takes `min` (0), `max` (100) and `step` (1), and needs an `aria-label`. The value snaps to
`step`. `text-*` sets its color. Give it an `aria-valuetext` when the bare number says little:

```tsx
import { useLocal } from '@lingxia/view';

export function render() {
  const at = useLocal(80);
  return (
    <slider
      bind={at}
      max={185}
      bufferedValue={120}
      aria-label="Seek"
      aria-valuetext="1:20 of 3:05"
      className="track:h-[3px] active:track:h-[5px] thumb:size-0 active:thumb:size-3
        focus-visible:thumb:size-3 focus-visible:thumb:ring-2"
    />
  );
}
```

`bufferedValue` draws a second range behind the value, such as what a video has loaded.

Use `onChange` for what follows the thumb, and `onChangeEnd(value)` to save or fetch: it runs once, when
the finger lifts, or at once for a key or a screen reader's step.

### Two thumbs

`values` makes a range with two thumbs. `onChange` and `onChangeEnd` take both:

```tsx
import { useLocal } from '@lingxia/view';

export function render() {
  const price = useLocal<readonly [number, number]>([20, 60]);
  return (
    <slider values={price.value} onChange={price.set} step={5} aria-label="Price"
      thumbLabels={['From', 'To']}
      className="w-full text-accent thumb:size-5" />
  );
}
```

`aria-label` names the pair and `thumbLabels` each thumb.

## Show more on request

For a part that opens and closes, use a `<button>` with `aria-expanded`, and render the rest only while
open. A screen reader then says whether it is open:

```tsx
import { useLocal } from '@lingxia/view';

export function render() {
  const open = useLocal(true);
  return (
    <page className="p-4 gap-2">
      <button aria-expanded={open.value} onClick={() => open.set(!open.value)}
        className="py-2">
        <text className="text-sm font-semibold">Open-source licenses</text>
      </button>
      {open.value && <text className="text-sm text-muted">MIT, Apache-2.0</text>}
    </page>
  );
}
```

## Details

### Values and binding

- `bind` with `value` or `defaultValue` is refused. The cell must be mounted in the current render and
  hold the control's type (`VIEW_INPUT`, `VIEW_CHECK`, `VIEW_SLIDER`).
- An unbound control starts at `defaultValue`, applied once, or else empty, unchecked, at `min` or with
  nothing chosen.
- `checked:` and `has-checked:` styles follow the control's state, whether it is bound, set, or only given a default.
- A `<scroll>` that snaps and a `drag` element take `snapBind`, a cell with a number, or `snapIndex` with
  `onSnapIndexChange(index)`.
- `focus:` styles change a focused field's paint only. Focus stays with a field when the page moves it,
  and ends when it is disabled or removed.
- `text-balance`, `text-pretty` and `text-wrap` are refused on a text field, and one around it has no effect: its
  lines must not move while typing.
- `select-*` classes (`userSelect`) are refused on a text field: its text can always be selected.
- A `<textarea>` is 120 px high until you size it. It breaks a word longer than its line onto the next, unless
  `overflow-wrap` is `normal`.
- `onFocus(event)` and `onBlur(event)` say that the caret came or left. `event.focusVisible` is always
  true for a text field. `event.relatedId` is the `id` of the element that focus went to or came from,
  when it moved straight between two. Pressing a button does not take the focus from a field. Moving to
  another field blurs the first one before. A `<select>` has both as well.

### While an input method composes

- When the word is finished or canceled, one change comes with `composing: false`, even if the text is
  the same. When someone leaves the field, it comes before `onBlur`.
- A new value from the page ends the composition without a call. So does disabling or removing the field.
- The field keeps the text on screen meanwhile. The last change offers it again, for you to accept or
  refuse.
- Number, date and time fields always say `composing: false`.

### Correcting the text

- Text that you rewrote, such as capitals or groups of digits, is one undo step with the typing that
  caused it.
- A field with `value` keeps what is typed when `value` does not change, since a value from Logic may
  still be on its way. To refuse typing, use `bind`.
- `set()` on a bound cell while the field has the focus starts a new undo history. `replaceRange` does
  not, and works with `bind`, `value` and `defaultValue`.

### Keyboard props

- `inputMode` takes `text`, `numeric` (digits), `decimal` (digits and the separator of the language),
  `tel` and `email`. With `type="number"`, only `numeric` and `decimal`. It does not go with `search`,
  `date` or `time`.
- `maxLength` is 1 to 65536 in UTF-16 units, as JavaScript counts. Longer input is cut; text that was
  there stays.
- `autoCapitalize` also takes `off` and `on`, for `none` and `sentences`.
- A `readOnly` field takes focus but raises no keyboard. A date or time field opens no picker.
- Saved passwords need `webCredentials.hosts` in `lingxia.yaml`.
- The system may offer to save a password when the last field with a token other than `on` or `off`
  leaves the page, or when the page closes, not when you submit. So disable the fields while you submit
  and do not remove them. Give each step of a longer form its own `key`.
- On HarmonyOS, `username`, `current-password` and `new-password` fields are typed into through the
  system's own box. Letters typed right after an Enter that moves the focus stay in that field.

### Moving the focus

- Call `focus()` in a `keys` or `onSubmit` handler before the first `await`. What is typed right after
  the key then goes to the field that the render focused.
- With another `enterKeyHint` or none, Return in a `<textarea>` breaks the line.

### Hearing a key before the field

`keys` is a map from a key to a handler that runs before the field reacts:

```jsx
<input
  aria-label="City"
  keys={{ ArrowDown: event => { event.preventDefault(); next(); } }}
/>
```

- It takes `ArrowUp`, `ArrowDown`, `ArrowLeft`, `ArrowRight`, `Shift+ArrowUp`, `Shift+ArrowDown`,
  `Enter`, `Shift+Enter`, `Escape`, `Home`, `End`, `PageUp`, `PageDown`, `Backspace`, `Delete`, `Tab`,
  `Shift+Tab` and chords such as `Mod+Enter`.
- `event.preventDefault()` stops what the key usually does. `event.selection` says where it arrived.
- Read cells in the handler, not values from the render: several keys can come before one render.
- List `Enter` to give Return another meaning, such as taking a suggestion. Every keyboard offers it
  first, whatever its label says.
- An input method has its keys first. A Return that ends a word is not heard. One that it lets pass is
  heard once the word is in the text.

When a text is made of several fields, `event.edge` tells you that the caret cannot go further in this
one, so that you can move on to the next:

```tsx
import { useEditor, useLocal } from '@lingxia/view';

export function render() {
  const first = useEditor();
  const second = useEditor();
  const upper = useLocal('The tide goes out');
  const lower = useLocal('and leaves the boats.');
  return (
    <page className="p-4 gap-2">
      <textarea
        ref={first}
        bind={upper}
        aria-label="First verse"
        className="border border-line-strong"
        keys={{
          ArrowDown: event => {
            if (event.edge) {
              event.preventDefault();
              second.focus();
            }
          },
          ArrowRight: () => second.focus(),
        }}
      />
      <textarea
        ref={second}
        bind={lower}
        aria-label="Second verse"
        className="border border-line-strong"
        keys={{
          ArrowUp: event => {
            if (event.edge) {
              event.preventDefault();
              first.focus();
            }
          },
          ArrowLeft: () => first.focus(),
        }}
      />
    </page>
  );
}
```

- **`Backspace` and `Delete`**, also by word or line, are heard when nothing is selected and nothing is left to
  delete that way. They always have an `edge`. If you do not prevent them, nothing happens.
- **`ArrowLeft` and `ArrowRight`** are heard when nothing is selected and the caret cannot go further that way.
  They always have an `edge`. If you do not prevent them, nothing happens.
- **`ArrowUp` and `ArrowDown`** are heard on every line. They have an `edge` on the first line for Up and the
  last for Down, as drawn. If you do not prevent them, the caret moves one line; from the outer line it does what
  it does without `keys`.
- **`Shift+ArrowUp` and `Shift+ArrowDown`** are the same for the moving end of the selection, and extend it.
- **All other keys** are always heard and have no `edge`. If you do not prevent them, they do what they do
  without `keys`.

`edge` is `start` for what comes before the field in reading order, and `end` for what comes after. In a
left-to-right paragraph `ArrowLeft` says `start`, in a right-to-left one `end`. In an empty field it
follows the key in the same way.

### Styled text and paste

A `<textarea>` can show its own text in different styles, as a Markdown editor does. Its children are the
text cut into pieces, some in a `<span>`:

```tsx
import { useEditor, useLocal, useRef } from '@lingxia/view';

export function render() {
  const note = useLocal('Ship **today**');
  const editor = useEditor();
  const selection = useRef({ start: 0, end: 0 });
  const bold = () => {
    const { start, end } = selection.current;
    editor.replaceRange(start, end, `**${note.value.slice(start, end)}**`);
  };
  return (
    <page className="p-4 gap-2">
      <button
        keepFocus
        onClick={bold}
        className="self-start rounded-lg bg-surface-sunken px-3 py-1 font-bold"
      >
        B
      </button>
      <textarea
        bind={note}
        ref={editor}
        aria-label="Note"
        className="border border-line-strong"
        onSelectionChange={({ start, end }) => {
          selection.current = { start, end };
        }}
      >
        {note.value.split(/(\*\*[^*]+\*\*)/).map((part, i) =>
          /^\*\*[^*]+\*\*$/.test(part) ? (
            <span key={i} className="font-bold">
              <span shorthand className="text-muted">
                **
              </span>
              {part.slice(2, -2)}
              <span shorthand className="text-muted">
                **
              </span>
            </span>
          ) : (
            part
          ),
        )}
      </textarea>
    </page>
  );
}
```

- Together, the pieces must be exactly the value. They change how it is drawn, never what it is. Make
  them in render from the current value; pieces of an older one fail with `VIEW_PROP`.
- A `<span shorthand>` shows only while the selection touches its group, as the `**` here.
- `onSelectionChange` gives the `start` and `end` of the selection, as `value.slice` counts.
- `replaceRange(start, end, text)` on the handle edits as if it were typed, in one undo step.
  `setSelection(start, end)` selects.
- `keepFocus` on a button leaves the field as it is while you press it: caret, selection and keyboard
  stay.

An `<input>` can show styled pieces too, when its type is `text`, `search`, `email` or `tel`. Events,
positions and undo always refer to the value. `onSelectionChange` comes at most once a frame, and also
says where the caret and the selected lines show.

To change what a paste puts in, use `onPaste`:

```jsx
onPaste={event => {
  if (!event.html) return;
  event.preventDefault();
  editor.replaceRange(event.selection.start, event.selection.end, toMarkdown(event.html));
}}
```

`event.text` is the plain text, `event.html` the formatted source, and `event.files` pasted pictures and
files, as copies at `lx://temp/…`. Without `preventDefault()`, the plain text goes in. Call it before any
`await`.

- Android, HarmonyOS, macOS and Windows paste pictures and files, iOS pictures.
- Text and `html` come up to 2 MiB each. `omitted` names what was larger, or too much for one paste
  together. When it has `"text"`, `text` is empty.
- No field inserts more than 64 KiB of text by itself. Then, and when `text` was too large, nothing is
  inserted and the selection stays, unless you prevent the paste and do it.
- `text` is also empty when the source gave only `html` or files. The field then stays as it is.

### An undo of your own

`onUndo` and `onRedo` run when someone undoes or redoes in the field, by a key, a menu, the selection bar
or a gesture. The field then takes back its own typing. If you keep your own steps, prevent both:

```tsx
import { useLocal } from '@lingxia/view';

export function render() {
  const text = useLocal('');
  const steps = useLocal(['']);
  const at = useLocal(0);
  const move = (index: number) => {
    if (index < 0 || index >= steps.value.length) return;
    at.set(index);
    text.set(steps.value[index]);
  };
  return (
    <page className="p-4 gap-2">
      <textarea
        value={text.value}
        onChange={(value, event) => {
          text.set(value);
          if (event.composing || value === steps.value[at.value]) return;
          steps.set([...steps.value.slice(0, at.value + 1), value]);
          at.set(at.value + 1);
        }}
        aria-label="Note"
        canUndo={at.value > 0}
        onUndo={event => { event.preventDefault(); move(at.value - 1); }}
        canRedo={at.value + 1 < steps.value.length}
        onRedo={event => { event.preventDefault(); move(at.value + 1); }}
        className="border border-line-strong"
      />
    </page>
  );
}
```

- Take every undo, or say exactly which ones you leave to the field.
- Set the text on every change, but record a step only when `event.composing` is false. A composed word
  is then one step and a canceled word none. While an input method composes, the field takes back the
  composition and does not call you.
- If the handler throws, the field does nothing. A rejection comes too late for that, so an `async`
  handler calls `event.preventDefault()` before anything that may fail.
- `canUndo` and `canRedo` say whether the menus offer the command. A key always reaches the handler, so
  it must cope with nothing to undo.
- A password field hears both. In a read-only field, undo belongs to the page:
  [`useKeyCommand('Mod+Z', …)`](interaction.md#key-commands), as when nothing has the focus.

### Copy and cut of your own

`onCopy` and `onCut` run when someone copies or cuts in the field. Call `copy()` there to put something
else on the clipboard. You do not need `preventDefault()`:

```tsx
import { copy, useLocal } from '@lingxia/view';
import type { EditorCommandEvent } from '@lingxia/view';

export function render() {
  const text = useLocal('Two eggs, one lemon');
  const failed = useLocal(false);
  const withFormat = ({ selection }: EditorCommandEvent) => {
    const picked = text.value.slice(selection.start, selection.end);
    if (!picked) return;
    const html = `<em>${picked.replace(/&/g, '&amp;').replace(/</g, '&lt;')}</em>`;
    copy({ text: picked, html }).catch(() => failed.set(true));
  };
  return (
    <page className="p-4 gap-2">
      <textarea bind={text} onCopy={withFormat} onCut={withFormat}
        aria-label="Recipe" className="border border-line-strong" />
      {failed.value ? <text>The clipboard did not take it.</text> : null}
    </page>
  );
}
```

| The handler | Clipboard | After a cut |
| --- | --- | --- |
| does nothing | the selected text | that text is removed |
| calls `copy(x)` | `x` | the selected text is removed |
| prevents and calls `copy(x)` | `x` | nothing is removed |
| prevents | unchanged | nothing is removed |

- Call `copy` before the first `await`.
- A cut removes exactly the text it copied, once the clipboard has it. What is typed meanwhile waits. If
  the clipboard refuses or `onCut` throws, nothing is removed.
- If you prevent a cut, removing is up to you. Typing goes on while you await `copy`, so remove only what
  you copied.
- `canCopy` says whether the menus offer the Copy and Cut that you handle. Without it, and for one you do
  not handle, they do while something is selected. A key always reaches the handler, so it must cope with
  nothing to copy.
- A password field hears neither. A read-only field hears copy.

### Select all of your own

`onSelectAll` runs when someone selects all, also in a read-only field. The field then selects its text.
If your fields are parts of one document, prevent that and pick the whole document:

```tsx
import { useLocal } from '@lingxia/view';

export function render() {
  const title = useLocal('Trip');
  const notes = useLocal('Pack on Friday');
  const isAllPicked = useLocal(false);
  const pickAll = (event: { preventDefault(): void }) => {
    event.preventDefault();
    isAllPicked.set(true);
  };
  return (
    <page className="p-4 gap-2">
      <input
        bind={title}
        onSelectAll={pickAll}
        aria-label="Title"
        className="border border-line-strong"
      />
      <textarea
        bind={notes}
        onSelectAll={pickAll}
        aria-label="Notes"
        className="border border-line-strong"
      />
      {isAllPicked.value ? (
        <button
          onClick={() => {
            title.set('');
            notes.set('');
            isAllPicked.set(false);
          }}
        >
          <text>Clear all</text>
        </button>
      ) : null}
    </page>
  );
}
```

### Number, date and time

`min`, `max` or `step` on another type, or `step` on a date, is refused:

```tsx error VIEW_INPUT
export function render() {
  return <page><input type="text" min={1} aria-label="Count" /></page>;
}
```

- The picker is a popover under the field with a mouse or trackpad. On touch it is a sheet from the
  bottom with Cancel, a title and Done; a tap picks, and Done commits.
- The date picker shows a month. Weeks start on `env.firstWeekday`. Today and the value are marked, and
  days outside `min` and `max` are gray. Arrows move by day and week, Page Up and Page Down by month,
  Return picks and Escape cancels. Digits typed in the order of the language jump to a date: 12232026 in
  en-US.
- The time picker has columns for hours and minutes, and AM/PM when `env.hourCycle` is `h12`. `step`, in
  seconds, sets the minutes offered. Under 60, there is a column for seconds. Typed digits fill `HH:MM`.
- Names of months and days follow `env.language`.
- A choice runs `onChange`, then `onSubmit`, as typing and Return would.
- `showPicker()` does nothing while the field is disabled or read-only. On another kind of field it warns
  in development.
- A test can `fill` the field directly.

### Checkbox, switch and select

- Changes of a switch's parts take 150 ms. The thumb rests evenly inside the track, and the label makes
  room for the track. The track comes after the label; `trackPlacement="start"` puts it before, in
  reading direction. The whole row can be pressed either way.
- A disabled switch or checkbox that is on keeps its color at reduced strength.
- To center the content of one, use `my-auto` or `self-center` on it. `grow` would take the free space
  first.
- `indeterminate:` styles a checkbox in that state. A `menuitemcheckbox` item says the same with
  `aria-checked="mixed"`.
- A radio group is one Tab stop.
- In a `<select>`, the arrow keys change the choice, and typing jumps to a label. Tests use
  `locator.selectOption(valueOrLabel)`. A screen reader hears a group's name.

### Slider parts and size

- Its parts are `track:`, `range:`, `secondary:` and `thumb:`, with a state in front when needed. Changes
  take 150 ms. The thumb follows the value directly.
- What a finger can hit is the slider's box, however small the thumb looks. `thumb:size-0` can still be
  dragged.
- The track ends inside the padding by half of the thumb at its widest. The thumb's center therefore
  travels less than the box is wide: a press at 90 % of the box is past 90 % of the range, and may land
  on the last step.
- With two thumbs, a press moves the nearer one, and they stop at each other. A screen reader meets two
  sliders in a group, and Tab stops on each. The arrow keys move the focused thumb.
- Classes that place and size a two-thumb slider, such as `w-*`, `h-*`, margins and a background, apply
  to the pair as one box. Parts, states, padding and the color apply to both thumbs.
- A two-thumb slider takes `values` with `onChange`, or `bind` with a `useLocal` of `[low, high]`. It has
  no `value`, `bufferedValue` or `aria-valuetext`.
