<!-- Generated from the doc file by scripts/generate.mjs; do not edit. -->

# TextInput

Single-line text field with label, help text, status and an optional clear button. Status: preview.

```ts
import { TextInput } from '@liulidesign/core/TextInput';
```

TextInput is a labeled one-line editor for names, emails, codes, amounts and searches. Bind it to a `useLocal` cell for View-local drafts, or pass `value` and `onChange` when the app owns the text.

## Examples

### Bound to local state, with validation

```tsx
import { useLocal } from '@lingxia/view';
import { TextInput } from '@liulidesign/core/TextInput';

/** Bound to a View-local cell: no Logic round trip per keystroke. */
export function Bound() {
  const email = useLocal('');
  const invalid = email.value !== '' && !email.value.includes('@');
  return (
    <TextInput
      bind={email}
      label="Email"
      placeholder="you@example.com"
      type="email"
      autoComplete="email"
      autoCapitalize="none"
      enterKeyHint="next"
      description="We send the receipt here."
      status={invalid ? { type: 'error', message: 'Add the part after @, such as example.com.' } : undefined}
      required
      data-testid="email"
    />
  );
}
```

### Controlled, with an icon and a clear button

```tsx
import { useLocal } from '@lingxia/view';
import { TextInput } from '@liulidesign/core/TextInput';

/** Controlled (`value` + `onChange`), with a start icon and a clear button the app names. For a search, use SearchField. */
export function Search() {
  const query = useLocal('');
  return (
    <TextInput
      value={query.value}
      onChange={next => query.set(next)}
      label="Search notes"
      labelHidden
      placeholder="Search notes"
      startIcon="search"
      enterKeyHint="search"
      hasClear
      clearLabel="Clear search"
      data-testid="search"
    />
  );
}
```

### Fixed text before and after the value, and an optional field

```tsx
import { useLocal } from '@lingxia/view';
import { TextInput } from '@liulidesign/core/TextInput';

/** Fixed text beside the value says its unit or its start, so the person types only what changes. */
export function Adornments() {
  const price = useLocal('24.00');
  const site = useLocal('');
  const weight = useLocal('');
  return (
    <view className="gap-4">
      <TextInput label="Price" bind={price} prefix="$" suffix="USD" inputMode="decimal" data-testid="price" />
      <TextInput label="Website" bind={site} prefix="https://" placeholder="example.com" autoCapitalize="none" data-testid="site" />
      <TextInput label="Weight" bind={weight} suffix="kg" inputMode="decimal" optionalLabel="optional" data-testid="weight" />
    </view>
  );
}
```

### Disabled, with the reason

```tsx
import { useLocal } from '@lingxia/view';
import { TextInput } from '@liulidesign/core/TextInput';

export function Disabled() {
  const code = useLocal('LX-2041');
  return <TextInput bind={code} label="Invite code" disabled disabledMessage="Codes are fixed once sent." data-testid="code" />;
}
```

### Checking what was typed

```tsx
import { useLocal } from '@lingxia/view';
import { TextInput } from '@liulidesign/core/TextInput';

/** The app is checking what was typed; the field stays editable. */
export function Checking() {
  const handle = useLocal('ana');
  return <TextInput bind={handle} label="Username" prefix="@" description="Checking it is free." loading autoCapitalize="none" data-testid="handle" />;
}
```

### Read-only

```tsx
import { unused } from '../example';
import { TextInput } from '@liulidesign/core/TextInput';

/** A value to read and copy, not to change. */
export function ReadOnly() {
  return <TextInput value="C-204188" onChange={unused} label="Customer ID" description="Set when the account was opened." readOnly data-testid="iban" />;
}
```

### A password, shown on request, and focus back on it after a failed sign-in

```tsx
import { useElement, useLocal } from '@lingxia/view';
import { Button } from '@liulidesign/core/Button';
import { TextInput } from '@liulidesign/core/TextInput';

/** Signing in: the password hides what is typed until its button shows it, and a failed sign-in moves focus back to it. */
export function SignIn() {
  const email = useLocal('ana@example.com');
  const password = useLocal('');
  const passwordField = useElement();
  const checked = useLocal('');
  const failed = useLocal(false);
  const signIn = () => {
    const ok = password.value.length >= 8;
    failed.set(!ok);
    if (!ok) passwordField.focus();
  };
  return (
    <view className="gap-4">
      <TextInput
        bind={email}
        label="Email"
        type="email"
        autoComplete="email"
        autoCapitalize="none"
        enterKeyHint="next"
        onBlur={() => checked.set(email.value)}
        status={checked.value !== '' && !checked.value.includes('@') ? { type: 'error', message: 'Add the part after @, such as example.com.' } : undefined}
        data-testid="sign-in-email"
      />
      <TextInput
        bind={password}
        ref={passwordField}
        label="Password"
        type="password"
        autoComplete="current-password"
        enterKeyHint="go"
        onSubmit={signIn}
        status={failed.value ? { type: 'error', message: 'Passwords here are at least 8 characters.' } : undefined}
        data-testid="password"
      />
      <Button label="Sign in" variant="primary" width="content" onClick={signIn} data-testid="sign-in" />
    </view>
  );
}
```

### A button inside the box, after the value

```tsx
import { useLocal } from '@lingxia/view';
import { unused } from '../example';
import { IconButton } from '@liulidesign/core/IconButton';
import { TextInput } from '@liulidesign/core/TextInput';

/** A link to share: read-only, with a copy button inside the box. */
export function ShareLink() {
  const copied = useLocal(false);
  return (
    <TextInput
      value="https://notes.example.com/s/q8Hk2"
      onChange={unused}
      label="Link"
      description={copied.value ? 'Copied.' : 'Anyone with the link can read the note.'}
      readOnly
      endContent={<IconButton icon="copy" label="Copy link" size="sm" variant="ghost" onClick={() => copied.set(true)} data-testid="copy-link" />}
      data-testid="share-link"
    />
  );
}
```

### Renaming in place, abandoned with Escape

```tsx
import { useLocal } from '@lingxia/view';
import { Button } from '@liulidesign/core/Button';
import { TextInput } from '@liulidesign/core/TextInput';

/** Renaming in place: Return or leaving the field keeps the new name, Escape keeps the old one. */
export function Rename() {
  const name = useLocal('Spring launch');
  const draft = useLocal<string | null>(null);
  const keep = () => { if (draft.value !== null && draft.value.trim() !== '') name.set(draft.value.trim()); draft.set(null); };
  if (draft.value === null) {
    return (
      <view className="flex-row items-center gap-2">
        <text className="text-body text-text" data-testid="rename-name">{name.value}</text>
        <Button label="Rename" size="sm" width="content" onClick={() => draft.set(name.value)} data-testid="rename-start" />
      </view>
    );
  }
  return (
    <TextInput
      value={draft.value}
      onChange={value => draft.set(value)}
      label="Project name"
      labelHidden
      autoFocus
      enterKeyHint="done"
      onSubmit={keep}
      onBlur={keep}
      onCancel={() => draft.set(null)}
      data-testid="rename-field"
    />
  );
}
```

## Props

| Prop | Type | Default | Description |
| --- | --- | --- | --- |
| `label` (required) | `string` |  | The visible label and the control's accessible name. |
| `labelHidden` | `boolean` | `false` | Hides the visible label; the control keeps it as its name. |
| `description` | `string` |  | Help text under the control, read as the control's description. |
| `status` | `FieldStatus` |  | An `error` status marks the control invalid; its message is read as the control's description. |
| `required` | `boolean` | `false` | Marks the label with an asterisk and the control as required. Validation is the app's. |
| `hasRequiredMark` | `boolean` | `true` | Draws the asterisk on a required label. In a FormLayout, its `marks` decides. |
| `optionalLabel` | `string` |  | A word after the label for a field that may be left empty, read before the help text. In a FormLayout with `marks="optional"`, "optional" in the page's language unless set. |
| `info` | `FieldInfo` |  | An info button after the label that opens a note. For what most people need, use `description`: it is always in view. |
| `disabled` | `boolean` | `false` |  |
| `disabledMessage` | `string` |  | Shown in place of `description` while disabled. |
| `size` | `FieldSize` | `'md'` |  |
| `bind` | `Local<string>` |  | A text cell (`useLocal('')`) the control reads and writes. |
| `value` | `string` |  | The app's value; pass `onChange` with it. |
| `onChange` | `((value: string, event: TextChangeEvent) => void)` |  | Keep the value as the person types. Record undo steps only when `event.composing` is false. Required with `value`. With `bind`, the optional callback runs once after the cell is updated. |
| `onPaste` | `((event: PasteEvent) => void)` |  | Before a paste goes in, with its `text`, `html` and `files`. |
| `onCopy` | `((event: EditorCommandEvent) => void)` |  | Copy, from a key, a menu or the selection bar; `copy()` in the handler takes the place of the selected text. |
| `onCut` | `((event: EditorCommandEvent) => void)` |  | Cut; as `onCopy`, and the field then removes the selected text. |
| `onUndo` | `((event: EditorCommandEvent) => void)` |  | Undo, from a key, a menu, the selection bar or a gesture. Goes with `onRedo`. |
| `onRedo` | `((event: EditorCommandEvent) => void)` |  | Redo. Goes with `onUndo`. |
| `onSelectAll` | `((event: EditorCommandEvent) => void)` |  | Select all, from a key, a menu or the selection bar. |
| `canUndo` | `boolean` |  | Whether the menus offer Undo; left out, they do. Needs `onUndo`. |
| `canRedo` | `boolean` |  | Whether the menus offer Redo; left out, they do. Needs `onRedo`. |
| `canCopy` | `boolean` |  | Whether the menus offer the Copy and Cut you handle; left out, they do while text is selected. Needs `onCopy` or `onCut`. |
| `ref` | `ElementHandle \| Editor` |  | A `useElement()` or `useEditor()` handle on the text field: to focus it, or edit its text, from code, as a Popover's `initialFocus`. |
| `hasClear` | `boolean` | `false` | A button that empties the text, shown while there is text. |
| `clearLabel` | `string` |  | Names the clear button. Defaults to "Clear" and the field's label, in the page's language. |
| `placeholder` | `string` |  | A hint shown while empty; never a substitute for `label`. |
| `type` | `TextInputType` | `'text'` | `password` hides the text and adds a button that shows it. A search is a SearchField. |
| `inputMode` | `TextInputMode` |  |  |
| `autoComplete` | `AutoComplete` |  |  |
| `enterKeyHint` | `TextInputEnterKeyHint` |  | The label of the keyboard's action key; `onSubmit` runs on it. |
| `autoCapitalize` | `TextInputAutoCapitalize` |  |  |
| `spellCheck` | `boolean` |  | Unset follows the platform. |
| `autoFocus` | `boolean` | `false` | Focus it when it first appears. |
| `maxLength` | `number` |  |  |
| `readOnly` | `boolean` | `false` | Shows the value without letting it be changed; it can still be selected, copied and focused. For a value that does not apply, use `disabled`. |
| `loading` | `boolean` | `false` | A spinner while the app checks or fetches the value, in `startIcon`'s place or else at the end of the box; the field reports busy and stays editable. |
| `startIcon` | `IconRef` |  | An icon by name from the set, or a definition, inside the box, before the text, 16 px in the muted color. |
| `prefix` | `string` |  | Fixed text inside the box before the value, as the app writes it: "$", "https://". Read with the description. |
| `suffix` | `string` |  | Fixed text inside the box after the value: a unit such as "kg" or "%". Read with the description. |
| `endContent` | `Child` |  | A node inside the box after the value and any suffix, such as a small IconButton. The clear and show-password buttons come after it. |
| `onSubmit` | `((value: string) => void)` |  | The keyboard's action key, or Enter. |
| `onFocus` | `(() => void)` |  | Runs when the editor takes focus. |
| `onBlur` | `(() => void)` |  | Runs when the editor loses focus: the moment to check a value the person has finished typing. |
| `onCancel` | `(() => void)` |  | Runs on Escape while the editor has focus, to abandon an edit such as an inline rename; Escape then no longer closes an overlay around it. |
| `className` | `string` |  | Classes for the field column. |
| `controlClassName` | `string` |  | Classes for the bordered box. |
| `data-testid` | `string` |  | On the editor. |

- `bind` | `value`: props from one side only.

## Anatomy

| Part | Element | Required | Description |
| --- | --- | --- | --- |
| box | `<view>` | yes | The bordered box; it takes the focus color while the editor has focus and the status color otherwise. |
| icon | `<view>` | no | `startIcon` by name, or the spinner in its place while `loading`; 16 px, muted, hidden from assistive tech. |
| input | `<input>` | yes | The editor; it fills the box height so taps above and below the text land in it. |
| clear | `<button>` | no | Empties the text; shown while there is text and `hasClear` is on. |

## What an app may override

- `className`: Classes for the field column.
- `controlClassName`: Classes for the bordered box.
- Scale tokens it reads, set in the app's stylesheet under `@theme`: `--spacing-control-sm`, `--spacing-control-md`, `--spacing-control-lg`, `--text-footnote`, `--text-body`, `--text-callout`, `--radius-control`.
- Color roles it paints with, set by the theme: `accent`, `danger`, `focus`, `line`, `line-strong`, `surface`, `surface-sunken`, `text`, `text-faint`, `text-muted`, `warning`.

## Accessibility

- Pattern: textbox.
- Name: label.
- Description: description, or disabledMessage while disabled, then the status message.
- States: disabled (from disabled); invalid (from status.type === 'error'); required (from required).
- The keyboard action key, Enter: runs onSubmit.
- Press target: sm 32 px, md 40 px, lg 48 px.
- The clear button is a separate control named by `clearLabel`.
- Sizes sm (32) and md (40) are shorter than the 44 pt touch minimum; a finger still reaches them in a 44 pt band around the box, which the host adds without changing what is drawn.

| Contrast | Pair | Minimum | Light | Dark |
| --- | --- | --- | --- | --- |
| text | `text` on `surface` | 4.5:1 | 16.26:1 | 13.87:1 |
| placeholder | `text-muted` on `surface` | 4.5:1 | 5.89:1 | 6.64:1 |
| box boundary | `line-strong` on `surface` | 3:1 | 3.47:1 | 3.53:1 |
| focus boundary | `focus` on `surface` | 3:1 | 5.62:1 | 6.19:1 |

Ratios are computed from @lingxia/view/theme and rounded down.

## Guidance

- Do: Bind to useLocal for drafts; send the value to Logic on submit, not on every keystroke.
- Do: Set type, inputMode, autoComplete and enterKeyHint so the right keyboard and autofill appear.
- Do: Explain the fix in the status message.
- Do: Check a value the person has finished typing in `onBlur`, not on every keystroke.
- Do: To move focus to this field from code — after a failed submit, say — give it a `useElement()` or `useEditor()` handle as `ref` and call its `focus()`: `const ok = await actions.signIn(); if (!ok) password.focus();`.
- Do: To change what is typed as it is typed, such as upper-casing a code, control the field: `value={code.value} onChange={next => code.set(next.toUpperCase())}`.
- Do: To handle a paste, copy, cut, undo, redo or select all yourself, use `onPaste`, `onCopy` and the others: they work as on the View's `<input>`, so call `event.preventDefault()` to keep the field from doing its own.
- Don't: Leave out label because a placeholder is shown; use labelHidden when the label must not be drawn.
- Don't: Use type="number" for codes, phone numbers or card numbers; use inputMode="numeric".

## Not yet

| Missing | Needs | Meanwhile |
| --- | --- | --- |
| Dirty tracking. | a record of the value the field started with | Keep the starting value beside the draft and compare. |

Related: Field.
