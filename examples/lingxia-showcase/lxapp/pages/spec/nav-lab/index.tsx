import '../../../theme/index.css';
import type { View } from './$types';
import type { PageConfig } from '@lingxia/logic';

export const config = { orientation: 'auto' } satisfies PageConfig;

export function render({ data }: View) {
  return (
    <page translate="no" data-testid="nav-lab" className="bg-canvas gap-2 p-4">
      <text data-testid="nav-lab-visible" className="text-sm">{data.visibleLog.join(' ')}</text>
      <text data-testid="nav-lab-shows" className="text-sm">{JSON.stringify(data.shows)}</text>
    </page>
  );
}
