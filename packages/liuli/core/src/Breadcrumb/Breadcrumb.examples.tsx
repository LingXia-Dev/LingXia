import { useLocal } from '@lingxia/view';
import { Said, unused } from '../example';
import { Breadcrumb, type BreadcrumbProps } from './Breadcrumb';

/** Where a file sits: each level above it is a way back. */
export function Path() {
  const opened = useLocal('');
  const go = (name: string) => () => opened.set(name);
  return (
    <view className="gap-2">
      <Breadcrumb
        label="Breadcrumb"
        items={[
          { id: 'home', label: 'Home', onClick: go('Home') },
          { id: 'projects', label: 'Projects', onClick: go('Projects') },
          { id: 'plan', label: 'Q3 plan' },
        ]}
        data-testid="path"
      />
      {opened.value !== '' && <text role="status" className="text-footnote text-muted">{`Opened ${opened.value}`}</text>}
    </view>
  );
}

/** Levels that are pages of the app: each is a link with `to`. */
export function Pages() {
  return (
    <Breadcrumb
      label="Breadcrumb"
      items={[
        { id: 'home', label: 'Home', to: { page: 'home' } },
        { id: 'settings', label: 'Settings', to: { page: 'settings' } },
        { id: 'privacy', label: 'Privacy' },
      ]}
      data-testid="pages"
    />
  );
}

/** A deep trail: the middle levels fold into a menu, and the first level and the last two stay. */
export function Deep() {
  return (
    <Said>
      {say => (
        <Breadcrumb
          label="Breadcrumb"
          items={[
            { id: 'drive', label: 'Drive', onClick: () => say('Opened Drive') },
            { id: 'clients', label: 'Clients', onClick: () => say('Opened Clients') },
            { id: 'northwind', label: 'Northwind', onClick: () => say('Opened Northwind') },
            { id: '2026', label: '2026', onClick: () => say('Opened 2026') },
            { id: 'invoices', label: 'Invoices', onClick: () => say('Opened Invoices') },
            { id: 'inv', label: 'INV-1043.pdf' },
          ]}
          data-testid="deep"
        />
      )}
    </Said>
  );
}

/** Four levels with icons in a narrow column: too wide for one line, the middle ones fold; given the room, they open out. */
export function Narrow() {
  const isWide = useLocal(false);
  return (
    <view className="gap-3 items-start">
      <view className={isWide.value ? 'w-full' : 'w-72'}>
        <Breadcrumb
          label="Breadcrumb"
          items={[
            { id: 'home', label: 'Home', icon: 'home', onClick: unused },
            { id: 'team', label: 'Team', icon: 'folder', onClick: unused },
            { id: 'q3', label: 'Q3', icon: 'folder', onClick: unused },
            { id: 'plan', label: 'Plan.md', icon: 'file' },
          ]}
          data-testid="narrow"
        />
      </view>
      <button onClick={() => isWide.set(!isWide.value)} data-testid="narrow-room" className="px-3 py-1.5 rounded-control bg-text/6 active:bg-text/14">
        <text className="text-footnote text-text">{isWide.value ? 'Narrow column' : 'Full width'}</text>
      </button>
    </view>
  );
}

/** Levels with places beside them: the workspace and the branch each switch from a menu after their name, the current one checked. */
export function Siblings() {
  const workspace = useLocal('Acme');
  const branch = useLocal('main');
  const places = (names: readonly string[], current: { value: string; set: (next: string) => void }) =>
    [{ type: 'radio' as const, value: current.value, onChange: current.set, options: names.map(name => ({ value: name, label: name })) }];
  return (
    <Said>
      {say => (
        <Breadcrumb
          label="Breadcrumb"
          items={[
            { id: 'workspace', label: workspace.value, onClick: () => say(`Opened ${workspace.value}`), menu: places(['Acme', 'Globex'], workspace) },
            { id: 'site', label: 'Website', onClick: () => say('Opened Website') },
            { id: 'branch', label: branch.value, menu: places(['main', 'release-2.4'], branch) },
          ]}
          data-testid="siblings"
        />
      )}
    </Said>
  );
}

/** The home tile. */
export function Specimen() {
  return <Breadcrumb label="Breadcrumb" items={[{ id: 'a', label: 'Home', onClick: unused }, { id: 'b', label: 'Plan' }]} />;
}

/** The playground's props that are not plain values. */
export function playground() {
  return {
    items: [
      { id: 'home', label: 'Home', onClick: unused },
      { id: 'projects', label: 'Projects', onClick: unused },
      { id: 'plan', label: 'Q3 plan' },
    ],
  } satisfies Partial<BreadcrumbProps>;
}
