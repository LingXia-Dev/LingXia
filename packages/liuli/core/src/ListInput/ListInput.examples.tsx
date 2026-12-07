import { useLocal } from '@lingxia/view';
import { unused } from '../example';
import { reorder } from '../reorder';
import { Select } from '../Select/Select';
import { TextInput } from '../TextInput/TextInput';
import { ListInput, type ListInputProps } from './ListInput';

interface Phone { id: string; kind: string; number: string }
const kinds = [{ value: 'mobile', label: 'Mobile' }, { value: 'home', label: 'Home' }, { value: 'work', label: 'Work' }];

/** Phone numbers: each row is a kind and a number; one row always stays, and four is the most. */
export function Phones() {
  const phones = useLocal<readonly Phone[]>([
    { id: 'p1', kind: 'mobile', number: '912 345 678' },
    { id: 'p2', kind: 'work', number: '' },
  ]);
  const next = useLocal(3);
  const change = (index: number, patch: Partial<Phone>) => phones.set(phones.value.map((phone, at) => (at === index ? { ...phone, ...patch } : phone)));
  return (
    <ListInput
      label="Phone numbers"
      description="We call only about a delivery."
      rowKeys={phones.value.map(phone => phone.id)}
      renderRow={index => (
        // At large text the kind keeps its words whole and the number wraps under it.
        <view className="flex-row flex-wrap gap-2">
          <Select label={`Kind of phone ${index + 1}`} isLabelHidden items={kinds} value={phones.value[index].kind} onChange={kind => change(index, { kind: kind ?? undefined })} className="min-w-28" />
          <TextInput label={`Phone ${index + 1}`} isLabelHidden type="tel" placeholder="Number" value={phones.value[index].number} onChange={number => change(index, { number })} className="grow basis-32" data-testid={`phone-${index + 1}`} />
        </view>
      )}
      onAdd={() => { phones.set([...phones.value, { id: `p${next.value}`, kind: 'mobile', number: '' }]); next.set(next.value + 1); }}
      addLabel="Add a phone number"
      onRemove={index => phones.set(phones.value.filter((_, at) => at !== index))}
      removeLabel={index => `Remove phone ${index + 1}`}
      min={1}
      max={4}
      data-testid="phones"
    />
  );
}

interface Line { id: string; item: string; quantity: string; price: string }

/** Line items: an item, a quantity and a price in every row, each headed once and lined up down the rows. */
export function LineItems() {
  const lines = useLocal<readonly Line[]>([
    { id: 'i1', item: 'Oak shelf', quantity: '2', price: '48.00' },
    { id: 'i2', item: 'Wall brackets', quantity: '4', price: '6.50' },
  ]);
  const next = useLocal(3);
  const change = (index: number, patch: Partial<Line>) => lines.set(lines.value.map((line, at) => (at === index ? { ...line, ...patch } : line)));
  return (
    <ListInput
      label="Items"
      columns={[{ label: 'Item', grow: 3 }, { label: 'Qty' }, { label: 'Price', grow: 1.5 }]}
      rowKeys={lines.value.map(line => line.id)}
      renderRow={index => [
        <TextInput key="item" label={`Item ${index + 1}`} isLabelHidden value={lines.value[index].item} onChange={item => change(index, { item })} data-testid={`item-${index + 1}`} />,
        <TextInput key="quantity" label={`Quantity ${index + 1}`} isLabelHidden type="number" value={lines.value[index].quantity} onChange={quantity => change(index, { quantity })} />,
        <TextInput key="price" label={`Price ${index + 1}`} isLabelHidden type="number" value={lines.value[index].price} onChange={price => change(index, { price })} />,
      ]}
      onAdd={() => { lines.set([...lines.value, { id: `i${next.value}`, item: '', quantity: '1', price: '' }]); next.set(next.value + 1); }}
      addLabel="Add an item"
      onRemove={index => lines.set(lines.value.filter((_, at) => at !== index))}
      removeLabel={index => `Remove item ${index + 1}`}
      min={1}
      data-testid="lines"
    />
  );
}

/** Nothing yet, and required: the error says what to add. */
export function Links() {
  const links = useLocal<readonly { id: string; url: string }[]>([]);
  const next = useLocal(1);
  return (
    <ListInput
      label="Links"
      isRequired
      status={links.value.length === 0 ? { type: 'error', message: 'Add at least one link.' } : undefined}
      rowKeys={links.value.map(link => link.id)}
      renderRow={index => (
        <TextInput label={`Link ${index + 1}`} isLabelHidden type="text" autoCapitalize="none" placeholder="https://" value={links.value[index].url} onChange={url => links.set(links.value.map((link, at) => (at === index ? { ...link, url } : link)))} />
      )}
      onAdd={() => { links.set([...links.value, { id: `l${next.value}`, url: '' }]); next.set(next.value + 1); }}
      addLabel="Add a link"
      onRemove={index => links.set(links.value.filter((_, at) => at !== index))}
      removeLabel={index => `Remove link ${index + 1}`}
      data-testid="links"
    />
  );
}

/** Stops on a route, in the order they are driven: each row's grip moves it. */
export function Ordered() {
  const stops = useLocal<readonly { id: string; place: string }[]>([
    { id: 's1', place: 'Depot' },
    { id: 's2', place: 'Market Street' },
    { id: 's3', place: 'Harbour' },
  ]);
  const next = useLocal(4);
  return (
    <ListInput
      label="Stops"
      description="Drag a stop by its grip, or use the arrow keys on it."
      rowKeys={stops.value.map(stop => stop.id)}
      renderRow={index => (
        <TextInput label={`Stop ${index + 1}`} isLabelHidden value={stops.value[index].place} onChange={place => stops.set(stops.value.map((stop, at) => (at === index ? { ...stop, place } : stop)))} data-testid={`stop-${stops.value[index].id}`} />
      )}
      onAdd={() => { stops.set([...stops.value, { id: `s${next.value}`, place: '' }]); next.set(next.value + 1); }}
      addLabel="Add a stop"
      onRemove={index => stops.set(stops.value.filter((_, at) => at !== index))}
      removeLabel={index => `Remove stop ${index + 1}`}
      onReorder={event => stops.set(reorder(stops.value, event))}
      reorderLabel={index => `Move stop ${index + 1}`}
      min={2}
      data-testid="stops"
    />
  );
}

export function StateDisabled() {
  return (
    <ListInput
      label="Phone numbers"
      isDisabled
      disabledMessage="Ask an admin to change these."
      rowKeys={['p1']}
      renderRow={() => <TextInput label="Phone 1" isLabelHidden isDisabled value="+351 912 345 678" onChange={unused} />}
      onAdd={unused}
      addLabel="Add a phone number"
      onRemove={unused}
      removeLabel={index => `Remove phone ${index + 1}`}
    />
  );
}

/** The home tile. */
export function Specimen() {
  return (
    <view className="w-full gap-1.5">
      <view className="flex-row items-center gap-1.5">
        <view className="h-6 grow basis-0 rounded-control border border-line-strong bg-surface" />
        <view className="size-3 rounded-full bg-text/20" />
      </view>
      <view className="flex-row items-center gap-1.5">
        <view className="h-6 grow basis-0 rounded-control border border-line-strong bg-surface" />
        <view className="size-3 rounded-full bg-text/20" />
      </view>
      <view className="h-5 w-14 rounded-control border border-line bg-surface" />
    </view>
  );
}

/** The playground's props that are not plain values. */
export function playground() {
  return {
    rowKeys: ['p1', 'p2'],
    renderRow: (index: number) => <TextInput label={`Phone ${index + 1}`} isLabelHidden type="tel" placeholder="Number" value="" onChange={unused} />,
    onAdd: unused,
    onRemove: unused,
    removeLabel: (index: number) => `Remove phone ${index + 1}`,
  } satisfies Partial<ListInputProps>;
}
