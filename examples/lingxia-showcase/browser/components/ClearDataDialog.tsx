import { t, useLocal } from '@lingxia/view';
import { Button } from '@liulidesign/core/Button';
import { Checkbox } from '@liulidesign/core/Checkbox';
import { Dialog } from '@liulidesign/core/Dialog';
import { Select } from '@liulidesign/core/Select';
import type { ClearBrowsingDataInput, ClearingLimits, TimeRange } from '@lingxia/native';
import { clearingCalls, type ClearingKind } from '../shared/clearing';

const TIME_RANGES: readonly TimeRange[] = ['lastHour', 'last24Hours', 'last7Days', 'last4Weeks', 'allTime'];

export interface ClearDataDialogProps {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  /** How cache and site data are cleared; null while it is not known, then only the history is offered. */
  limits: ClearingLimits | null;
  /** Clears what was chosen, call after call, and answers what failed, or null when nothing went. */
  onClear: (calls: ClearBrowsingDataInput[]) => Promise<readonly ClearingKind[] | null>;
}

/** The browser's "Clear browsing data" form: a time range and what to clear. */
export function ClearDataDialog({ open, onOpenChange, limits, onClear }: ClearDataDialogProps) {
  const range = useLocal<string | null>('last24Hours');
  const history = useLocal(true);
  // Ticked by default only where it keeps to the range: else more goes than the range says.
  const chosenCache = useLocal<boolean | null>(null);
  const chosenSiteData = useLocal(false);
  const allTimeOnly = !!limits?.allTimeOnly;
  const cache = !!limits && (chosenCache.value ?? !allTimeOnly);
  const siteData = !!limits && chosenSiteData.value;
  const isWhole = (cache || siteData) && allTimeOnly;
  // The range is the history's alone then, and nobody's without it.
  const isRangeLocked = isWhole && !history.value;
  const kinds: ClearingKind[] = [];
  if (history.value) kinds.push('history');
  if (cache) kinds.push('cache');
  if (siteData) kinds.push('siteData');
  const failed = useLocal<readonly ClearingKind[]>([]);
  // It stays open while it clears: a failure is told in it.
  const running = useLocal(false);
  const change = (next: boolean) => {
    if (running.value) return;
    failed.set([]);
    onOpenChange(next);
  };

  return (
    <Dialog
      open={open}
      onOpenChange={change}
      closedBy={running.value ? 'none' : 'any'}
      label={t('privacy.clear.title')}
      size="sm"
      data-testid="clear-data-dialog"
      actions={
        <>
          <Button label={t('common.cancel')} disabled={running.value} onClick={() => change(false)} data-testid="clear-data-cancel" />
          <Button
            label={t('privacy.clear.confirm')}
            variant="destructive"
            disabled={kinds.length === 0}
            disabledMessage={t('privacy.clear.nothingSelected')}
            data-testid="clear-data-confirm"
            clickAction={async () => {
              const timeRange = (range.value ?? 'last24Hours') as TimeRange;
              failed.set([]);
              running.set(true);
              const left = await onClear(clearingCalls(kinds, timeRange, allTimeOnly))
                .catch(() => null)
                .finally(() => running.set(false)) ?? kinds;
              if (left.length === 0) onOpenChange(false);
              else failed.set(left);
            }}
          />
        </>
      }
    >
      <view className="gap-4">
        <Select
          label={t('privacy.timeRange')}
          value={isRangeLocked ? 'allTime' : range.value}
          onChange={(value) => range.set(value)}
          disabled={isRangeLocked}
          data-testid="clear-data-range"
          items={TIME_RANGES.map((value) => ({ value, label: t(`privacy.range.${value}`) }))}
        />
        <view className="gap-2">
          <Checkbox label={t('privacy.history')} bind={history} />
          {limits ? <Checkbox label={t('privacy.cache')} value={cache} onChange={(value) => chosenCache.set(value)} /> : null}
          {limits ? <Checkbox label={t('privacy.siteData')} bind={chosenSiteData} /> : null}
        </view>
        {isWhole ? (
          <text className="text-footnote text-muted" data-testid="clear-data-whole">
            {t('privacy.clear.wholeOnly', { history: history.value ? 'yes' : 'no' })}
          </text>
        ) : null}
        {limits?.includesAppPages && (cache || siteData) ? (
          <text className="text-footnote text-muted" data-testid="clear-data-apps">
            {t('privacy.clear.includesAppPages', { what: cache && siteData ? 'both' : cache ? 'cache' : 'cookies' })}
          </text>
        ) : null}
        {limits?.keepsOfflineData && siteData ? (
          <text className="text-footnote text-muted" data-testid="clear-data-offline">{t('privacy.clear.keepsOffline')}</text>
        ) : null}
        {limits?.keepsServerPasswords && siteData ? (
          <text className="text-footnote text-muted" data-testid="clear-data-passwords">{t('privacy.clear.keepsPasswords')}</text>
        ) : null}
        {failed.value.map((kind) => (
          <text key={kind} role="alert" className="text-footnote text-danger" data-testid={`clear-data-failed-${kind}`}>
            {t('privacy.clear.failed', { what: t(`privacy.${kind}`) })}
          </text>
        ))}
      </view>
    </Dialog>
  );
}
