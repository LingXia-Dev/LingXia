import { Button } from '@liulidesign/core/Button';
import type { PageConfig } from '@lingxia/logic';

export const config = {
  title: { message: 'title.home' },
} satisfies PageConfig;

// The recovery specs push their failing pages from here, so Go back has a page to return to.
export function render() {
  return (
    <page translate="no" data-testid="conformance-home" className="bg-canvas text-text">
      <scroll data-testid="page-scroll" className="grow basis-0">
        <view className="w-full max-w-3xl self-center px-4 pt-5 pb-10 gap-2">
          <Button data-testid="lab-recovery-open" size="sm" variant="secondary" to={{ page: 'spec-fault' }} label="Open the failing page" />
          <Button data-testid="lab-recovery-stall" size="sm" variant="secondary" to={{ page: 'spec-stall' }} label="Open the page that never loads" />
          <Button data-testid="lab-recovery-break" size="sm" variant="secondary" to={{ page: 'spec-break' }} label="Open the page whose update fails" />
        </view>
      </scroll>
    </page>
  );
}
