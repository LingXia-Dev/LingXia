<!-- Generated from the doc file by scripts/generate.mjs; do not edit. -->

# Menu

A short menu of actions, opened from a trigger or asked for on a thing. Status: preview.

```ts
import { Menu } from '@liulidesign/core/Menu';
```

Menu groups a few related actions behind one trigger: sort options, a "more" menu on a row, account actions. With `openOn="context"` it wraps a row, a card or a picture instead and opens when the user asks on it: a finger held on it, a secondary click, the Menu key; from a finger it docks to the bottom edge, from a mouse or the keyboard it opens at the point. `items` holds the rows as data: actions, `{ type: 'checkbox' }` and `{ type: 'radio' }` rows that keep the menu open, `{ type: 'divider' }`, `{ type: 'group', label, items }`, and an action with `items` of its own as a submenu.

## Examples

### Labeled trigger

```tsx
import { useLocal } from '@lingxia/view';
import { Menu } from '@liulidesign/core/Menu';
import { Button } from '@liulidesign/core/Button';

/** A labeled trigger; the menu lines up with its start edge. */
export function Basic() {
  const order = useLocal('Name');
  return (
    <view className="flex-row items-center gap-3">
      <Menu
        label="Sort by"
        items={[
          { label: 'Name', onClick: () => order.set('Name'), 'data-testid': 'sort-name' },
          { label: 'Last updated', description: 'Newest first', onClick: () => order.set('Last updated'), 'data-testid': 'sort-updated' },
          { label: 'Size', onClick: () => order.set('Size') },
        ]}
      >
        <Button label="Sort by" endIcon="chevron-down" data-testid="sort" />
      </Menu>
      <text data-testid="order" className="text-footnote text-muted">{order.value}</text>
    </view>
  );
}
```

### Shortcuts at the trailing edge

```tsx
import { Menu } from '@liulidesign/core/Menu';
import { Said } from '../example';
import { Button } from '@liulidesign/core/Button';
import { Kbd } from '@liulidesign/core/Kbd';

/** Shortcuts at each row's trailing edge, muted, as an app's Edit menu shows them. */
export function Shortcuts() {
  return (
    <Said>
      {say => (
        <view className="flex-row">
          <Menu
            label="Edit"
            items={[
              { label: 'Undo', endContent: <Kbd keys={['⌘', 'Z']} />, onClick: () => say('Undid'), 'data-testid': 'edit-undo' },
              { type: 'divider' },
              { label: 'Cut', endContent: <Kbd keys={['⌘', 'X']} />, onClick: () => say('Cut') },
              { label: 'Copy', endContent: <Kbd keys={['⌘', 'C']} />, onClick: () => say('Copied') },
              { label: 'Paste', endContent: <Kbd keys={['⌘', 'V']} />, onClick: () => say('Pasted') },
              { type: 'divider' },
              { label: 'Delete', icon: 'delete', variant: 'destructive', endContent: <Kbd keys={['⌫']} />, onClick: () => say('Deleted') },
            ]}
          >
            <Button label="Edit" endIcon="chevron-down" data-testid="edit" />
          </Menu>
        </view>
      )}
    </Said>
  );
}
```

### Shortcuts, right to left

```tsx
import { Menu } from '@liulidesign/core/Menu';
import { Said } from '../example';
import { Button } from '@liulidesign/core/Button';
import { Kbd } from '@liulidesign/core/Kbd';

/** In a right-to-left language the row mirrors: the shortcut sits at the left edge. */
export function ShortcutsRtl() {
  return (
    <Said>
      {say => (
        <view dir="rtl" className="flex-row">
          <Menu
            label="تحرير"
            items={[
              { label: 'تراجع', endContent: <Kbd keys={['⌘', 'Z']} />, onClick: () => say('تم التراجع'), 'data-testid': 'rtl-undo' },
              { label: 'نسخ', endContent: <Kbd keys={['⌘', 'C']} />, onClick: () => say('تم النسخ') },
              { label: 'لصق', endContent: <Kbd keys={['⌘', 'V']} />, onClick: () => say('تم اللصق') },
            ]}
          >
            <Button label="تحرير" endIcon="chevron-down" data-testid="rtl-edit" />
          </Menu>
        </view>
      )}
    </Said>
  );
}
```

### Icon-only "more" menu on a row

```tsx
import { useLocal } from '@lingxia/view';
import { Menu } from '@liulidesign/core/Menu';
import { Said, unused } from '../example';
import { IconButton } from '@liulidesign/core/IconButton';

/** An icon-only "more" menu at the end of a row, aligned to the row's end edge. */
export function More() {
  const removed = useLocal(false);
  return (
    <Said>
      {say => (
        <view className="flex-row items-center gap-3">
          <text className="grow basis-0 text-body font-medium text-text">{removed.value ? 'Removed' : 'Groceries'}</text>
          <Menu
            label="More actions"
            alignment="end"
            items={[
              { label: 'Rename', onClick: () => say('Chose Rename') },
              { label: 'Share', onClick: unused, disabled: true },
              { type: 'divider' },
              { label: 'Delete', variant: 'destructive', icon: 'delete', onClick: () => removed.set(true), 'data-testid': 'delete' },
            ]}
          >
            <IconButton label="More actions" icon="more" data-testid="more" />
          </Menu>
        </view>
      )}
    </Said>
  );
}
```

### A menu on every row

```tsx
import { Menu } from '@liulidesign/core/Menu';
import { Said } from '../example';
import { IconButton } from '@liulidesign/core/IconButton';

/** Rows that each carry a menu: every menu gets its own id, so no row needs one. */
export function InList() {
  const rows = ['Inbox', 'Archive'];
  return (
    <Said>
      {say => (
        <view className="gap-2">
          {rows.map(row => (
            <view key={row} className="flex-row items-center gap-3">
              <text className="grow basis-0 text-body text-text">{row}</text>
              <Menu label={`${row} actions`} size="sm" alignment="end" items={[{ label: 'Open', onClick: () => say(`Opened ${row}`) }]}>
                <IconButton label={`${row} actions`} icon="more" size="sm" data-testid={`menu-${row}`} />
              </Menu>
            </view>
          ))}
        </view>
      )}
    </Said>
  );
}
```

### A menu that sets a value

```tsx
import { useLocal } from '@lingxia/view';
import { Menu } from '@liulidesign/core/Menu';
import { Button } from '@liulidesign/core/Button';

/** A menu that sets a value: the trigger shows the choice, and the menu checks it. */
export function Value() {
  const appearance = useLocal('System');
  return (
    <view className="flex-row items-center gap-3">
      <text className="grow basis-0 text-body text-text">Appearance</text>
      <Menu
        label="Appearance"
        size="sm"
        alignment="end"
        items={[{
          type: 'radio',
          value: appearance.value,
          onChange: next => appearance.set(next),
          options: ['System', 'Light', 'Dark'].map(option => ({ value: option, label: option, 'data-testid': `appearance-${option}` })),
        }]}
      >
        <Button label={appearance.value} variant="ghost" size="sm" endIcon="chevron-down" data-testid="appearance" />
      </Menu>
    </view>
  );
}
```

### Options and a choice, checked

```tsx
import { useLocal } from '@lingxia/view';
import { Menu } from '@liulidesign/core/Menu';
import { Button } from '@liulidesign/core/Button';

/** Options turned on and off, and one choice among several, in one menu that stays open while they change. */
export function Checkable() {
  const completed = useLocal(true);
  const archived = useLocal(false);
  const grouping = useLocal('Day');
  return (
    <Menu label="View" items={[
      { type: 'checkbox', label: 'Show completed', value: completed.value, onChange: next => completed.set(next), 'data-testid': 'show-completed' },
      { type: 'checkbox', label: 'Show archived', value: archived.value, onChange: next => archived.set(next), 'data-testid': 'show-archived' },
      { type: 'divider' },
      {
        type: 'radio',
        label: 'Group by',
        value: grouping.value,
        onChange: next => grouping.set(next),
        options: ['Day', 'Week', 'Month'].map(option => ({ value: option, label: `Group by ${option.toLowerCase()}`, 'data-testid': `group-${option}` })),
      },
    ]}>
      <Button label="View" endIcon="chevron-down" data-testid="view-menu" />
    </Menu>
  );
}
```

### A row for a set, partly on

```tsx
import { useLocal } from '@lingxia/view';
import { Menu } from '@liulidesign/core/Menu';
import { Button } from '@liulidesign/core/Button';

const labels = ['Work', 'Personal', 'Travel'] as const;

/** A row that turns a set on and off: mixed while only some of the set is on. */
export function StateMixed() {
  const shown = useLocal<readonly string[]>(['Work']);
  const isAll = shown.value.length === labels.length;
  return (
    <view className="flex-row">
      <Menu label="Labels" items={[
        { type: 'checkbox', label: 'All labels', value: isAll, indeterminate: shown.value.length > 0, onChange: next => shown.set(next ? labels : []), 'data-testid': 'labels-all' },
        { type: 'divider' },
        ...labels.map(label => ({
          type: 'checkbox' as const,
          label,
          value: shown.value.includes(label),
          onChange: (next: boolean) => shown.set(next ? [...shown.value, label] : shown.value.filter(each => each !== label)),
          'data-testid': `label-${label}`,
        })),
      ]}>
        <Button label="Labels" endIcon="chevron-down" data-testid="labels-menu" />
      </Menu>
    </view>
  );
}
```

### Groups under headings

```tsx
import { useLocal } from '@lingxia/view';
import { Menu } from '@liulidesign/core/Menu';
import { Button } from '@liulidesign/core/Button';

/** Groups under their headings, when a menu holds more than one kind of thing. */
export function Grouped() {
  const sort = useLocal('Edited');
  const completed = useLocal(true);
  return (
    <Menu label="View options" items={[
      {
        type: 'group',
        label: 'Sort by',
        items: [{ type: 'radio', value: sort.value, onChange: next => sort.set(next), options: ['Edited', 'Created', 'Title'].map(option => ({ value: option, label: option, 'data-testid': `sort-${option}` })) }],
      },
      { type: 'divider' },
      {
        type: 'group',
        label: 'Show',
        items: [{ type: 'checkbox', label: 'Completed', value: completed.value, onChange: next => completed.set(next), 'data-testid': 'show-done' }],
      },
    ]}>
      <Button label="View options" endIcon="chevron-down" data-testid="options" />
    </Menu>
  );
}
```

### A submenu

```tsx
import { useLocal } from '@lingxia/view';
import { Menu } from '@liulidesign/core/Menu';
import { Said } from '../example';
import { Button } from '@liulidesign/core/Button';

/** A submenu for a few choices under one name; it opens at the row's side, and may hold a submenu of its own. */
export function Submenu() {
  const moved = useLocal('Notes');
  return (
    <Said>
      {say => (
        <view className="items-start gap-2">
          <Menu label="Note" items={[
            { label: 'Rename', onClick: () => say('Chose Rename') },
            {
              label: 'Move to',
              'data-testid': 'move',
              items: [
                ...['Notes', 'Travel', 'Recipes'].map(folder => ({ label: folder, onClick: () => moved.set(folder), 'data-testid': `move-${folder.toLowerCase()}` })),
                {
                  label: 'Archive',
                  'data-testid': 'archive',
                  items: ['2025', '2024'].map(year => ({ label: year, onClick: () => moved.set(`Archive ${year}`), 'data-testid': `archive-${year}` })),
                },
              ],
            },
            { type: 'divider' },
            { label: 'Delete', variant: 'destructive', onClick: () => say('Chose Delete') },
          ]}>
            <Button label="Note" endIcon="chevron-down" data-testid="note-menu" />
          </Menu>
          <text role="status" className="text-footnote text-muted">{`In ${moved.value}`}</text>
        </view>
      )}
    </Said>
  );
}
```

### Rows that keep the menu open

```tsx
import { useLocal } from '@lingxia/view';
import { Menu } from '@liulidesign/core/Menu';
import { Button } from '@liulidesign/core/Button';

/** Rows that change what is beside the menu keep it open, so a second press needs no reopening; Reset closes it. Reset has no icon, so it keeps the icon's space and its label lines up with the others. */
export function Repeatable() {
  const zoom = useLocal(100);
  return (
    <view className="flex-row items-center gap-3">
      <Menu label="Zoom" items={[
        { label: 'Zoom in', icon: 'add', keepOpen: true, onClick: () => zoom.set(Math.min(200, zoom.value + 10)), 'data-testid': 'zoom-in' },
        { label: 'Zoom out', icon: 'remove', keepOpen: true, onClick: () => zoom.set(Math.max(50, zoom.value - 10)), 'data-testid': 'zoom-out' },
        { type: 'divider' },
        { label: 'Reset to 100%', onClick: () => zoom.set(100), 'data-testid': 'zoom-reset' },
      ]}>
        <Button label="Zoom" endIcon="chevron-down" data-testid="zoom" />
      </Menu>
      <text role="status" className="text-footnote text-muted tabular-nums">{`${zoom.value}%`}</text>
    </view>
  );
}
```

### Every kind of row

```tsx
import { Menu } from '@liulidesign/core/Menu';
import { Said, unused } from '../example';
import { Button } from '@liulidesign/core/Button';

/** Every kind of action row: a link to a page, a submenu, a group under a heading and a destructive action after a divider. */
export function EveryRow() {
  return (
    <Said>
      {say => (
        <Menu
          label="Note actions"
          items={[
            { label: 'Rename', icon: 'edit', onClick: () => say('Chose Rename'), 'data-testid': 'data-rename' },
            { label: 'Duplicate', icon: 'copy', onClick: () => say('Chose Duplicate') },
            { label: 'Note settings', icon: 'settings', to: { page: 'settings' }, 'data-testid': 'data-settings' },
            {
              label: 'Move to',
              icon: 'folder',
              items: [
                { label: 'Inbox', onClick: () => say('Moved to Inbox'), 'data-testid': 'data-inbox' },
                { label: 'Archive', onClick: () => say('Moved to Archive') },
              ],
              'data-testid': 'data-move',
            },
            { type: 'divider' },
            {
              type: 'group',
              label: 'Share',
              items: [
                { label: 'Copy link', icon: 'link', onClick: () => say('Copied the link') },
                { label: 'Invite someone', icon: 'share', description: 'They can edit it', onClick: unused, disabled: true },
              ],
            },
            { type: 'divider' },
            { label: 'Delete', icon: 'delete', variant: 'destructive', onClick: () => say('Chose Delete'), 'data-testid': 'data-delete' },
          ]}
        >
          <Button label="Actions" endIcon="chevron-down" data-testid="data" />
        </Menu>
      )}
    </Said>
  );
}
```

### Opened from code, at its trigger

```tsx
import { useLocal } from '@lingxia/view';
import { Menu } from '@liulidesign/core/Menu';
import { Said } from '../example';
import { Button } from '@liulidesign/core/Button';

/** Opened from code, as a shortcut key would: the menu still sits under its trigger. */
export function Controlled() {
  const open = useLocal(false);
  return (
    <Said>
      {say => (
        <view className="flex-row items-center gap-3">
          <Button label="Open the menu" variant="ghost" onClick={() => open.set(true)} data-testid="controlled-open" />
          <Menu label="Export" open={open.value} onOpenChange={open.set} data-testid="export" items={[
            { label: 'Export as PDF', onClick: () => say('Exported as PDF'), 'data-testid': 'export-pdf' },
            { label: 'Export as text', onClick: () => say('Exported as text') },
          ]}>
            <Button label="Export" endIcon="chevron-down" />
          </Menu>
        </view>
      )}
    </Said>
  );
}
```

### On a link in a sentence

```tsx
import { useLocal } from '@lingxia/view';
import { Menu } from '@liulidesign/core/Menu';
import { Link } from '@liulidesign/core/Link';

const notes = [
  ['coast', 'Trip to the coast', 'Edited yesterday'],
  ['reading', 'Reading list', 'Edited on Monday'],
  ['garden', 'Ideas for the garden', 'Edited last week'],
] as const;

/** On a link in a sentence: the choice is made where it is read. */
export function InSentence() {
  const order = useLocal('newest');
  return (
    <text className="text-body text-text" data-testid="sentence">
      Showing notes,{' '}
      <Menu
        label="Order"
        items={[
          { label: 'Newest first', onClick: () => order.set('newest') },
          { label: 'Oldest first', onClick: () => order.set('oldest') },
        ]}
      >
        <Link label={`${order.value} first`} data-testid="order-link" />
      </Menu>
      .
    </text>
  );
}
```

### A context menu on each row

```tsx
import { useLocal } from '@lingxia/view';
import { Menu } from '@liulidesign/core/Menu';
import { Item, ItemList } from '@liulidesign/core/Item';

const notes = [
  ['coast', 'Trip to the coast', 'Edited yesterday'],
  ['reading', 'Reading list', 'Edited on Monday'],
  ['garden', 'Ideas for the garden', 'Edited last week'],
] as const;

/** Rows with a menu each: hold a row, or click it with the secondary button. The row itself still opens. */
export function Context() {
  const last = useLocal('');
  return (
    <view className="gap-2">
      <ItemList label="Notes">
        {notes.map(([id, title, edited]) => (
          <Menu
            key={id}
            openOn="context"
            label={title}
            data-testid={`note-${id}`}
            items={[
              { label: 'Pin to top', onClick: () => last.set(`Pinned ${title}`), 'data-testid': `pin-${id}` },
              { label: 'Share', onClick: () => last.set(`Shared ${title}`) },
              { type: 'divider' },
              { label: 'Delete', variant: 'destructive', onClick: () => last.set(`Deleted ${title}`) },
            ]}
          >
            <Item label={title} description={edited} hasChevron onClick={() => last.set(`Opened ${title}`)} />
          </Menu>
        ))}
      </ItemList>
      {last.value !== '' && <text role="status" data-testid="context-last" className="text-footnote text-muted">{last.value}</text>}
    </view>
  );
}
```

### A context menu with a submenu, the row marked while it is up

```tsx
import { useLocal } from '@lingxia/view';
import { Menu } from '@liulidesign/core/Menu';
import { Item, ItemList } from '@liulidesign/core/Item';

/** A context menu with a submenu and a link row; the row stays marked while its menu is up, so it is clear what the menu acts on. */
export function ContextSubmenu() {
  const last = useLocal('');
  const open = useLocal(false);
  return (
    <view className="gap-2">
      <ItemList label="Photos">
        <Menu
          openOn="context"
          label="Dunes at noon"
          data-testid="photo-dunes"
          onOpenChange={open.set}
          items={[
            { label: 'Add to album', 'data-testid': 'add-album', items: [{ label: 'Holidays', onClick: () => last.set('Added to Holidays'), 'data-testid': 'album-holidays' }, { label: 'Favorites', onClick: () => last.set('Added to Favorites') }] },
            { label: 'Share', onClick: () => last.set('Shared Dunes at noon') },
            { label: 'Album settings', to: { page: 'settings' }, 'data-testid': 'album-settings' },
            { type: 'divider' },
            { label: 'Delete', variant: 'destructive', onClick: () => last.set('Deleted Dunes at noon'), 'data-testid': 'photo-delete' },
          ]}
        >
          <Item label="Dunes at noon" description="Taken in May" hasChevron onClick={() => last.set('Opened Dunes at noon')} className={open.value ? 'bg-text/6' : undefined} data-testid="dunes-row" />
        </Menu>
      </ItemList>
      {last.value !== '' && <text role="status" className="text-footnote text-muted">{last.value}</text>}
    </view>
  );
}
```

## Props

| Prop | Type | Default | Description |
| --- | --- | --- | --- |
| `label` (required) | `string` |  | The menu's accessible name; docked from a finger, its title too. |
| `items` (required) | `readonly MenuEntry[]` |  | The rows, in order. In a context menu the same actions must be reachable another way. |
| `onOpenChange` | `((open: boolean) => void)` |  | Runs when the menu opens and when it closes, however it closes. |
| `header` | `Child` |  | Above the rows and not one of them: a search field, a title. Arrow keys do not reach it. |
| `footer` | `Child` |  | Under the rows and not one of them: a note, a button that manages the list. |
| `keepOpen` | `boolean` | `false` | Leaves the menu open after an action row runs, for a panel of repeated actions; a row's own `keepOpen` wins. Checkable rows keep it open unless their own `keepOpen` is false, and a row that goes to a page always closes it. |
| `glass` | `boolean` |  | Draws the panel in glass; `false` makes it solid. Unlike other components', on when left out, unless there is a `header` or `footer`, whose own content glass may not keep readable; set it there when that content is in `text` alone. |
| `panelClassName` | `string` |  | Classes for the menu panel. |
| `data-testid` | `string` |  | On the trigger (the wrapper, or a Button or Link child without a test id of its own) or the target's wrapper. The menu gets `<testid>-panel`. |
| `openOn` | `"context" \| "press"` | `'press'` | What opens the menu. `press`: `children` is its trigger. `context`: `children` is what the menu is for, a row, a card or a picture, and a long press, a secondary click or the Menu key on it opens the menu there. |
| `children` (required) | `Child` |  | The trigger: a Button or an IconButton, or any element, which is then wrapped in a plain button. In a context menu, the thing it is for. |
| `size` | `ButtonSize` | `'md'` | The rows' height; match the trigger's size. A context menu sizes its rows for the pointer that asked instead. |
| `open` | `boolean` |  | Controls whether the menu is open; unset, the trigger owns it. Opened from code it still sits at its trigger. Not in a context menu. |
| `placement` | `MenuPlacement` | `'bottom'` | Which side of the trigger the menu opens on. Not in a context menu. |
| `alignment` | `MenuAlignment` | `'start'` | Which edge of the trigger the menu lines up with. Not in a context menu. |
| `disabled` | `boolean` | `false` | Stops the target asking for the menu. Only with `openOn="context"`; a trigger has its own. |
| `className` | `string` |  | Classes for the wrapper around the target. Only with `openOn="context"`. |

- `size` + `open` + `placement` + `alignment` | `disabled` + `className`: props from one side only.

## MenuItemData props

| Prop | Type | Default | Description |
| --- | --- | --- | --- |
| `id` | `string` | `its place in the list` | The row's own name: keys it, so it keeps its focus when the list reorders or grows; unique within its list. |
| `label` (required) | `string` |  | The row's text and its accessible name. |
| `description` | `string` |  | A second line, read as the row's description. Not on a submenu. |
| `icon` | `IconRef` |  | An icon by name from the set, or a definition, before the label; hidden from assistive tech. |
| `onClick` | `(() => void)` |  | Runs on choice; the menu then closes, unless `keepOpen` is on for the row or, left unset there, for the menu. Leave it out on a submenu. |
| `keepOpen` | `boolean` | `the menu's `keepOpen`` | Leaves the menu open after `onClick`, for a row pressed again and again: "Zoom in". `false` closes it though the menu's `keepOpen` is on. Not with `to` or `items`. |
| `to` | `LinkTarget` |  | Goes to a page instead of running `onClick`: `{ page, params }`, `{ tab }`, `{ back: 1 }`. Read as a menu item that is a link. Not on a submenu. |
| `endContent` | `Child` |  | At the row's trailing edge, muted: a shortcut as a `Kbd`, or a count. Not read; name a shortcut in `description` if it matters. Not on a submenu. |
| `items` | `readonly MenuEntry[]` |  | Makes the row a submenu of these rows, which may hold submenus of their own. |
| `disabled` | `boolean` | `false` |  |
| `variant` | `MenuItemVariant` | `'default'` | `destructive` draws the label and the icon in the danger role. Not on a submenu. |
| `data-testid` | `string` |  |  |

## MenuCheckboxData props

| Prop | Type | Default | Description |
| --- | --- | --- | --- |
| `type` (required) | `"checkbox"` |  |  |
| `id` | `string` |  | Keys the row, as an action's `id` does. |
| `label` (required) | `string` |  | The row's text and its accessible name. |
| `description` | `string` |  | A second line, read as the row's description. |
| `icon` | `IconRef` |  | An icon by name from the set, or a definition, before the label; hidden from assistive tech. |
| `value` (required) | `boolean` |  |  |
| `indeterminate` | `boolean` | `false` | Stands for a set that is partly on, such as "All labels": draws a dash and is read as mixed. A press asks for all. |
| `onChange` (required) | `(value: boolean) => void` |  | Runs with the new state. |
| `keepOpen` | `boolean` | `true` | Leaves the menu open after a choice, so the change can be seen; `false` closes it, for a one-off choice. Unlike an action row's, on unless turned off. |
| `disabled` | `boolean` | `false` |  |
| `data-testid` | `string` |  |  |

## MenuRadioData props

| Prop | Type | Default | Description |
| --- | --- | --- | --- |
| `type` (required) | `"radio"` |  |  |
| `label` | `string` |  | Names the choices for assistive tech when the menu's label does not, as in a menu with other rows. |
| `value` (required) | `string \| null` |  | The checked option's value; `null` while none is. |
| `onChange` (required) | `(value: string) => void` |  | Runs with the value of the option chosen. |
| `keepOpen` | `boolean` | `true` | Leaves the menu open after a choice, so the change can be seen; `false` closes it, as for a sort order. Unlike an action row's, on unless turned off. |
| `options` (required) | `readonly MenuRadioOption[]` |  |  |

## MenuRadioOption props

| Prop | Type | Default | Description |
| --- | --- | --- | --- |
| `value` (required) | `string` |  | What `onChange` carries. |
| `label` (required) | `string` |  | The row's text and its accessible name. |
| `description` | `string` |  | A second line, read as the row's description. |
| `disabled` | `boolean` | `false` |  |
| `data-testid` | `string` |  |  |

## MenuGroupData props

| Prop | Type | Default | Description |
| --- | --- | --- | --- |
| `type` (required) | `"group"` |  |  |
| `label` (required) | `string` |  |  |
| `items` (required) | `readonly MenuEntry[]` |  |  |

## Anatomy

| Part | Element | Required | Description |
| --- | --- | --- | --- |
| menu | `<view>` | yes | A popover with the menu role in the top layer: anchored to the trigger, at the point, or docked to the bottom edge from a finger. |
| item | `<button>` | yes | A row: a menu item button with icon, label and description. |
| itemCheck | `<vector>` | no | A check at the end of a checked checkbox or radio row; hidden from assistive tech. |
| divider | `<view>` | no | A hairline between groups; hidden from assistive tech. |
| submenuChevron | `<vector>` | no | A row with `items`: a chevron, and a second menu at its side; choosing there closes both. |
| back | `<button>` | no | On a narrow screen, or docked, a submenu takes the panel instead: this first row, "Back to" and the menu's label, goes back to the menu. |
| target | `<view>` | no | With `openOn="context"`: the wrapper around what the menu is for; it listens for the ask. |
| title | `<text>` | no | Docked: `label` over the rows. |

## What an app may override

- `panelClassName`: Classes for the menu panel.
- `className`: Classes for the wrapper around the target. Only with `openOn="context"`.
- Scale tokens it reads, set in the app's stylesheet under `@theme`: `--spacing-control-sm`, `--spacing-control-md`, `--spacing-control-lg`, `--text-caption`, `--text-footnote`, `--text-body`, `--shadow-raised`, `--shadow-modal`, `--radius-control`, `--radius-container`, `--radius-dialog`.
- Color roles it paints with, set by the theme: `accent`, `danger`, `line`, `scrim`, `surface-overlay`, `text`, `text-muted`.

## Accessibility

- Pattern: menuButton.
- Name: label.
- Description: none.
- States: expanded (from the trigger, while the menu is open (set by the View)); checked (from a checkbox row's value; a radio option matching its set's value); disabled (from the trigger's disabled; a row's disabled).
- Enter, Space on the trigger: opens the menu on its first row.
- Menu key or Shift+F10 on a context target: opens the menu for the focused thing.
- Up, Down: moves between rows, wrapping.
- Home, End: first and last row.
- A letter: the next row whose name starts with it.
- Escape: closes and returns focus to the trigger; inside a submenu that took the panel, goes back to the menu first.
- Press target: sm 32 px, md 40 px, lg 48 px.
- A row is named by its label and then its description, both inside the row.
- Sizes sm (32) and md (40) are shorter than the 44 pt touch minimum; a finger still reaches them in a 44 pt band around the box, which the host adds without changing what is drawn. Docked, the rows are lg.
- A tap outside, Escape and back close the menu; that tap reaches nothing else.
- On a narrow screen, or docked, the row that opens a submenu and the row that goes back are menu items that keep the menu open, so the arrow keys reach them; Escape and back go up one level before they close the menu.
- While a submenu takes the panel the menu is named by the submenu, so a screen reader says where it is.
- A `keepOpen` row runs and leaves the menu open, as checkbox and radio rows do, so the change can be seen; `keepOpen` on the menu does it for every action row, and a row's own `keepOpen={false}` still closes it. A checkbox or radio row with `keepOpen: false` closes the menu on choice.
- When a row has an icon, every row in that panel keeps an icon's width at its start, so the labels share one edge.
- A screen reader user asks for a context menu with the platform's own gesture for it; after a long press the same finger does not also press the thing.

| Contrast | Pair | Minimum | Light | Dark |
| --- | --- | --- | --- | --- |
| row text | `text` on `surface-overlay` | 4.5:1 | 16.26:1 | 10.11:1 |
| destructive row text | `danger` on `surface-overlay` | 4.5:1 | 5.21:1 | 5.43:1 |
| docked title | `text-muted` on `surface-overlay` | 4.5:1 | 5.89:1 | 4.84:1 |

Ratios are computed from @lingxia/view/theme and rounded down.

## Guidance

- Do: At the end of a row, open it from a ghost Button with `edge="end"`: its padding hangs past the edge, so the chevron lines up with the values and badges in the rows around it.
- Do: Use a `Link` as the trigger for words in a sentence: put the Menu in the `<text>`, around the Link, and the panel opens from the linked words.
- Do: Keep it to a handful of actions; put destructive ones last, after a divider.
- Do: Use the end alignment for a trigger at the end of a row.
- Do: Give a labeled trigger the `chevron-down` end icon, so it reads as opening a menu.
- Do: With `openOn="context"`, offer the same actions in view too: a More button on the row, or on the page the row opens.
- Don't: Use it to choose a value that should stay visible.
- Don't: Put it inside a Button; a popover cannot sit in a pressable control.
- Don't: Put an action only in a context menu; many people never find it.
- Don't: Wrap something that already uses a long press, such as selectable text, in a context menu.

## Not yet

| Missing | Needs | Meanwhile |
| --- | --- | --- |
| The menu itself opening at the trigger's side. | nothing from the View | The menu opens under or over its trigger. |

## Limits

- A menu taller than the page scrolls inside itself; group what is asked for least in a submenu before it comes to that.

Related: Button, ActionSheet, Item, Popover.
