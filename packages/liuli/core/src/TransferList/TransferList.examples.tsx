import { cx, useLocal } from '@lingxia/view';
import { Icon } from '../Icon/Icon';
import { TransferList, type TransferListItem } from './TransferList';

const people: TransferListItem[] = [
  { value: 'ana', label: 'Ana Silva', description: 'Design' },
  { value: 'ben', label: 'Ben Okafor', description: 'Engineering' },
  { value: 'chen', label: 'Chen Wei', description: 'Engineering' },
  { value: 'dara', label: 'Dara Novak', description: 'Research' },
  { value: 'eli', label: 'Eli Haddad', description: 'Support' },
  { value: 'fay', label: 'Fay Moreau', description: 'Design' },
  { value: 'gus', label: 'Gus Larsen', description: 'Owner, always on the project', disabled: true },
  { value: 'hana', label: 'Hana Sato', description: 'Marketing' },
];

/** Who works on a project: check people on either side and move them across; each pane searches on its own. */
export function Members() {
  const members = useLocal<readonly string[]>(['chen', 'gus']);
  return (
    <view className="gap-2">
      <TransferList label="Project members" targetLabel="On the project" items={people} bind={members} hasSearch data-testid="members" />
      <text className="text-footnote text-muted" data-testid="said">{`On the project: ${members.value.join(', ')}`}</text>
    </view>
  );
}

/** A short list without the searches. */
export function Columns() {
  const columns = useLocal<readonly string[]>(['name', 'status']);
  const items = ['Name', 'Status', 'Owner', 'Due date', 'Priority'].map(label => ({ value: label.toLowerCase().replace(' ', '-'), label }));
  return <TransferList label="Table columns" sourceLabel="Hidden" targetLabel="Shown" items={items} bind={columns} data-testid="columns" />;
}

export function Specimen() {
  // Two panes are too wide for a tile at full size: each drawn as checked rows, the move buttons between them.
  const pane = (checked: readonly boolean[]) => (
    <view className="grow basis-0 gap-1.5 rounded-control border border-line bg-surface p-2">
      {checked.map((isChecked, index) => (
        <view key={index} className="flex-row items-center gap-1.5">
          <view className={cx('size-3 shrink-0 rounded-checkbox', isChecked ? 'bg-accent-solid' : 'border border-line-strong')} />
          <view className="h-1.5 grow rounded-full bg-text/15" />
        </view>
      ))}
    </view>
  );
  return (
    <view className="w-36 flex-row items-center gap-1.5">
      {pane([true, false, false])}
      <view className="gap-1 text-muted">
        <Icon name="chevron-end" size="sm" />
        <Icon name="chevron-start" size="sm" />
      </view>
      {pane([false])}
    </view>
  );
}
