import '../../../theme/index.css';
import { SpecVideo } from '../../../components/view-lab/spec-video';
import type { View } from './$types';
import type { PageConfig } from '@lingxia/logic';

export const config = {
  title: { message: 'title.specVideo' },
  orientation: 'auto',
} satisfies PageConfig;

// For specs only: not reachable from the app.
export function render({ data }: View) {
  return (
    <page translate="no" data-testid="spec-video" className="bg-canvas text-text">
      <scroll data-testid="page-scroll" className="grow basis-0">
        <view className="w-full max-w-3xl self-center px-4 pt-5 pb-10 gap-4">
          <SpecVideo packaged={data.packagedMedia} />
        </view>
      </scroll>
    </page>
  );
}
