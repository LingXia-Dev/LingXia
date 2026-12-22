import { useLocal } from '@lingxia/view';
import { TreemapChart } from './TreemapChart';

const storage = [
  { kind: 'Media', item: 'Photos', gb: 48.2 },
  { kind: 'Media', item: 'Videos', gb: 31.5 },
  { kind: 'Media', item: 'Music', gb: 9.8 },
  { kind: 'Apps', item: 'Games', gb: 22.4 },
  { kind: 'Apps', item: 'Tools', gb: 6.1 },
  { kind: 'Apps', item: 'Social', gb: 4.3 },
  { kind: 'Documents', item: 'Projects', gb: 12.7 },
  { kind: 'Documents', item: 'Mail', gb: 3.9 },
  { kind: 'Documents', item: 'Notes', gb: 1.2 },
  { kind: 'System', item: 'System files', gb: 14.6 },
];
const gb = (value: number) => `${value.toFixed(1)} GB`;

/** What fills the disk, in groups: tap a tile to bring it forward. */
export function Storage() {
  const item = useLocal<string | null>(null);
  return (
    <TreemapChart rows={storage} x="item" y="gb" groupField="kind" formatValue={gb} label="Storage used by kind" title="Storage" description="154.7 GB of 256 GB"
      bind={item} size="lg" data-testid="storage" />
  );
}

const sales = [
  { product: 'Laptops', units: 420 }, { product: 'Phones', units: 380 }, { product: 'Tablets', units: 160 },
  { product: 'Monitors', units: 120 }, { product: 'Headphones', units: 90 }, { product: 'Cables', units: 40 },
];

/** Units sold by product, one color. */
export function Sales() {
  return <TreemapChart rows={sales} x="product" y="units" color={4} label="Units sold by product" title="Units sold" data-testid="sales" />;
}

export function Specimen() {
  return <TreemapChart rows={sales} x="product" y="units" label="Units sold by product" size="xs" className="w-28 self-center" />;
}
