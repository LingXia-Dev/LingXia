import type { PageConfig } from '@lingxia/view';
import type { View } from './$types';

export const config = { navigationBar: 'none', pullToRefresh: true } satisfies PageConfig;

const ROWS = Array.from({ length: 32 }, (_, i) => i + 1);

// For specs only: a page without a navigation bar, pulled to refresh. Bare canvas above the mark,
// so a sample there reads the page's floor; the mark shows where the page now sits. The button is
// below where a pull starts.
export function render({ actions }: View) {
  return (
    <page translate="no" data-testid="spec-pull" className="bg-canvas text-text">
      <scroll data-testid="page-scroll" className="grow basis-0">
        <view className="w-full pt-20 pb-10">
          <view data-testid="spec-pull-mark" className="w-full h-40 bg-text" />
          <button data-testid="spec-pull-finish" onClick={() => actions.finish()} className="m-4 rounded-lg bg-surface-sunken px-4 py-2">
            <text>Finish</text>
          </button>
          {ROWS.map(row => <text key={String(row)} className="px-4 py-2.5">{`Row ${row}`}</text>)}
        </view>
      </scroll>
    </page>
  );
}
