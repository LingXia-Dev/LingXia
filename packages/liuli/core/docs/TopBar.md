<!-- Generated from the doc file by scripts/generate.mjs; do not edit. -->

# TopBar

A page's own header row: a way back, its title, a control at the middle, its actions at the end. Status: preview.

```ts
import { TopBar } from '@liulidesign/core/TopBar';
```

TopBar is the header row a page draws itself, for a page that shows no host navigation bar (`navigationBar: "none"`). It holds a control at the start (a way back, a menu), the page's title as a heading, a control at the middle (a SearchField, a segmented control) and the page's actions at the end. The start and the end share the room left over, so the middle stays at the bar's middle while everything fits; past that the bar wraps. The page already keeps its content clear of system bars; a host capsule floats over the bar's row, so the bar pads that side by the capsule's width.

## Examples

### Floating glass controls

```tsx
import { cx } from '@lingxia/view';
import { Said } from '../example';
import { IconButton } from '@liulidesign/core/IconButton';
import { TopBar } from '@liulidesign/core/TopBar';

const albums = [
  { name: 'Coast', className: 'bg-info/40' },
  { name: 'Orchard', className: 'bg-success/40' },
  { name: 'Harvest', className: 'bg-warning/40' },
  { name: 'Evening', className: 'bg-accent/40' },
];

/** Placed over the scroll, whose content starts below it and passes under it. */
export function Floating() {
  return (
    <Said>
      {say => (
        <view className="h-64 overflow-hidden rounded-container border border-line">
          <scroll className="flex-1" data-testid="floating-scroll">
            <view className="gap-3 px-4 pt-16 pb-4">
              {albums.map(album => (
                <view key={album.name} className={cx('h-24 justify-end rounded-container p-3', album.className)}>
                  <text className="text-body font-medium text-text">{album.name}</text>
                </view>
              ))}
            </view>
          </scroll>
          <view className="absolute inset-x-2 top-2">
            <TopBar glass heading="Albums" data-testid="floating"
              startContent={<IconButton icon="chevron-start" label="Back" variant="ghost" onClick={() => say('Back')} />}
              endContent={<IconButton icon="add" label="New album" variant="ghost" onClick={() => say('New album')} />}
            />
          </view>
        </view>
      )}
    </Said>
  );
}
```

### A way back, the title and actions

```tsx
import { Said } from '../example';
import { IconButton } from '@liulidesign/core/IconButton';
import { Item, ItemList } from '@liulidesign/core/Item';
import { TopBar } from '@liulidesign/core/TopBar';

const orders = [
  { id: '104', items: '3 items · Paid', when: 'Today' },
  { id: '103', items: '1 item · Shipped', when: 'Yesterday' },
  { id: '102', items: '2 items · Delivered', when: 'Mon' },
  { id: '101', items: '5 items · Delivered', when: '8 Nov' },
];

/** A page's header: a way back, its title, and its actions at the end. */
export function Standard() {
  return (
    <Said>
      {say => (
        <view className="overflow-hidden rounded-container border border-line bg-canvas">
          <TopBar
            startContent={<IconButton icon="chevron-start" label="Back" variant="ghost" onClick={() => say('Went back')} data-testid="orders-back" />}
            heading="Orders"
            endContent={[
              <IconButton key="filter" icon="filter" label="Filter" variant="ghost" onClick={() => say('Opened Filter')} data-testid="orders-filter" />,
              <IconButton key="add" icon="add" label="New order" variant="ghost" onClick={() => say('Created a new order')} data-testid="orders-add" />,
            ]}
            data-testid="orders-topbar"
          />
          <ItemList label="Orders" flush>
            {orders.map(order => (
              <Item
                key={order.id}
                label={`Order #${order.id}`}
                description={order.items}
                endContent={<text className="text-footnote text-muted">{order.when}</text>}
                hasChevron
                onClick={() => say(`Opened order #${order.id}`)}
              />
            ))}
          </ItemList>
        </view>
      )}
    </Said>
  );
}
```

### A search field at the middle

```tsx
import { useLocal } from '@lingxia/view';
import { unused } from '../example';
import { IconButton } from '@liulidesign/core/IconButton';
import { Item, ItemList } from '@liulidesign/core/Item';
import { SearchField } from '@liulidesign/core/SearchField';
import { TopBar } from '@liulidesign/core/TopBar';

const mail = [
  { from: 'Harbor Lights', subject: 'Your tickets for Saturday', when: '09:41' },
  { from: 'Kai Chen', subject: 'Photos from the coast walk', when: 'Yesterday' },
  { from: 'Trail Club', subject: 'November route and meeting point', when: 'Mon' },
];

/** A search field at the middle of the bar. */
export function WithSearch() {
  const query = useLocal('');
  return (
    <view className="overflow-hidden rounded-container border border-line bg-canvas">
      <TopBar
        heading="Mail"
        centerContent={<SearchField label="Search mail" labelHidden placeholder="Search mail" bind={query} data-testid="mail-search" />}
        endContent={<IconButton icon="add" label="New message" variant="ghost" onClick={unused} />}
        data-testid="mail-topbar"
      />
      <ItemList label="Inbox" flush>
        {mail.map(message => (
          <Item key={message.from} label={message.from} description={message.subject} endContent={<text className="text-footnote text-muted">{message.when}</text>} />
        ))}
      </ItemList>
    </view>
  );
}
```

## Props

| Prop | Type | Default | Description |
| --- | --- | --- | --- |
| `heading` | `Child` |  | The page's title: a string is drawn as its heading; a node is drawn as given. It follows `startContent`. |
| `startContent` | `Child` |  | At the start, before the heading: a way back, a menu. |
| `centerContent` | `Child` |  | At the bar's middle while everything fits: a SearchField, a segmented control. |
| `endContent` | `Child` |  | At the end: the page's actions, a row of IconButtons. |
| `glass` | `boolean` | `false` | Draws each occupied region as its own piece of glass; a button inside that names no variant is `ghost`. The bar does not float by itself: place it over the scroll, and pad the scroll by the bar's height. |
| `scrollEdgeEffect` | `TopBarScrollEdgeEffect` | `'auto'` | Only with `glass`: fades what scrolls under it at the bar's edge, unlike a View's own, which is `none` unless asked; `none` where the page masks its own scroll. |
| `className` | `string` |  |  |
| `data-testid` | `string` |  |  |

## Anatomy

| Part | Element | Required | Description |
| --- | --- | --- | --- |
| root | `<view>` | yes | The row, at least 44 pt tall, with a hairline under it. |
| start | `<view>` | yes | `startContent`, then the heading; it shares the room left over with `end`. |
| heading | `<text>` | no | A string `heading`: the page's title, a heading, cut short when it does not fit. |
| center | `<view>` | no | `centerContent`, at the bar's middle while everything fits. |
| end | `<view>` | yes | `endContent`, held to the end. |

## What an app may override

- `className`: classes merged after the component's own, so they win.
- Scale tokens it reads, set in the app's stylesheet under `@theme`: `--text-body`.
- Color roles it paints with, set by the theme: `line`, `surface`, `text`.

## Accessibility

- Pattern: none.
- Name: none; its content is read.
- Description: none.
- A string `heading` is the page's heading at level 1, so a screen reader can jump to it.
- Start and end follow the page's direction: in right-to-left the way back sits on the right.
- Each action is its own button, reached in order after the heading.

| Contrast | Pair | Minimum | Light | Dark |
| --- | --- | --- | --- | --- |
| title | `text` on `surface` | 4.5:1 | 16.26:1 | 13.87:1 |

Ratios are computed from @lingxia/view/theme and rounded down.

## Guidance

- Do: Draw either the host's navigation bar or a TopBar on a page, never both: set `navigationBar: "none"` in the config of a page that draws its own.
- Do: Name every icon-only action with its `label`.
- Do: With `glass`, leave out the `variant` of the buttons inside: they are `ghost`, since each region is already a glass surface.
- Do: Float a `glass` bar yourself: put it after the page's `<scroll>` in a `<view className="absolute inset-x-2 top-2">`, and pad the scroll's content by the bar's height, as in Floating.
- Don't: Put app-close or window controls in it; those belong to the host.
- Don't: Stack a second bar under the host's navigation bar for the page's actions; give the page a TopBar instead.

Related: IconButton, SearchField, ListDetail.
