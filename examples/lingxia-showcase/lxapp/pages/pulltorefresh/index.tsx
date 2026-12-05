import { cx, t } from '@lingxia/view';
import '../../theme/index.css';
import { Button } from '@liulidesign/core/Button';
import { MetadataList } from '@liulidesign/core/MetadataList';
import { Section } from '@liulidesign/core/Section';
import type { View } from './$types';

// Enough rows to scroll on a phone, so a pull below the top scrolls instead.
const ROWS = Array.from({ length: 24 }, (_, i) => i + 1);

export function render({ data, actions }: View) {
  const refreshing = Boolean(data.isRefreshing);
  const status = refreshing ? t('refresh.refreshing') : t('refresh.idle');
  const count = String(data.refreshCount ?? 0);
  const time = data.lastRefreshTime || t('pulltorefresh.never');
  return (
    <page title={t('title.pullToRefresh')} data-testid="pull-refresh-page" className="bg-canvas text-text">
      <scroll data-testid="page-scroll" className="grow basis-0">
        <view className="w-full max-w-3xl self-center px-4 pt-5 pb-10 gap-4">
          <text className="text-sm text-muted text-center line-clamp-3">{t('pulltorefresh.pullDownOnThis')}</text>
          <text data-testid="pull-refresh-title" className="text-xs text-muted text-center">
            {t('pulltorefresh.pullDownToRefresh')}
          </text>
          <Section title={t('pulltorefresh.refreshStatus')}>
            <MetadataList label={t('pulltorefresh.refreshStatus')} items={[
              { key: 'status', label: t('pulltorefresh.status'), value: status, content: <text data-testid="pull-refresh-status" className={cx('text-body font-medium', refreshing ? 'text-accent' : 'text-success')}>{status}</text> },
              { key: 'count', label: t('pulltorefresh.refreshCount'), value: count, content: <text data-testid="pull-refresh-count" className="text-body text-text">{count}</text> },
              { key: 'time', label: t('pulltorefresh.lastRefresh'), value: time, content: <text data-testid="pull-refresh-time" className="text-body text-text">{time}</text> },
            ]} />
          </Section>
          <Section title={t('pulltorefresh.apiControls')} description={t('pulltorefresh.controlRefreshProgrammatically')}>
            <Button variant="primary" data-testid="pull-refresh-start" isDisabled={refreshing} clickAction={actions.startRefresh} label="page.refresh()" />
            <Button data-testid="pull-refresh-stop" clickAction={actions.stopRefresh} label={t('pulltorefresh.finishRefresh')} />
          </Section>
          <Section title={t('pulltorefresh.sampleRows')} description={t('pulltorefresh.scrollThePageA')}>
            <view className="divide-y divide-line">
              {ROWS.map((row) => (
                <text key={String(row)} data-testid="pull-refresh-row" className="text-sm py-2.5">{t('video.row', { id: row })}</text>
              ))}
            </view>
          </Section>
        </view>
      </scroll>
    </page>
  );
}
