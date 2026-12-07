import { useLocal } from '@lingxia/view';
import { unused } from '../example';
import { Avatar } from '../Avatar/Avatar';
import { IconButton } from '../IconButton/IconButton';
import { NavList, type NavListProps } from './NavList';

const workspace = [
  { id: 'mail', items: [
    { value: 'inbox', label: 'Inbox', endText: '12' },
    { value: 'drafts', label: 'Drafts', endText: '3' },
    { value: 'sent', label: 'Sent' },
  ] },
  { id: 'projects', title: 'Projects', items: [
    { value: 'launch', label: 'Spring launch' },
    { value: 'research', label: 'User research' },
    { value: 'archive', label: 'Archive', isDisabled: true },
  ] },
] as const;

/** A sidebar: places first, then a section that closes; the current row is selected. */
export function Sidebar() {
  const current = useLocal<string>('inbox');
  return (
    <view className="md:max-w-66 gap-4">
      <NavList label="Workspace" sections={workspace} bind={current} data-testid="workspace" />
      <text className="text-footnote text-muted" data-testid="workspace-current">{`Showing ${current.value}`}</text>
    </view>
  );
}

const library = [
  { id: 'inputs', title: 'Inputs', items: [{ value: 'text-input', label: 'TextInput' }, { value: 'date-input', label: 'DateInput' }] },
  { id: 'feedback', title: 'Feedback', items: [{ value: 'badge', label: 'Badge' }, { value: 'toast', label: 'Toast' }] },
] as const;

/** Only the section in use starts open; each remembers being opened. */
export function Closed() {
  const current = useLocal<string>('text-input');
  return (
    <view className="md:max-w-66">
      <NavList label="Components" sections={library} bind={current} defaultOpenSections={['inputs']} data-testid="library" />
    </view>
  );
}

const mailboxes = [
  { id: 'mail', items: [
    { value: 'inbox', label: 'Inbox', icon: 'mail', endText: '12' },
    { value: 'starred', label: 'Starred', icon: 'star' },
    { value: 'sent', label: 'Sent', icon: 'send' },
    { value: 'drafts', label: 'Drafts', icon: 'document', endText: '3' },
  ] },
  { id: 'labels', title: 'Labels', items: [
    { value: 'work', label: 'Work', icon: 'tag' },
    { value: 'travel', label: 'Travel', icon: 'tag' },
  ] },
] as const;

/** Rows with icons: each leads with its mark, muted until the row is current. */
export function Icons() {
  const current = useLocal<string>('inbox');
  return (
    <view className="md:max-w-66">
      <NavList label="Mailboxes" sections={mailboxes} bind={current} data-testid="mailboxes" />
    </view>
  );
}

/** A sidebar that folds to a rail of icons; the header and footer stay put while the rows scroll. */
export function Rail() {
  const current = useLocal<string>('inbox');
  const isRail = useLocal(false);
  const toggle = (
    <IconButton
      label={isRail.value ? 'Show sidebar' : 'Hide sidebar'}
      icon="sidebar"
      variant="ghost"
      onClick={() => isRail.set(!isRail.value)}
      data-testid="rail-toggle"
    />
  );
  return (
    <NavList
      label="Mailboxes"
      sections={mailboxes}
      bind={current}
      isRail={isRail.value}
      header={isRail.value ? toggle : (
        <view className="flex-row items-center gap-2 ps-3">
          <text className="grow text-callout font-semibold text-text">Mail</text>
          {toggle}
        </view>
      )}
      footer={(
        <view className="flex-row items-center gap-2 px-1.5">
          <Avatar name="Ada Park" size="sm" />
          {!isRail.value && <text className="grow truncate text-body text-text">Ada Park</text>}
        </view>
      )}
      className={isRail.value ? 'w-14 h-80' : 'w-60 h-80'}
      data-testid="rail"
    />
  );
}

/** The home tile. */
export function Specimen() {
  return (
    <view className="w-32">
      <NavList label="Mail" sections={[{ id: 'mail', items: [{ value: 'inbox', label: 'Inbox', endText: '12' }, { value: 'sent', label: 'Sent' }] }]} value="inbox" onChange={unused} />
    </view>
  );
}

/** The playground's props that are not plain values. */
export function playground() {
  return { sections: workspace } satisfies Partial<NavListProps>;
}
