import { t, useLocal } from '@lingxia/view';
import { Button } from '@liulidesign/core/Button';
import { Checkbox } from '@liulidesign/core/Checkbox';
import { Dialog } from '@liulidesign/core/Dialog';
import { Select } from '@liulidesign/core/Select';
import type { ClearBrowsingDataInput, TimeRange } from '@lingxia/native';

const TIME_RANGES: readonly TimeRange[] = ['lastHour', 'last24Hours', 'last7Days', 'last4Weeks', 'allTime'];

export interface ClearDataDialogProps {
  isOpen: boolean;
  onOpenChange: (isOpen: boolean) => void;
  /** Clears what was chosen; the dialog closes once it settles. */
  onClear: (input: ClearBrowsingDataInput) => Promise<unknown>;
}

/** The browser's "Clear browsing data" form: a time range and what to clear. */
export function ClearDataDialog({ isOpen, onOpenChange, onClear }: ClearDataDialogProps) {
  const range = useLocal<string | null>('last24Hours');
  const history = useLocal(true);
  const cache = useLocal(true);
  const siteData = useLocal(false);
  const nothing = !history.value && !cache.value && !siteData.value;

  return (
    <Dialog
      isOpen={isOpen}
      onOpenChange={onOpenChange}
      label={t('privacy.clear.title')}
      size="sm"
      data-testid="clear-data-dialog"
      actions={
        <>
          <Button label={t('common.cancel')} onClick={() => onOpenChange(false)} />
          <Button
            label={t('privacy.clear.confirm')}
            variant="destructive"
            isDisabled={nothing}
            disabledMessage={t('privacy.clear.nothingSelected')}
            data-testid="clear-data-confirm"
            clickAction={async () => {
              await onClear({ timeRange: (range.value ?? 'last24Hours') as TimeRange, history: history.value, cache: cache.value, siteData: siteData.value });
              onOpenChange(false);
            }}
          />
        </>
      }
    >
      <view className="gap-4">
        <Select
          label={t('privacy.timeRange')}
          bind={range}
          items={TIME_RANGES.map((value) => ({ value, label: t(`privacy.range.${value}`) }))}
        />
        <view className="gap-2">
          <Checkbox label={t('privacy.history')} bind={history} />
          <Checkbox label={t('privacy.cache')} bind={cache} />
          <Checkbox label={t('privacy.siteData')} bind={siteData} />
        </view>
      </view>
    </Dialog>
  );
}
