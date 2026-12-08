import { useKeyCommand, useLocal } from '@lingxia/view';
import { unused } from '../example';
import { Avatar } from '../Avatar/Avatar';
import { Badge } from '../Badge/Badge';
import { Button } from '../Button/Button';
import { CommandPalette, type CommandGroup, type CommandPaletteProps } from './CommandPalette';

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

/** The home tile. */
export function Specimen() {
  return <Button label="Search" startIcon="search" size="sm" onClick={unused} />;
}

/** The playground's props that are not plain values. */
export function playground() {
  return { groups, onSelect: unused } satisfies Partial<CommandPaletteProps>;
}
