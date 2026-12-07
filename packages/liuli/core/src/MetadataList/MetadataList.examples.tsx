import { Badge } from '../Badge/Badge';
import { MetadataList, type MetadataListProps } from './MetadataList';

/** What is known about a record: the labels in one column, the values in the next. */
export function Invoice() {
  return (
    <MetadataList
      label="Invoice details"
      items={[
        { id: 'customer', label: 'Customer', value: 'Blue Harbor Ltd' },
        { id: 'status', label: 'Status', value: <Badge label="Overdue" tone="danger" size="sm" /> },
        { id: 'issued', label: 'Issued', value: '9 October 2026' },
        { id: 'due', label: 'Due', value: '9 November 2026' },
        { id: 'address', label: 'Billing address', value: '14 Quay Street, Harbour Buildings, Unit 3, Bristol BS1 4DA' },
      ]}
      data-testid="invoice"
    />
  );
}

/** Each label over its value, two to a line: for a few short facts at the top of a page. */
export function Stacked() {
  return (
    <MetadataList
      label="File details"
      layout="stacked"
      items={[
        { id: 'size', label: 'Size', value: '4.2 MB' },
        { id: 'kind', label: 'Kind', value: 'PDF document' },
        { id: 'created', label: 'Created', value: '12 March 2026' },
        { id: 'owner', label: 'Owner', value: 'Ana Lima' },
      ]}
      data-testid="file"
    />
  );
}

/** A long record shortened to its first facts, with the rest a press away. */
export function Shortened() {
  return (
    <MetadataList
      label="Photo details"
      maxItems={4}
      items={[
        { id: 'taken', label: 'Taken', value: '3 May 2026, 18:42' },
        { id: 'camera', label: 'Camera', value: 'Pixel 9 Pro' },
        { id: 'lens', label: 'Lens', value: '24 mm f/1.7' },
        { id: 'size', label: 'Size', value: '4032 × 3024, 3.8 MB' },
        { id: 'iso', label: 'ISO', value: '64' },
        { id: 'shutter', label: 'Shutter', value: '1/250 s' },
        { id: 'place', label: 'Place', value: 'Dunas de Corralejo, Fuerteventura' },
      ]}
      data-testid="photo"
    />
  );
}

/** The home tile. */
export function Specimen() {
  return <MetadataList label="Details" className="w-32" items={[{ id: 'a', label: 'Size', value: '4.2 MB' }, { id: 'b', label: 'Kind', value: 'PDF' }]} />;
}

/** The playground's props that are not plain values. */
export function playground() {
  return {
    items: [
      { id: 'customer', label: 'Customer', value: 'Blue Harbor Ltd' },
      { id: 'status', label: 'Status', value: <Badge label="Overdue" tone="danger" size="sm" /> },
      { id: 'issued', label: 'Issued', value: '9 October 2026' },
      { id: 'due', label: 'Due', value: '9 November 2026' },
    ],
  } satisfies Partial<MetadataListProps>;
}
