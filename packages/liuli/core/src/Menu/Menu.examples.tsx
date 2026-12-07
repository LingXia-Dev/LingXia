import { useLocal } from '@lingxia/view';
import { Menu, type MenuProps } from './Menu';
import { Said, unused } from '../example';
import { Button } from '../Button/Button';
import { IconButton } from '../IconButton/IconButton';
import { Item, ItemList } from '../Item/Item';
import { Link } from '../Link/Link';
import { Kbd } from '../Kbd/Kbd';

/** A labelled trigger; the menu lines up with its start edge. */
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
              { label: 'Share', onClick: unused, isDisabled: true },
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

/** The home tile. */
export function Specimen() {
  return (
    <Menu label="Sort by" size="sm" items={[{ label: 'Name', onClick: unused }]}>
      <Button label="Sort by" size="sm" endIcon="chevron-down" />
    </Menu>
  );
}

export function Sizes() {
  return (
    <Said>
      {say => (
        <view className="flex-row flex-wrap items-center gap-2">
          <Menu label="Small" size="sm" items={[{ label: 'Rename', onClick: () => say('Chose Rename') }]}>
            <Button label="Small" size="sm" endIcon="chevron-down" />
          </Menu>
          <Menu label="Medium" items={[{ label: 'Rename', onClick: () => say('Chose Rename') }]}>
            <Button label="Medium" endIcon="chevron-down" />
          </Menu>
          <Menu label="Large" size="lg" items={[{ label: 'Rename', onClick: () => say('Chose Rename') }]}>
            <Button label="Large" size="lg" endIcon="chevron-down" />
          </Menu>
        </view>
      )}
    </Said>
  );
}

export function StateDisabled() {
  return (
    <view className="flex-row">
      <Menu label="Share" items={[{ label: 'Copy link', onClick: unused }]}>
        <Button label="Share" endIcon="chevron-down" isDisabled />
      </Menu>
    </view>
  );
}

export function StateEnabled() {
  return (
    <Said>
      {say => (
        <view className="flex-row">
          <Menu label="Share" items={[{ label: 'Copy link', onClick: () => say('Copied the link') }]}>
            <Button label="Share" endIcon="chevron-down" />
          </Menu>
        </view>
      )}
    </Said>
  );
}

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

const labels = ['Work', 'Personal', 'Travel'] as const;

/** A row that turns a set on and off: mixed while only some of the set is on. */
export function StateMixed() {
  const shown = useLocal<readonly string[]>(['Work']);
  const isAll = shown.value.length === labels.length;
  return (
    <view className="flex-row">
      <Menu label="Labels" items={[
        { type: 'checkbox', label: 'All labels', value: isAll, isIndeterminate: shown.value.length > 0, onChange: next => shown.set(next ? labels : []), 'data-testid': 'labels-all' },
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

/** Rows that change what is beside the menu keep it open, so a second press needs no reopening; Reset closes it. Reset has no icon, so it keeps the icon's space and its label lines up with the others. */
export function Repeatable() {
  const zoom = useLocal(100);
  return (
    <view className="flex-row items-center gap-3">
      <Menu label="Zoom" items={[
        { label: 'Zoom in', icon: 'add', isRepeatable: true, onClick: () => zoom.set(Math.min(200, zoom.value + 10)), 'data-testid': 'zoom-in' },
        { label: 'Zoom out', icon: 'remove', isRepeatable: true, onClick: () => zoom.set(Math.max(50, zoom.value - 10)), 'data-testid': 'zoom-out' },
        { type: 'divider' },
        { label: 'Reset to 100%', onClick: () => zoom.set(100), 'data-testid': 'zoom-reset' },
      ]}>
        <Button label="Zoom" endIcon="chevron-down" data-testid="zoom" />
      </Menu>
      <text role="status" className="text-footnote text-muted tabular-nums">{`${zoom.value}%`}</text>
    </view>
  );
}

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
                { label: 'Invite someone', icon: 'share', description: 'They can edit it', onClick: unused, isDisabled: true },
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

/** Opened from code, as a shortcut key would: the menu still sits under its trigger. */
export function Controlled() {
  const isOpen = useLocal(false);
  return (
    <Said>
      {say => (
        <view className="flex-row items-center gap-3">
          <Button label="Open the menu" variant="ghost" onClick={() => isOpen.set(true)} data-testid="controlled-open" />
          <Menu label="Export" isOpen={isOpen.value} onOpenChange={isOpen.set} data-testid="export" items={[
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

/** A context menu with a submenu and a link row; the row stays marked while its menu is up, so it is clear what the menu acts on. */
export function ContextSubmenu() {
  const last = useLocal('');
  const isOpen = useLocal(false);
  return (
    <view className="gap-2">
      <ItemList label="Photos">
        <Menu
          openOn="context"
          label="Dunes at noon"
          data-testid="photo-dunes"
          onOpenChange={isOpen.set}
          items={[
            { label: 'Add to album', 'data-testid': 'add-album', items: [{ label: 'Holidays', onClick: () => last.set('Added to Holidays'), 'data-testid': 'album-holidays' }, { label: 'Favourites', onClick: () => last.set('Added to Favourites') }] },
            { label: 'Share', onClick: () => last.set('Shared Dunes at noon') },
            { label: 'Album settings', to: { page: 'settings' }, 'data-testid': 'album-settings' },
            { type: 'divider' },
            { label: 'Delete', variant: 'destructive', onClick: () => last.set('Deleted Dunes at noon'), 'data-testid': 'photo-delete' },
          ]}
        >
          <Item label="Dunes at noon" description="Taken in May" hasChevron onClick={() => last.set('Opened Dunes at noon')} className={isOpen.value ? 'bg-text/6' : undefined} data-testid="dunes-row" />
        </Menu>
      </ItemList>
      {last.value !== '' && <text role="status" className="text-footnote text-muted">{last.value}</text>}
    </view>
  );
}

/** The playground's props that are not plain values. */
export function playground() {
  return {
    items: [
      { label: 'Name', onClick: unused },
      { label: 'Last updated', description: 'Newest first', onClick: unused },
      { label: 'Size', onClick: unused },
    ],
    children: <Button label="Sort by" endIcon="chevron-down" />,
  } satisfies Partial<MenuProps>;
}
