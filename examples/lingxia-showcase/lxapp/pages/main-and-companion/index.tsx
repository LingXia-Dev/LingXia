import { t, useLocal, useView } from '@lingxia/view';
import { Split } from '@liulidesign/core/Split';
import { Button } from '@liulidesign/core/Button';
import { AdaptiveStatus } from '../../components/adaptive-status';
import '../../theme/index.css';

/** Split alone: the companion beside the main content on a wide screen, below it at a tabletop fold, in a sheet on a phone. */
export function render() {
  const { env } = useView();
  const notesOpen = useLocal(false);

  return (
    <page title={t('title.mainAndCompanion')} data-testid="adaptive-page">
      <AdaptiveStatus />
      <Split
        compact="sheet"
        bind={notesOpen}
        asideLabel={t('adaptive.liveNotes')}
        asideWidth={320}
        aside={
          <view className="p-4 gap-2">
            <text role="heading" headingLevel={2} className="text-sm font-semibold text-text">{t('adaptive.liveNotes')}</text>
            <text className="text-xs text-muted">{t('adaptive.liveNotesBody')}</text>
          </view>
        }
        data-testid="adaptive-split"
      >
        <view className="grow p-4 gap-3">
          <text className="text-base font-semibold text-text">{t('adaptive.mainContent')}</text>
          {/* Only a phone puts the companion in a sheet, so only a phone needs the way to open it. */}
          {env.sizeClass === 'compact' && (
            <Button
              variant="secondary"
              label={t('adaptive.openLiveNotes')}
              width="content"
              onClick={() => notesOpen.set(true)}
              data-testid="adaptive-open-notes"
            />
          )}
        </view>
      </Split>
    </page>
  );
}
