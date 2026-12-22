import { t, type MessageKey } from '@lingxia/view';
import { PageSection } from '../components/Layout';

// Each level drawn as Liuli's components use it: a lifted surface keeps its hairline in both
// themes, since a shadow alone barely shows on a dark page.

const levels: { name: MessageKey; use: MessageKey; className: string }[] = [
  { name: 'content.elevation.flat', use: 'content.elevation.flatUse', className: 'rounded-container border border-line bg-surface' },
  { name: 'content.elevation.resting', use: 'content.elevation.restingUse', className: 'rounded-container border border-line bg-surface-raised shadow-contact' },
  { name: 'content.elevation.raised', use: 'content.elevation.raisedUse', className: 'rounded-container border border-line bg-surface-overlay shadow-raised' },
];

export function Content() {
  return (
    <>
      <text className="text-body text-muted">{t('content.elevation.lead')}</text>
      <PageSection title={t('content.elevation.twoLevels')}>
        <view className="flex-row gap-4 py-2">
          <view className="grow basis-0 gap-2">
            <view className="h-28 items-center-safe justify-center-safe rounded-container border border-line bg-surface-overlay shadow-raised">
              <text className="text-footnote font-medium text-muted">{t('content.elevation.raised')}</text>
            </view>
            <text className="text-footnote text-muted">{t('content.elevation.menuOverPage')}</text>
          </view>
          <view className="grow basis-0 gap-2">
            <view className="h-28 justify-center-safe rounded-container bg-scrim px-3">
              <view className="h-20 items-center-safe justify-center-safe rounded-dialog border border-line bg-surface-overlay shadow-modal">
                <text className="text-footnote font-medium text-muted">{t('content.elevation.modal')}</text>
              </view>
            </view>
            <text className="text-footnote text-muted">{t('content.elevation.dialogOverScrim')}</text>
          </view>
        </view>
      </PageSection>
      <PageSection title={t('content.elevation.whenToUse')}>
        <view className="gap-6 py-2">
          {levels.map(level => (
            <view key={level.name} className={`min-h-24 justify-end gap-0.5 p-4 ${level.className}`}>
              <text className="text-body font-medium text-text">{t(level.name)}</text>
              <text className="text-footnote text-muted">{t(level.use)}</text>
            </view>
          ))}
          <view className="rounded-container bg-scrim p-4">
            <view className="min-h-24 justify-end gap-0.5 p-4 rounded-dialog border border-line bg-surface-overlay shadow-modal">
              <text className="text-body font-medium text-text">{t('content.elevation.modal')}</text>
              <text className="text-footnote text-muted">{t('content.elevation.modalUse')}</text>
            </view>
          </view>
        </view>
      </PageSection>
    </>
  );
}
