import { useLocal } from '@lingxia/view';
import { Avatar } from '../Avatar/Avatar';
import { Badge } from '../Badge/Badge';
import { DensityProvider } from '../density';
import { Said, unused } from '../example';
import { IconButton } from '../IconButton/IconButton';
import { TreeList, type TreeNode, type TreeListProps } from './TreeList';

const folders: TreeNode[] = [
  {
    id: 'notes', label: 'Notes', icon: 'folder', endText: '48',
    children: [
      { id: 'travel', label: 'Travel', icon: 'folder', endText: '12', children: [
        { id: 'coast', label: 'Trip to the coast', icon: 'file' },
        { id: 'lisbon', label: 'Lisbon in March', icon: 'file' },
      ] },
      { id: 'recipes', label: 'Recipes', icon: 'folder', endText: '9', children: [
        { id: 'bread', label: 'Weekend bread', icon: 'file' },
      ] },
      { id: 'reading', label: 'Reading list', icon: 'file' },
    ],
  },
  { id: 'shared', label: 'Shared with me', icon: 'users', endText: '6', children: [
    { id: 'plan', label: 'Q3 plan', icon: 'file' },
  ] },
  { id: 'archive', label: 'Archive', icon: 'folder', isDisabled: true },
];

/** Folders with their notes: a branch opens in place, and the row that was pressed is the current one. */
export function Folders() {
  const current = useLocal<string | null>('coast');
  return (
    <view className="gap-2">
      <TreeList label="Folders" items={folders} bind={current} defaultOpenBranches={['notes', 'travel']} data-testid="folders" />
      <text role="status" className="text-footnote text-muted">{`Current: ${current.value}`}</text>
    </view>
  );
}

const outline: TreeNode[] = [
  { id: 'intro', label: 'Introduction' },
  { id: 'setup', label: 'Setting up', children: [
    { id: 'install', label: 'Install' },
    { id: 'first', label: 'Your first page', children: [{ id: 'layout', label: 'Layout' }, { id: 'state', label: 'State' }] },
  ] },
  { id: 'publish', label: 'Publishing' },
];

/** An outline without icons, opened from outside. */
export function Outline() {
  const current = useLocal<string | null>('layout');
  const open = useLocal<readonly string[]>(['setup', 'first']);
  return <TreeList label="Contents" items={outline} bind={current} openBranches={open.value} onOpenBranchesChange={next => open.set(next)} data-testid="outline" />;
}

/** The outline with guides: a hairline runs down from each open branch beside its children. */
export function Guides() {
  const current = useLocal<string | null>('state');
  return (
    <TreeList
      label="Contents"
      items={outline}
      bind={current}
      defaultOpenBranches={['setup', 'first']}
      hasLineGuides
      data-testid="guides"
    />
  );
}

/** Rows with a second line, and the row's own content at the end: a status, a button with its own action. */
export function Described() {
  const current = useLocal<string | null>('cart');
  return (
    <Said>
      {say => {
        const project: TreeNode[] = [
          { id: 'src', label: 'src', icon: 'folder', description: 'The app\'s source', children: [
            { id: 'cart', label: 'cart.ts', icon: 'file', description: 'Edited 2 minutes ago', endContent: <Badge label="Changed" tone="warning" size="sm" /> },
            { id: 'pay', label: 'pay.ts', icon: 'file', description: 'Edited yesterday' },
          ] },
          { id: 'tests', label: 'tests', icon: 'folder', description: '14 files', endContent: <IconButton label="Run the tests" icon="play" size="sm" variant="ghost" onClick={() => say('Ran the tests')} data-testid="run" />, children: [] },
        ];
        return (
          <TreeList label="Project" items={project} bind={current} defaultOpenBranches={['src']} hasLineGuides data-testid="project" />
        );
      }}
    </Said>
  );
}

/** A team sidebar on a desk: compact rows, each person's avatar before their name. Type a letter to jump to the next name with it. */
export function People() {
  const current = useLocal<string | null>('rui');
  const person = (id: string, name: string, status?: 'online' | 'away') => ({ id, label: name, startContent: <Avatar name={name} size="xs" status={status} /> });
  const teams: TreeNode[] = [
    { id: 'design', label: 'Design', icon: 'users', endText: '3', children: [person('ana', 'Ana Lima', 'online'), person('bea', 'Beatriz Costa'), person('rui', 'Rui Sousa', 'away')] },
    { id: 'support', label: 'Support', icon: 'users', endText: '2', children: [person('carla', 'Carla Dias', 'online'), person('duarte', 'Duarte Melo')] },
  ];
  return (
    <DensityProvider value="compact">
      <TreeList label="Teams" items={teams} bind={current} defaultOpenBranches={['design', 'support']} data-testid="people" />
    </DensityProvider>
  );
}

/** The home tile. */
export function Specimen() {
  return (
    <TreeList
      label="Sample"
      items={[{ id: 'a', label: 'Notes', children: [{ id: 'b', label: 'Travel' }] }]}
      value="b"
      onChange={unused}
      defaultOpenBranches={['a']}
      className="w-full"
    />
  );
}

/** The playground's props that are not plain values. */
export function playground() {
  return { items: folders, defaultOpenBranches: ['notes', 'travel'] } satisfies Partial<TreeListProps>;
}
