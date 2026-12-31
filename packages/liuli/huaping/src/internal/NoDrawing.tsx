import type { Child } from '@lingxia/view';
import type { HuapingMissingReason } from '../source/types';
import { Button } from '@liulidesign/core/Button';
import { EmptyState } from '@liulidesign/core/EmptyState';
import { Skeleton, SkeletonGroup } from '@liulidesign/core/Skeleton';
import { huapingText } from '../i18n/text';
import { stageRecipe as r } from './stage.recipe';
import type { LiveDrawing } from './useDrawing';

export const fileNotice = (reason: HuapingMissingReason) => reason === 'access-revoked'
  ? { title: huapingText('@huaping.file.revoked'), description: huapingText('@huaping.file.revoked.detail') }
  : { title: huapingText('@huaping.file.missing'), description: huapingText('@huaping.file.missing.detail') };

/** In place of a drawing that is still on its way, cannot be opened, or is not there. */
export function NoDrawing({ live, actions }: { live: Pick<LiveDrawing, 'hasFailed' | 'isMissing' | 'missing' | 'retry'>; actions?: Child }) {
  if (!live.hasFailed && !live.isMissing)
    return (
      <SkeletonGroup label={huapingText('@huaping.loading')} className={r.loading}>
        <Skeleton shape="block" className={r.loadingBlock} />
      </SkeletonGroup>
    );
  const words = live.missing ? fileNotice(live.missing) : { title: huapingText(live.isMissing ? '@huaping.missing' : '@huaping.failed') };
  return (
    <view role="status" className={r.failure}>
      <EmptyState size="sm" {...words} actions={live.missing || live.isMissing ? actions : <>
        <Button variant="secondary" label={huapingText('@huaping.retry')} onClick={live.retry} />
        {actions}
      </>} />
    </view>
  );
}
