import { useLocal } from '@lingxia/view';
import { TransferList, type TransferListItem } from './TransferList';

const people: TransferListItem[] = [
  { value: 'ana', label: 'Ana Silva', description: 'Design' },
  { value: 'ben', label: 'Ben Okafor', description: 'Engineering' },
  { value: 'chen', label: 'Chen Wei', description: 'Engineering' },
  { value: 'dara', label: 'Dara Novak', description: 'Research' },
  { value: 'eli', label: 'Eli Haddad', description: 'Support' },
  { value: 'fay', label: 'Fay Moreau', description: 'Design' },
  { value: 'gus', label: 'Gus Larsen', description: 'Owner, always on the project', isDisabled: true },
  { value: 'hana', label: 'Hana Sato', description: 'Marketing' },
];

/** Who works on a project: check people on either side and move them across; each pane searches on its own. */
export function Members() {
  const members = useLocal<readonly string[]>(['chen', 'gus']);
  return (
    <view className="gap-2">
      <TransferList label="Project members" targetLabel="On the project" items={people} bind={members} data-testid="members" />
      <text className="text-footnote text-muted" data-testid="said">{`On the project: ${members.value.join(', ')}`}</text>
    </view>
  );
}

/** A short list without the searches. */
export function Columns() {
  const columns = useLocal<readonly string[]>(['name', 'status']);
  const items = ['Name', 'Status', 'Owner', 'Due date', 'Priority'].map(label => ({ value: label.toLowerCase().replace(' ', '-'), label }));
  return <TransferList label="Table columns" sourceLabel="Hidden" targetLabel="Shown" items={items} bind={columns} hasSearch={false} data-testid="columns" />;
}

export function Specimen() {
  const members = useLocal<readonly string[]>(['chen']);
  return <TransferList label="Project members" items={people.slice(0, 4)} bind={members} hasSearch={false} className="w-full" />;
}
