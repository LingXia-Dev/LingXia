import { useLocal } from '@lingxia/view';
import '../../../theme/index.css';
import { Button } from '@liulidesign/core/Button';
import type { PageConfig } from '@lingxia/logic';

export const config = {
  title: { message: 'title.specOrphan' },
  orientation: 'auto',
} satisfies PageConfig;

// For specs only: a date field that leaves the page while its picker is open; the picker goes with it.
export function render() {
  const shown = useLocal(true);
  const day = useLocal('2026-10-21');
  return (
    <page translate="no" data-testid="spec-orphan" className="bg-canvas text-text">
      <scroll data-testid="page-scroll" className="grow basis-0">
        <view className="w-full max-w-3xl self-center px-4 pt-5 pb-10 gap-4">
          {shown.value
            ? <input data-testid="lab-orphan-date" bind={day} aria-label="Day" type="date" className="px-3 py-2 rounded-lg border border-line-strong bg-surface text-sm" />
            : <text data-testid="lab-orphan-gone" className="text-sm text-muted">The field is gone.</text>}
          <Button data-testid="lab-orphan-toggle" size="sm" variant="secondary" onClick={() => shown.set(!shown.value)} label={shown.value ? 'Remove the field' : 'Bring it back'} />
        </view>
      </scroll>
    </page>
  );
}
