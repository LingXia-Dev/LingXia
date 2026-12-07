<!-- Generated from the doc file by scripts/generate.mjs; do not edit. -->

# Breadcrumb

Where a page sits: the levels above it, each a way back up. Status: preview.

```ts
import { Breadcrumb } from '@liulidesign/core/Breadcrumb';
```

Breadcrumb shows the path to the current page in a hierarchy: a folder in a drive, a record in a section. Each level above is a button that goes back to it; the last item is the current page and is not pressable. A deep trail folds its middle levels into a menu, keeping the first level and the last two.

## Examples

### A path of three levels

```tsx
import { useLocal } from '@lingxia/view';
import { Breadcrumb } from '@liulidesign/core/Breadcrumb';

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
```

### A deep trail, folded

```tsx
import { Said } from '../example';
import { Breadcrumb } from '@liulidesign/core/Breadcrumb';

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
```

### Levels that are pages, with `to`

```tsx
import { Breadcrumb } from '@liulidesign/core/Breadcrumb';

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
```

### Folded by the room, with icons

```tsx
import { useLocal } from '@lingxia/view';
import { unused } from '../example';
import { Breadcrumb } from '@liulidesign/core/Breadcrumb';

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
      <button onClick={() => isWide.set(!isWide.value)} data-testid="narrow-room" className="px-3 py-1.5 rounded-control bg-text/6 active:bg-text/10">
        <text className="text-footnote text-text">{isWide.value ? 'Narrow column' : 'Full width'}</text>
      </button>
    </view>
  );
}
```

### Levels that switch to a sibling, with `menu`

```tsx
import { useLocal } from '@lingxia/view';
import { Said } from '../example';
import { Breadcrumb } from '@liulidesign/core/Breadcrumb';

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
```

## Props

| Prop | Type | Default | Description |
| --- | --- | --- | --- |
| `label` (required) | `string` |  | Names the trail for assistive tech: "Breadcrumb", "You are in". |
| `items` (required) | `readonly BreadcrumbItem[]` |  | The levels from the top down; the last is the current page. |
| `maxItems` | `number` | `4` | Past this many levels, or once the trail is wider than its room, the middle ones fold into a menu. |
| `moreLabel` | `string` |  | Names the menu that holds the folded levels. Defaults to "More levels", in the page's language. |
| `className` | `string` |  |  |
| `data-testid` | `string` |  |  |

## BreadcrumbItem props

| Prop | Type | Default | Description |
| --- | --- | --- | --- |
| `id` (required) | `string` |  | Identifies the level: its test id is `<testid>-<id>`. |
| `label` (required) | `string` |  | The level's name. |
| `icon` | `IconRef` |  | An icon by name from the set, or a definition, before the label: a home, a drive. Hidden from assistive tech. |
| `menu` | `readonly MenuEntry[]` |  | Places beside this level to switch to: another project, another branch, as a radio set with the current one checked. A button after the level opens them; folded, the level is a submenu of them. |
| `onClick` | `(() => void)` |  |  |
| `to` | `LinkTarget` |  |  |

## Anatomy

| Part | Element | Required | Description |
| --- | --- | --- | --- |
| root | `<view>` | yes | The trail, a list named by `label`; it wraps by whole levels. |
| item | `<view>` | yes | One level with the separator before it. |
| link | `<button>` | no | A level above the current page: a button in muted text. |
| label | `<text>` | yes | A level's name, cut short past twelve characters' width or so; the current page is heavier and in the text colour. |
| separator | `<vector>` | no | A chevron between levels; it mirrors for right-to-left text and is not read. |

## What an app may override

- `className`: classes merged after the recipe's, so they win.
- The recipe, `breadcrumbRecipe` from `@liulidesign/core/Breadcrumb/recipe`: the classes of each part, to style an element of your own to match. The component does not read a changed copy.
- Scale tokens it reads, set in the app's stylesheet under `@theme`: `--text-footnote`, `--radius-control`.
- Colour roles it paints with, set by the theme pack: `focus`, `text`, `text-faint`, `text-muted`.

## Accessibility

- Pattern: none.
- Name: label.
- Description: none.
- Tab: Through the levels above the current page.
- Enter or Space: Opens the level.
- Press target: sm 32 px.
- The trail is a list, so a screen reader says how many levels there are and where each stands.
- The current page is the last item and plain text: it is told apart by not being a button, by its weight and by its colour.
- Folded levels are in a menu, "More levels" unless `moreLabel` says otherwise; they stay reachable, in order.
- A level is 32 px tall, below the touch minimum: on a phone the page's own back button is the main way up, and the trail is for seeing where one is.

| Contrast | Pair | Minimum | Light | Dark |
| --- | --- | --- | --- | --- |
| levels above | `text-muted` on `canvas` | 4.5:1 | 5.50:1 | 7.33:1 |
| current page | `text` on `canvas` | 4.5:1 | 15.19:1 | 15.31:1 |

Ratios are computed from @lingxia/view/theme and rounded down.

## Guidance

- Do: Start at the top of the hierarchy and end on the current page.
- Do: Use it on wide screens and for deep hierarchies; a two-level app needs only a back button.
- Don't: Use it for the steps of a task, or for history: it shows where a page is, not how the person got there.
- Don't: Make the current page a link.

## Not yet

| Missing | Needs | Meanwhile |
| --- | --- | --- |
| The current page announced as current. | a current-page state for assistive tech | The current page is the last item of the list and not a button. |

Related: Tabs, NavList, Menu.
