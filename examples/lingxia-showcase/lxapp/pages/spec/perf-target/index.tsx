import '../../../theme/index.css';
import type { View } from './$types';
import type { PageConfig } from '@lingxia/logic';

export const config = { title: { message: 'title.perfTarget' } } satisfies PageConfig;

// The page perf-lab's transition scene pushes and pops; its rows set the first frame's work.
export function render({ data }: View) {
  return (
    <page translate="no" data-testid="perf-target" className="bg-canvas text-text">
      <scroll data-testid="page-scroll" className="grow basis-0">
        <view className="w-full max-w-3xl self-center px-4 pt-5 pb-10 gap-4">
          {Array.from({ length: data.rows }, (_, i) => (
            <view key={String(i)} className="flex-row items-center gap-3 p-3 rounded-xl bg-surface border border-line">
              <image src={`public/perf/img-${String(i % 16).padStart(2, '0')}.png`} alt="" className="w-10 h-10 rounded-lg" />
              <view className="grow basis-0 min-w-0 gap-0.5">
                <text className="text-sm font-medium truncate">Row {i + 1}</text>
                <text className="text-xs text-muted truncate">Pushed and popped by the transition scene</text>
              </view>
            </view>
          ))}
        </view>
      </scroll>
    </page>
  );
}
