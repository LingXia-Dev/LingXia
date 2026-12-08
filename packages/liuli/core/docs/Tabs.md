<!-- Generated from the doc file by scripts/generate.mjs; do not edit. -->

# Tabs

A row of tabs over one panel. Status: preview.

```ts
import { Tabs } from '@liulidesign/core/Tabs';
```

Tabs switch one area between a few peers, sections of a page; modes of one view are a SegmentedControl. The tabs share the row equally, and a single indicator slides to the chosen one. No label is cut: a tab is never narrower than its label, and a row that cannot hold them scrolls.

## Examples

### Sections of a page

```tsx
import { useLocal } from '@lingxia/view';
import { Tabs } from '@liulidesign/core/Tabs';

const sections = [
  { value: 'overview', label: 'Overview' },
  { value: 'activity', label: 'Activity' },
  { value: 'members', label: 'Members' },
];
const summaries: Record<string, string> = {
  overview: 'Three notebooks, 128 notes, last edited this morning.',
  activity: 'Ana edited "Q3 plan" and two others today.',
  members: 'Ana Lima, Kai Chen and Mira Patel can edit.',
};

/** Sections of one page: the underline slides to the chosen tab. */
export function Sections() {
  const section = useLocal('overview');
  return (
    <Tabs label="Project" items={sections} bind={section} data-testid="project">
      <text className="text-body text-muted">{summaries[section.value]}</text>
    </Tabs>
  );
}
```

### Icons, a count, and icon-only tabs

```tsx
import { useLocal } from '@lingxia/view';
import { Tabs } from '@liulidesign/core/Tabs';

const boxes = [
  { value: 'inbox', label: 'Inbox', icon: 'mail', badge: '3' },
  { value: 'starred', label: 'Starred', icon: 'star', selectedIcon: 'star-filled' },
  { value: 'sent', label: 'Sent', icon: 'send' },
] as const;
const layouts = [
  { value: 'list', label: 'List', icon: 'list', isLabelHidden: true },
  { value: 'grid', label: 'Grid', icon: 'grid', isLabelHidden: true },
] as const;

/** Tabs that lead with an icon, one with a count read as part of its name; and icon-only tabs, still named by their labels. */
export function Icons() {
  const box = useLocal('inbox');
  const layout = useLocal('list');
  return (
    <view className="gap-6">
      <Tabs label="Mail" items={boxes} bind={box} data-testid="mail" />
      <Tabs label="Layout" items={layouts} bind={layout} className="self-start" data-testid="layout" />
    </view>
  );
}
```

### Tabs as wide as their labels, in a row that scrolls

```tsx
import { useLocal } from '@lingxia/view';
import { Tabs } from '@liulidesign/core/Tabs';

const settings = [
  { value: 'general', label: 'General' }, { value: 'notifications', label: 'Notifications' }, { value: 'privacy', label: 'Privacy and security' },
  { value: 'billing', label: 'Billing' }, { value: 'integrations', label: 'Integrations' }, { value: 'advanced', label: 'Advanced' },
];

/** More tabs than a phone has room for: each is as wide as its label and the row scrolls. */
export function Fitted() {
  const tab = useLocal('general');
  return (
    <Tabs label="Settings" items={settings} bind={tab} tabWidth="content" data-testid="settings">
      <text className="text-body text-muted">{settings.find(item => item.value === tab.value)?.label}</text>
    </Tabs>
  );
}
```

## Props

| Prop | Type | Default | Description |
| --- | --- | --- | --- |
| `bind` | `Local<string>` |  | A View-local cell the control reads and writes; use it or `value` with `onChange`. |
| `value` | `string` |  | The chosen tab's value. |
| `onChange` | `((value: string) => void)` |  | Runs with the tab chosen by a tap or by arrowing onto it. |
| `label` (required) | `string` |  | Names the tab list for assistive tech: "Range", "Sections". |
| `items` (required) | `readonly TabItem[]` |  | The tabs, in order. |
| `tabWidth` | `TabsWidth` | `'equal'` | How wide a tab is. `content` suits many tabs or long labels. |
| `children` | `Child` |  | The chosen tab's panel. |
| `className` | `string` |  |  |
| `data-testid` | `string` |  | On the tab list; each tab gets `<testid>-<value>`, the panel `<testid>-panel`. |

- `bind` | `value` + `onChange`: props from one side only.

## Anatomy

| Part | Element | Required | Description |
| --- | --- | --- | --- |
| frame | `<view>` | yes | What the row fits in, around the scroll that holds it. |
| list | `<view>` | yes | The tab list: one Tab stop, named by `label`; it carries the underline rule. |
| track | `<view>` | yes | Holds the indicator; mirrors in right-to-left so it slides toward the end. |
| indicator | `<view>` | yes | The underline, one tab wide, sliding to the chosen tab. |
| tab | `<button>` | yes | One tab per item; its text is its name. |
| panel | `<view>` | no | The chosen tab's content from `children`, named after that tab. |

## What an app may override

- `className`: classes merged after the recipe's, so they win.
- The recipe, `tabsRecipe` from `@liulidesign/core/Tabs/recipe`: the classes of each part, to style an element of your own to match. The component does not read a changed copy.
- Scale tokens it reads, set in the app's stylesheet under `@theme`: `--spacing-control-md`, `--text-caption`, `--text-footnote`, `--radius-control`.
- Colour roles it paints with, set by the theme pack: `accent`, `focus`, `line`, `text`, `text-muted`.

## Accessibility

- Pattern: tabs.
- Name: label.
- Description: none.
- States: selected (from value or bind); disabled (from items[].isDisabled).
- Tab: Into the row, on the chosen tab; again, on to the panel..
- Left, Right: The previous or next tab, chosen on arrival; wraps at the ends..
- Home, End: The first or last tab..
- Press target: md 40 px.
- The chosen state is in the text weight and colour and in the indicator, never in colour alone.

| Contrast | Pair | Minimum | Light | Dark |
| --- | --- | --- | --- | --- |
| chosen tab text | `text` on `surface` | 4.5:1 | 16.26:1 | 13.87:1 |
| other tabs' text | `text-muted` on `surface` | 4.5:1 | 5.89:1 | 6.64:1 |
| underline | `accent` on `surface` | 3:1 | 5.62:1 | 6.19:1 |

Ratios are computed from @lingxia/view/theme and rounded down.

## Guidance

- Do: Keep to two to five short labels that fit the row.
- Do: At large text, expect the row to scroll rather than cut a label; put the tab people need first at the start.
- Do: Use a SegmentedControl, not tabs, to switch one view between modes or to filter a list.
- Don't: Use tabs for steps someone must finish in order.
- Don't: Put actions in a tab row; a tab only switches what is shown.

## Not yet

| Missing | Needs | Meanwhile |
| --- | --- | --- |
| An indicator that changes width as it slides between fitted tabs. | a transition on a box's width | It slides to the chosen tab and takes that tab's width at once. |
| Fitted tabs on a host built before `useElement().box`. | a newer host | The tabs are drawn and work; the indicator is not shown, and the chosen tab is told by its darker label. |

Related: SegmentedControl, Button, Menu.
