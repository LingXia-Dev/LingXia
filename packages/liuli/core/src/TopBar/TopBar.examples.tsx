import { cx, useLocal } from '@lingxia/view';
import { Said, unused } from '../example';
import { IconButton } from '../IconButton/IconButton';
import { Item, ItemList } from '../Item/Item';
import { SearchField } from '../SearchField/SearchField';
import { TopBar } from './TopBar';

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

/** The tile: a title and an action, drawn at the tile's size. */
export function Specimen() {
  return (
    <view className="w-full overflow-hidden rounded-control border border-line bg-surface">
      <TopBar heading="Orders" endContent={<IconButton icon="add" size="sm" label="New order" disabled onClick={unused} />} />
    </view>
  );
}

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
