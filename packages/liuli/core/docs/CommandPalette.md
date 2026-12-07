<!-- Generated from the doc file by scripts/generate.mjs; do not edit. -->

# CommandPalette

Type to find a command or a place, and run it. Status: preview.

```ts
import { CommandPalette } from '@liulidesign/core/CommandPalette';
```

CommandPalette is a dialog near the top of the screen with a search line over one list of results in named groups. Typing narrows the list, best match first; the arrow keys move a highlight that stays in view, and Return runs the row. On a phone it spans the width from the top edge, so the results scroll above the keyboard. The app opens it, from a button or its own shortcut, and can take over the filtering to fetch results.

## Examples

### Commands and places

```tsx
import { useKeyCommand, useLocal } from '@lingxia/view';
import { Button } from '@liulidesign/core/Button';
import { CommandPalette, type CommandGroup } from '@liulidesign/core/CommandPalette';

const groups: CommandGroup[] = [
  { label: 'Go to', items: [
    { id: 'all', label: 'All notes', icon: 'file', endContent: 'G then A' },
    { id: 'shared', label: 'Shared with me', icon: 'users', endContent: 'G then S' },
    { id: 'archive', label: 'Archive', icon: 'folder', keywords: ['old', 'hidden'] },
    { id: 'settings', label: 'Settings', icon: 'settings', description: 'Account, appearance, sync' },
  ] },
  { label: 'Actions', items: [
    { id: 'new', label: 'New note', icon: 'add', shortcut: 'Mod+Shift+N' },
    { id: 'share', label: 'Share this note', icon: 'share', keywords: ['send', 'invite'] },
    { id: 'export', label: 'Export as PDF', icon: 'upload', isDisabled: true },
  ] },
];

/** Opened from a button or ⌘K (Ctrl+K elsewhere). Type to narrow, arrows to move, Return to run; a row's shortcut runs it closed too. */
export function Commands() {
  const open = useLocal(false);
  useKeyCommand('Mod+K', () => open.set(true));
  const ran = useLocal('');
  return (
    <view className="items-start gap-2">
      <Button label="Search commands" startIcon="search" onClick={() => open.set(true)} data-testid="palette-open" />
      {ran.value !== '' && <text role="status" className="text-footnote text-muted">{`Last run: ${ran.value}`}</text>}
      <CommandPalette
        isOpen={open.value}
        onOpenChange={next => open.set(next)}
        label="Search commands"
        placeholder="Type a command or a place"
        groups={groups}
        onSelect={id => ran.set(id)}
        noMatchesLabel="No commands match"
        data-testid="palette"
      />
    </view>
  );
}
```

### In the page, as a people finder

```tsx
import { useLocal } from '@lingxia/view';
import { Avatar } from '@liulidesign/core/Avatar';
import { Badge } from '@liulidesign/core/Badge';
import { CommandPalette, type CommandGroup } from '@liulidesign/core/CommandPalette';

const groups: CommandGroup[] = [
  { label: 'Go to', items: [
    { id: 'all', label: 'All notes', icon: 'file', endContent: 'G then A' },
    { id: 'shared', label: 'Shared with me', icon: 'users', endContent: 'G then S' },
    { id: 'archive', label: 'Archive', icon: 'folder', keywords: ['old', 'hidden'] },
    { id: 'settings', label: 'Settings', icon: 'settings', description: 'Account, appearance, sync' },
  ] },
  { label: 'Actions', items: [
    { id: 'new', label: 'New note', icon: 'add', shortcut: 'Mod+Shift+N' },
    { id: 'share', label: 'Share this note', icon: 'share', keywords: ['send', 'invite'] },
    { id: 'export', label: 'Export as PDF', icon: 'upload', isDisabled: true },
  ] },
];
const people = [
  { id: 'ana', name: 'Ana Lima', role: 'Design', isAway: false },
  { id: 'rui', name: 'Rui Costa', role: 'Engineering', isAway: true },
  { id: 'mei', name: 'Mei Chen', role: 'Support', isAway: false },
];

/** In the page, as a people finder: faces at the start, who is away at the end, and words before anything is typed. */
export function Inline() {
  const query = useLocal('');
  const picked = useLocal('');
  const typed = query.value.trim().toLowerCase();
  const found = typed === '' ? [] : people.filter(person => person.name.toLowerCase().includes(typed));
  return (
    <view className="gap-2">
      <CommandPalette
        isInline
        label="Find a person"
        placeholder="Name"
        groups={found.length === 0 ? [] : [{ label: 'People', items: found.map(person => ({
          id: person.id,
          label: person.name,
          description: person.role,
          icon: <Avatar name={person.name} size="sm" isDecorative />,
          endContent: person.isAway ? { content: <Badge label="Away" tone="warning" />, label: 'Away' } : undefined,
        })) }]}
        onQueryChange={text => query.set(text)}
        onSelect={id => picked.set(id)}
        promptLabel="Type a name to find someone"
        noMatchesLabel="Nobody by that name"
        footer={null}
        data-testid="people"
      />
      {picked.value !== '' && <text role="status" className="text-footnote text-muted">{`Picked: ${picked.value}`}</text>}
    </view>
  );
}
```

## Props

| Prop | Type | Default | Description |
| --- | --- | --- | --- |
| `isOpen` | `boolean` | `false` | Whether it is shown. A closed palette renders nothing, so it opens empty each time. |
| `onOpenChange` | `((isOpen: boolean) => void)` |  | Called with `false` on a close request and after a choice. |
| `isInline` | `boolean` | `false` | In the page instead of a dialog: a launcher or a search page. A choice runs and the palette stays. |
| `label` (required) | `string` |  | The palette\'s accessible name, and the search line\'s: "Search commands". |
| `placeholder` | `string` |  |  |
| `groups` (required) | `readonly CommandGroup[]` |  | Everything that can be chosen, in groups. Liuli filters them by what is typed, unless the app does. |
| `onSelect` (required) | `(id: string) => void` |  | Runs with the chosen item\'s id; the palette then closes. |
| `onQueryChange` | `((query: string) => void)` |  | Hands filtering to the app: called with the text as it is typed, and `groups` is shown as given. For results fetched from Logic. |
| `isLoading` | `boolean` | `false` | Shows a spinner in the search line while the app fetches. |
| `noMatchesLabel` | `string` |  | Shown when what is typed matches nothing: "No commands match". Defaults to "No matches" in the page's language. |
| `promptLabel` | `string` |  | Shown when nothing is typed and there is nothing to list yet: "Search people by name". Without it the space stays empty. |
| `footer` | `Child` |  | Under the results, on a hairline: the keys that move, choose and close on a wide screen. `null` leaves it out; anything else replaces it. |
| `data-testid` | `string` |  |  |

## Anatomy

| Part | Element | Required | Description |
| --- | --- | --- | --- |
| panel | `<dialog>` | yes | The dialog primitive, anchored near the top. |
| search | `<view>` | yes | The search line: an icon, the editor, a spinner while loading. |
| list | `<scroll>` | no | The results: a listbox that scrolls. |
| group | `<view>` | no | A named group with its quiet heading. |
| option | `<button>` | no | One result: icon, label, a second line, and quiet text at the end. |
| note | `<text>` | no | `noMatchesLabel` when what is typed matches nothing; `promptLabel` before anything is typed. |
| footer | `<view>` | no | Under the results: the keys that move, choose and close, on a wide screen; or the app's `footer`. |

## What an app may override

- No class props: it takes its look from its props, the tokens and the roles below.
- The recipe, `commandPaletteRecipe` from `@liulidesign/core/CommandPalette/recipe`: the classes of each part, to style an element of your own to match. The component does not read a changed copy.
- Scale tokens it reads, set in the app's stylesheet under `@theme`: `--spacing-control-lg`, `--text-caption`, `--text-footnote`, `--text-body`, `--shadow-modal`, `--radius-control`, `--radius-container`, `--radius-dialog`.
- Colour roles it paints with, set by the theme pack: `line`, `surface`, `surface-overlay`, `text`, `text-muted`.

## Accessibility

- Pattern: dialog.
- Name: label.
- Description: none.
- States: selected (from the command the arrow keys are on); disabled (from isDisabled on a command).
- Up and Down: Move the highlight; rows that cannot be chosen are passed over.
- Home and End: To the first and the last row.
- Enter: Runs the highlighted row and closes.
- Escape: Closes.
- A row's `shortcut`: Runs that row, open or closed; a disabled row's does nothing.
- Press target: lg 48 px.
- Focus stays in the search line, a combobox that names the highlighted row as it moves.
- The results are a listbox in named groups; a row with `endContent` or a `shortcut` is read as "label, end text, shortcut".
- A `shortcut` is drawn as key caps on a wide screen only; a phone has no keyboard to press it on. It is bound on every screen, so a hardware keyboard runs it.
- When nothing matches, the note is a status and is read.
- A long list is cut by the bottom edge of the panel on purpose: a row cut in half says there is more to scroll.
- Closing returns focus to what had it.

| Contrast | Pair | Minimum | Light | Dark |
| --- | --- | --- | --- | --- |
| row | `text` on `surface-overlay` | 4.5:1 | 16.26:1 | 10.11:1 |
| second line and end text | `text-muted` on `surface-overlay` | 4.5:1 | 5.89:1 | 4.84:1 |

Ratios are computed from @lingxia/view/theme and rounded down.

## Guidance

- Do: Offer every command somewhere else too; the palette is a shortcut.
- Do: Start each label with the word people will type: "New note", not "Create a new note".
- Do: At large text, open it from a Button, which stays inside its card: a label wider than the card wraps inside the button rather than being cut.
- Don't: Use it to choose a value in a form; that is a Combobox.
- Don't: Put more than a few dozen rows in it unfiltered; hand filtering to the app and fetch.

## Limits

- It binds no shortcut to open itself: the app binds one with `useKeyCommand`.
- A row does not lead to a second page of rows.

Related: Combobox, SearchField, Menu, Kbd.
