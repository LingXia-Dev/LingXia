import '../../../theme/index.css';
import type { View } from './$types';
import type { PageConfig } from '@lingxia/logic';

export const config = {
  title: { message: 'title.specStall' },
  orientation: 'auto',
} satisfies PageConfig;

export function render({ data }: View) {
  return (
    <page translate="no" data-testid="spec-stall" className="bg-canvas items-center justify-center">
      <text data-testid="spec-stall-ready" className="text-sm text-muted">{data.ready ? 'First state arrived' : ''}</text>
    </page>
  );
}
