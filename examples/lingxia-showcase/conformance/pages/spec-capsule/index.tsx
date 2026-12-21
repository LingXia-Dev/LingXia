import { useEnv } from '@lingxia/view';
import type { PageConfig } from '@lingxia/view';

export const config = { navigationBar: 'none' } satisfies PageConfig;

// For specs only: a page of an lxapp that is not the host's home, without a navigation bar, so the
// capsule floats over it; its rect reads as x,y,width,height, or none.
export function render() {
  const capsule = useEnv().capsule;
  const state = capsule ? [capsule.x, capsule.y, capsule.width, capsule.height].join(',') : 'none';
  return (
    <page translate="no" data-testid="spec-capsule" className="bg-canvas">
      <view data-testid="spec-capsule-rect" data-state={state} className="w-px h-px" />
    </page>
  );
}
