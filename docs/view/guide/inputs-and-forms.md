# Inputs and forms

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
  const field = 'px-3 py-2 rounded-lg border border-line-strong bg-surface text-sm focus:border-accent';
  const submit = async () => {
    busy.set(true);
    try { await actions.signUp({ email: email.value, code: code.value, plan: plan.value, news: news.value, seats: seats.value }); }
    finally { busy.set(false); }
  };
  return (
    <page className="p-4 gap-3">
      <input bind={email} aria-label="Email" placeholder="you@example.com" type="email"
        autoComplete="email" autoCapitalize="none" enterKeyHint="next" className={field} />
      <input bind={code} aria-label="Invite code" placeholder="6 digits" inputMode="numeric"
        maxLength={6} autoComplete="one-time-code" enterKeyHint="done" onSubmit={submit} className={field} />
      <view role="radiogroup" aria-label="Plan" className="gap-1 text-sm">
        {['basic', 'pro'].map(value => (
          <button key={value} role="radio" aria-checked={plan.value === value} onClick={() => plan.set(value)}
            className={plan.value === value ? 'p-2 rounded-lg bg-accent-soft' : 'p-2 rounded-lg'}>{value === 'basic' ? 'Basic' : 'Pro'}</button>
        ))}
      </view>
      <slider bind={seats} min={1} max={20} step={1} aria-label="Seats" className="text-accent" />
      <switch bind={news} className="text-sm">Product news</switch>
      <button disabled={busy.value || !email.value} onClick={submit}
        className="rounded-lg bg-accent-solid p-3 text-on-accent-solid disabled:bg-line disabled:text-muted">
        {busy.value ? 'Signing up…' : `Sign up for ${seats.value} seats`}
      </button>
    </page>
  );
}
```

Its Logic, `index.ts`:

```ts
import { definePage } from '@lingxia/logic';

type SignUp = { email: string; code: string; plan: string; news: boolean; seats: number };

export default definePage({
  actions: {
    async signUp(form: SignUp) {
      if (form.code.length !== 6) throw new Error('The invite code has 6 digits');
    },
  },
});
```

## Binding

A control holds its value one of three ways. Bind a `useLocal` cell of the right type:

```tsx
import { useLocal } from '@lingxia/view';

export function render() {
  const name = useLocal('');
  return <page className="p-4"><input bind={name} aria-label="Name" className="border border-line-strong" /></page>;
}
```

or pass `value` and the change callback, and store the value yourself:

| Element | Value | Callback |
| --- | --- | --- |
| `<input>`, `<textarea>` | `string` | `onChange(text)` |
| `<checkbox>`, `<switch>` | `boolean` | `onChange(checked)` |
| `<select>` | `string` (an option's `value`) | `onChange(value)` |
| `<slider>` | `number` | `onChange(value)` |

or pass neither, and the control keeps its own state and still reports each change to its callbacks.
It starts at `defaultValue`, applied once, else empty, unchecked, at `min` or with nothing chosen.
`checked:` and `has-checked:` styles follow its state either way.

`<scroll>` snapping and `drag` take `snapBind` (a `number` cell) or `snapIndex` with `onSnapIndexChange(index)`. `bind` with `value` or `defaultValue` is refused. A `bind` cell must be mounted in the current render and
hold the control's type (`VIEW_INPUT`, `VIEW_CHECK`, `VIEW_SLIDER`).

`onChange` receives every value change, as DOM `input` events do, including while an input method
is composing (pinyin, kana, a swipe-typed word, or any word on keyboards that compose as you type):
the value holds the composed text and the composition stays open for the input method. Leaving the
editor finishes the composition, so the last composed text is the value.

With `bind`, an editor shows what `onChange` leaves in the cell. Setting the cell back refuses the typing:

```tsx
import { useLocal } from '@lingxia/view';

export function render() {
  const code = useLocal('');
  return (
    <page className="p-4">
      <input bind={code} aria-label="Code" onChange={text => code.set(text.replace(/\D/g, ''))} className="border border-line-strong" />
    </page>
  );
}
```

Refused typing leaves no undo step; a text the page rewrote (capitals, digit groups) is one step with
the typing that caused it, and the caret stays behind the character it stood behind. While an input
method composes, the field takes the cell's text when the composition ends. An editor with `value`
keeps what is typed when `value` does not change, since a value from Logic may still be on its way; to
refuse typing, use `bind`.

## Editors

| Prop | Applies to | Effect |
| --- | --- | --- |
| `placeholder` | all | hint text; color it with `placeholder:text-*` |
| `type` | `input` | `text`, `password` (masked, no learning), `email`, `number` (a keyboard with a decimal point; `inputMode="numeric"` for digits only), `tel`, `search`, `date`, `time` |
| `inputMode` | `input`, `textarea` | keyboard only: `text`, `numeric` (digits), `decimal` (digits and the locale's separator), `tel`, `email`; with `type="number"` only `numeric`/`decimal`, not with `search`/`date`/`time` |
| `maxLength` | all | 1–65536 UTF-16 units; insertions are cut, existing text is kept |
| `autoComplete` | all | HTML autocomplete token for the system autofill and password manager (`username`, `current-password`, `new-password`, `email`, `one-time-code`, …); saved passwords need `webCredentials.hosts` in `lingxia.yaml`. The system may offer to save once the last field with a token other than `on`/`off` leaves the page, or the page closes, not on submit: while submitting, disable the fields rather than take them away, and give each step of a multi-step form its own `key` |
| `enterKeyHint` | all | the label of the keyboard's action key |
| `autoCapitalize` | all | `none`, `sentences`, `words`, `characters` (`off`/`on` are `none`/`sentences`) |
| `spellCheck` | all | spelling suggestions on or off |
| `autoFocus` | all | focus when it first appears |
| `onSubmit({ value })` | all | the keyboard's action key, or Enter on a single-line editor |
| `readOnly` | all | takes focus and a selection, so its text can be copied; takes no edits and raises no keyboard, and a date or time field opens no picker |
| `keys={{ ArrowUp, ArrowDown, ArrowLeft, ArrowRight, 'Shift+ArrowUp', 'Shift+ArrowDown', Enter, 'Shift+Enter', Escape, Home, End, PageUp, PageDown, Backspace, Delete, Tab, 'Shift+Tab', 'Mod+Enter', … }}` | all | the listed keys, and any `useKeyCommand` chord, call the page first while the caret stays in the text. Unless the handler calls `event.preventDefault()`, a listed key does exactly what it does when it is not listed: the caret moves, Tab moves on, Escape closes the topmost overlay, a chord goes on to `useKeyCommand`. A chat input's Enter that sends must call it, or it also breaks the line. `event.selection` is where the key arrived, and `event.edge` says that the field has nothing left for it (below). Read cells in the handler, not values from the render: several keys can arrive before one render. An input method that is composing keeps every key; `Shift+Enter`, `Mod+Enter` and the arrow keys arrive from hardware keyboards and automation |
| `onFocus(e)`, `onBlur(e)` | all | the caret enters or leaves the editor (`e.focusVisible` is always true); pressing a button does not blur it, moving to another editor blurs it first; `e.relatedId` is the `id` of the element focus went to or came from, when it moved straight between two |

Every action key calls `onSubmit`: `enterKeyHint` chooses its label, and focus does not move to the
next field on its own. On a `<textarea>`, `enterKeyHint` `send`, `go`, `done` or `search` makes Return
submit (Shift+Return inserts a newline); otherwise Return inserts a newline. `autoFocus` places focus on mount while no other
editor has it; call the `focus()` of `useEditor()` to take it from one. A `keys` or `onSubmit` handler
that moves the focus does it before its first `await`: what is typed behind the key waits only until there.

A text of several fields, such as blocks or cells, leaves one for the next at its edge:

```tsx
import { useEditor, useLocal } from '@lingxia/view';

export function render() {
  const first = useEditor();
  const second = useEditor();
  const upper = useLocal('The tide goes out');
  const lower = useLocal('and leaves the boats.');
  return (
    <page className="p-4 gap-2">
      <textarea ref={first} bind={upper} aria-label="First verse" className="border border-line-strong" keys={{
        ArrowDown: event => { if (event.edge) { event.preventDefault(); second.focus(); } },
        ArrowRight: () => second.focus(),
      }} />
      <textarea ref={second} bind={lower} aria-label="Second verse" className="border border-line-strong" keys={{
        ArrowUp: event => { if (event.edge) { event.preventDefault(); first.focus(); } },
        ArrowLeft: () => first.focus(),
      }} />
    </page>
  );
}
```

| Key | Heard | `edge` | Unprevented |
| --- | --- | --- | --- |
| `Backspace`, `Delete`, also by word or line | nothing selected and nothing left to delete that way | always | nothing |
| `ArrowLeft`, `ArrowRight` | nothing selected and the caret cannot go further that way | always | nothing |
| `ArrowUp`, `ArrowDown` | on every line | on the first line for Up, the last for Down, as drawn | one line; from the outer line as unlisted |
| `Shift+ArrowUp`, `Shift+ArrowDown` | on every line | the same, for the moving end | extends the selection the same way |
| all others | always | none | as unlisted |

`start` leads to what is before the field in reading order, `end` to what is after: in a left-to-right
paragraph `ArrowLeft` says `start`, in a right-to-left one `end`. In an empty field `edge` follows the key in
the same way.

On HarmonyOS an input whose `autoComplete` is `username`, `current-password` or `new-password` is
typed into through the system's own box: letters typed right behind an Enter that moves the focus
stay in that field.

### After a server error

Refocus the field when the action refuses: await it in the handler, then `focus()` the editor's
`useEditor()` handle and show the error. The action's result decides; `data` in the handler is the old render's.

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
      <input type="password" bind={password} ref={field} onSubmit={submit} aria-label="Password" className="border border-line-strong" />
      {signIn.error && <text role="alert" className="text-sm text-danger">{errorText(signIn.error, 'Wrong password.')}</text>}
    </page>
  );
}
```

A refusal is a thrown error, which `run` resolves as `{ ok: false, error }`:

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

`<input type="search">` has the search keyboard and reads as a search field; it draws no magnifier. `<textarea>` is 120 px tall until sized, and cuts a word longer than its line unless `overflow-wrap` says `normal`.

A field needs `border border-line-strong`: of its own it has only a `surface` fill, which on a ground of the same
color, such as a card or a sheet, shows no edge.

`focus:` styles a focused editor (paint only). Focus follows the editor across reorders and ends when it
is disabled or removed. `userSelect` (`select-*`) is refused on editors: they always select their own text.

## Styled text and paste

The children of a `<textarea>` (and of an `<input>` of type `text`, `search`, `email` or `tel`) are
runs over its value: strings and `<span>`s whose text, in order, is exactly the value. They change how
the value is drawn, never what it is; events, offsets and undo stay in the value. Derive them in
render from the same value: runs from an older value fail with `VIEW_PROP`. A `<span shorthand>` shows
only while the selection touches its group, as markup characters do in a Markdown editor.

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
      <button keepFocus onClick={bold} className="self-start rounded-lg bg-surface-sunken px-3 py-1 font-bold">B</button>
      <textarea bind={note} ref={editor} aria-label="Note" className="border border-line-strong" onSelectionChange={({ start, end }) => { selection.current = { start, end }; }}>
        {note.value.split(/(\*\*[^*]+\*\*)/).map((part, i) => /^\*\*[^*]+\*\*$/.test(part)
          ? <span key={i} className="font-bold"><span shorthand className="text-muted">**</span>{part.slice(2, -2)}<span shorthand className="text-muted">**</span></span>
          : part)}
      </textarea>
    </page>
  );
}
```

- `onSelectionChange` reports `start` and `end` (UTF-16 offsets, as `value.slice` reads them) at
  most once a frame, with where the caret and selected lines show.
- An editor's `useEditor()` handle, given as `ref`, selects with `setSelection(start, end)` and edits
  with `replaceRange(start, end, text)` as typing would, whether `bind`, `value` with `onChange` or
  `defaultValue` holds the text: on a focused editor it is one undo step. A bound cell's `set()` while
  it is focused starts a new undo history.
- `keepFocus` on a `<button>` leaves the editor editing while it is pressed: caret, selection and
  keyboard stay, as a format bar needs.
- `onPaste(event)` hears a paste before anything is inserted: `text`, the source's `html`, and
  pasted pictures or files as `lx://temp/…` copies in `files`. Call `event.preventDefault()` before
  any `await` and insert your own result with the handle's `replaceRange(event.selection.start,
  event.selection.end, …)`; otherwise the plain text goes in. Android, HarmonyOS, macOS and
  Windows paste pictures and files, iOS pictures. Text and `html` come up to
  2 MiB each; `omitted` names what was larger, or too much for one paste together. With `"text"` in it, `text` is `''`; not prevented,
  nothing is inserted and the selection stays, as with text over 64 KiB, which no field inserts by itself.
  `text` is `''` too when the source gave only `html` or files, and the field then stays as it is.

### An undo of your own

`onUndo` and `onRedo` hear undo and redo in the field, from a key, a menu, the selection bar or a
gesture. Unprevented, the field takes back its own typing; a page that keeps its own steps prevents both:

```tsx
import { useLocal } from '@lingxia/view';

export function render() {
  const text = useLocal('');
  const past = useLocal<string[]>([]);
  const next = useLocal<string[]>([]);
  return (
    <page className="p-4 gap-2">
      <textarea
        value={text.value}
        onChange={value => { past.set([...past.value, text.value]); next.set([]); text.set(value); }}
        aria-label="Note"
        canUndo={past.value.length > 0}
        onUndo={event => {
          event.preventDefault();
          const last = past.value[past.value.length - 1];
          if (last === undefined) return;
          past.set(past.value.slice(0, -1));
          next.set([...next.value, text.value]);
          text.set(last);
        }}
        canRedo={next.value.length > 0}
        onRedo={event => {
          event.preventDefault();
          const last = next.value[next.value.length - 1];
          if (last === undefined) return;
          next.set(next.value.slice(0, -1));
          past.set([...past.value, text.value]);
          text.set(last);
        }}
        className="border border-line-strong"
      />
    </page>
  );
}
```

- Take every undo, or say exactly which you leave to the field. While an input method composes, the
  field takes back the composition and the handler is not called. If the handler throws, the field does
  nothing. A rejection comes too late for that: an `async` handler calls `event.preventDefault()` before
  anything that may fail.
- `onChange` also brings what an input method is still composing, so the history above can step back
  into half-typed pinyin or kana. The field's own history keeps only the finished text.
- `canUndo` and `canRedo` say whether the menus offer the command, grayed or left out. A key press always
  reaches the handler, so the handler copes with nothing to undo.
- A password field hears undo and redo. In a read-only field undo is the page's:
  [`useKeyCommand('Mod+Z', …)`](interaction.md#key-commands), as with nothing focused.

### Copy and cut of your own

`onCopy` and `onCut` hear copy and cut in the field, from a key, a menu or the selection bar. `copy()` in
the handler takes the place of the selected text, without `preventDefault()`:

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
      <textarea bind={text} onCopy={withFormat} onCut={withFormat} aria-label="Recipe" className="border border-line-strong" />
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
- A cut removes exactly the text it copied, once the clipboard has it. Input that arrives meanwhile waits
  behind it. If the clipboard refuses, or `onCut` throws, nothing is removed.
- Once prevented, the cut is yours: input goes on while you await `copy`, so remove only what you copied.
- `canCopy` says whether the menus offer the Copy and Cut you handle; left out, and for the one you do not
  handle, they do while something is selected. A key press always reaches the handler, so the handler
  copes with nothing to copy.
- A password field hears no copy or cut. A read-only field hears copy.

### Select all of your own

`onSelectAll` hears select all in the field, from a key, a menu or the selection bar, in a read-only field
too. Unprevented, the field selects its text. A page whose fields are parts of one document prevents it and
picks the whole document:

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
      <input bind={title} onSelectAll={pickAll} aria-label="Title" className="border border-line-strong" />
      <textarea bind={notes} onSelectAll={pickAll} aria-label="Notes" className="border border-line-strong" />
      {isAllPicked.value ? <button onClick={() => { title.set(''); notes.set(''); isAllPicked.set(false); }}><text>Clear all</text></button> : null}
    </page>
  );
}
```

## Numbers, dates and times

With `type="number"`, `min`, `max` and `step` clamp and snap the text when the editor blurs or
submits, and the corrected text is reported through `onChange`. The value stays a string; parse it yourself.

With `type="date"` or `type="time"`, tapping the input opens the View's own picker instead of a
keyboard, drawn in the theme's roles and the same on every platform: a popover under the field with a
mouse or trackpad, on touch a bottom sheet with Cancel, a title and Done along its top, where a tap picks and Done commits. The date picker shows a month (weeks
start on `env.firstWeekday`), marks today and the value, and grays days outside `min`/`max` and those
`disabledDays` names (`{ weekdays, dates }`, a weekday 1 = Monday … 7 = Sunday); arrows move by day and week, Page Up/Down by month, digits
typed in the language's order (12232026 in en-US) jump to a date, Return picks, Escape cancels. The time picker has hour and minute
columns (and AM/PM when `env.hourCycle` is `h12`) that snap as they scroll; `step` (seconds) sets the
minutes offered (under 60, a seconds column too), and typed digits fill `HH:MM`. Month and day names follow `env.language`.
From a handler, `showPicker()` on the field's `useEditor()` handle opens the same picker, say from a calendar button;
it does nothing while the field is disabled or read-only, and warns in development on any other editor.
Choosing runs `onChange` then `onSubmit`, as typing and Return would. The value is ISO: `YYYY-MM-DD`, or
`HH:MM` / `HH:MM:SS`. `min` and `max` take the same form; automation can `fill` the field directly.

```tsx
import { useLocal } from '@lingxia/view';

export function render() {
  const day = useLocal('');
  const amount = useLocal('');
  return (
    <page className="p-4 gap-2">
      <input bind={day} type="date" min="2024-01-01" aria-label="Start date" placeholder="Start date" className="border border-line-strong" />
      <input bind={amount} type="number" min={1} max={500} step={0.5} aria-label="Amount" placeholder="Amount" className="border border-line-strong" />
    </page>
  );
}
```

`min`/`max`/`step` without one of these types, or `step` on a date, is refused:

```tsx error VIEW_INPUT
export function render() {
  return <page><input type="text" min={1} aria-label="Count" /></page>;
}
```

## Checkbox and switch

`<checkbox>` may contain noninteractive content (text, icons, images, layout) that becomes part of the
control and its accessible name; with content it draws no box of its own, so draw the checked state from its value. `<switch>` takes plain text as its label. Both accept
`aria-label` when they have no visible text.

A switch's `track:` and `thumb:` parts restyle it; `checked:` before a part applies while it is on, and
state changes ease over 150 ms. The thumb rests evenly inside the track, and the label makes room for the track's width:

```tsx
import { useLocal } from '@lingxia/view';

export function render() {
  const wifi = useLocal(true);
  return (
    <switch bind={wifi} className="track:w-11 track:h-6 checked:track:bg-success thumb:size-5 active:thumb:w-6">
      Wi-Fi
    </switch>
  );
}
```

The track comes after the label; `trackPlacement="start"` puts it before. The whole row stays one target either way, and `start` follows the
reading direction.

A disabled switch or checkbox that is on keeps its accent at reduced strength. To center a composed switch's
or checkbox's content, use `my-auto` or `self-center` on it, not `grow`: `grow` takes the free space first.

A checkbox that stands for a set which is partly chosen takes `indeterminate`: it draws a dash, a
screen reader hears "mixed", and `indeterminate:` styles it. A press calls `onChange(true)`; clear
`indeterminate` yourself when the set becomes all or none. A `menuitemcheckbox` item says the same
with `aria-checked="mixed"`.

## Radio

A radio group is a `<view role="radiogroup" aria-label>` of `<button role="radio" aria-checked>`: one Tab
stop, arrows move between the options, and each button draws whatever mark you give it.

## Select

`<select options={[{ value, label, disabled?, group? }]}>` takes 1–64 options and opens the View's own picker, like the date and time
inputs: a listbox popover with a mouse or trackpad, a bottom sheet on touch. It draws no chevron; place one
in its end padding. Arrows change the choice,
typing jumps to a label; automation uses `locator.selectOption(valueOrLabel)`.
Options with a `group` are listed under that heading and read as a named group; the options of one group
sit next to each other. `onFocus` and `onBlur` run as it takes and loses focus.

## Slider

`<slider>` takes `min` (0), `max` (100) and `step` (1); the value snaps to the step. It must have an
`aria-label`; `aria-valuetext` says how the value reads aloud (`"1:20 of 3:05"`). `text-*` sets its
accent color. `bufferedValue` draws a second range behind the value, such as buffered media.

Style its parts with `track:`, `range:`, `secondary:` and `thumb:`, after a state when needed:

```tsx
import { useLocal } from '@lingxia/view';

export function render() {
  const at = useLocal(80);
  return (
    <slider bind={at} max={185} bufferedValue={120} aria-label="Seek" aria-valuetext="1:20 of 3:05"
      className="track:h-[3px] active:track:h-[5px] thumb:size-0 active:thumb:size-3 focus-visible:thumb:size-3 focus-visible:thumb:ring-2" />
  );
}
```

State changes on parts ease over 150 ms; the thumb follows the value directly. The touch target is the
slider's own box and never shrinks with the thumb's look, so a `thumb:size-0` scrubber stays fully draggable.
The track ends sit inside the padding by half the thumb's widest state.
The thumb's center therefore travels less than the box is wide: a press at 90 % of the box is past 90 % of the
range, and may land on the last step.

`onChangeEnd(value)` runs once a change is finished: when the finger or mouse that made it lifts, or at
once for an arrow key or a screen reader step. Save or fetch there, and keep `onChange` for what follows the thumb.

### Two thumbs

`values={[lower, upper]}` makes a range with two thumbs. A press moves the nearer thumb, the thumbs stop
at each other, and `onChange` and `onChangeEnd` take `[lower, upper]`:

```tsx
import { useLocal } from '@lingxia/view';

export function render() {
  const price = useLocal<readonly [number, number]>([20, 60]);
  return (
    <slider values={price.value} onChange={price.set} step={5} aria-label="Price" thumbLabels={['From', 'To']}
      className="w-full text-accent thumb:size-5" />
  );
}
```

- `aria-label` names the pair and `thumbLabels` each thumb: a screen reader meets two sliders in a group,
  and Tab stops on each. The arrow keys move the focused thumb.
- Classes that place and size the control (`w-*`, margins, `h-*`, a background) apply to the pair as one box;
  parts, states, padding and the accent color apply to both thumbs.
- It takes `values` and `onChange`, or `bind` with a `useLocal` `[lo, hi]` cell; not `value`, `bufferedValue` or `aria-valuetext`.
- It needs a host that knows it; on an older one the page fails with `VIEW_COMPAT`.

## Forms

There is no `<form>` element. Keep the form state in `useLocal` cells, validate in TypeScript, call a
Logic action to submit, and disable the submit button while the action runs (as in the first example).
`disabled:` styles replace the button's whole class cascade while it is disabled.

## Disclosure

HTML's details/summary is a `<button>` with `aria-expanded`, which a screen reader announces as
expanded or collapsed, and a body that exists only while open. Keep the open state in `useLocal`.

```tsx
import { useLocal } from '@lingxia/view';

export function render() {
  const open = useLocal(true);
  return (
    <page className="p-4 gap-2">
      <button aria-expanded={open.value} onClick={() => open.set(!open.value)} className="py-2">
        <text className="text-sm font-semibold">Open-source licenses</text>
      </button>
      {open.value && <text className="text-sm text-muted">MIT, Apache-2.0</text>}
    </page>
  );
}
```
