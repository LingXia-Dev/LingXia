import { format, t, useLocal, useRequest, useView } from '@lingxia/view';
import { LineChart } from '@liulidesign/charts/LineChart';
import { Stat } from '@liulidesign/charts/Stat';
import { Badge } from '@liulidesign/core/Badge';
import { Banner } from '@liulidesign/core/Banner';
import { Card } from '@liulidesign/core/Card';
import { SegmentedControl } from '@liulidesign/core/SegmentedControl';
import { Table, type TableRow } from '@liulidesign/core/Table';
import type { View } from './$types';

type Period = 'week' | 'month';

/** A change between two totals, as the three things a Stat asks for. */
function change(now: number, was: number) {
  const moved = was === 0 ? 0 : ((now - was) / was) * 100;
  const direction = moved > 0.05 ? 'up' as const : moved < -0.05 ? 'down' as const : 'flat' as const;
  const delta = format.number(Math.abs(moved) / 100, { style: 'percent', maximumFractionDigits: 1 });
  return { delta, direction };
}

export function render({ actions }: View) {
  const { env } = useView();
  const period = useLocal<Period>('week');
  const report = useRequest(actions.load, { params: { period: period.value } });
  const isWide = env.sizeClass === 'regular';
  const money = (amount: number) => t('__KEY__.money', { amount: format.number(amount, { maximumFractionDigits: 0 }) });
  const stockBadge = (row: TableRow) => row.stock === 'in'
    ? <Badge label={t('__KEY__.stockIn')} tone="success" size="sm" />
    : row.stock === 'low'
      ? <Badge label={t('__KEY__.stockLow')} tone="warning" size="sm" />
      : <Badge label={t('__KEY__.stockOut')} tone="danger" size="sm" />;

  const value = report.value;
  const loading = value === undefined || value === null;
  const revenue = value?.days.reduce((sum, day) => sum + day.revenue, 0) ?? 0;
  const orders = value?.days.reduce((sum, day) => sum + day.orders, 0) ?? 0;
  const byRevenue = change(revenue, value?.previous.revenue ?? 0);
  const byOrders = change(orders, value?.previous.orders ?? 0);
  const versus = period.value === 'week' ? t('__KEY__.versusWeek') : t('__KEY__.versusMonth');
  const said = (name: string, by: ReturnType<typeof change>) => t('__KEY__.changeLabel', { name, direction: by.direction, delta: by.delta });
  const days = (value?.days ?? []).map(day => ({ ...day, label: format.date(day.day, 'monthDay', { timeZone: 'UTC' }) }));

  return (
    <page title={t('__KEY__.title')}>
      <scroll className="grow">
        <view className="gap-5 p-4">
          <view className={isWide ? 'flex-row items-end justify-between gap-3' : 'gap-3'}>
            <text role="heading" aria-level={1} className="text-title font-semibold tracking-tight text-text">{t('__KEY__.title')}</text>
            <SegmentedControl
              label={t('__KEY__.period')}
              bind={period}
              items={[{ value: 'week', label: t('__KEY__.week') }, { value: 'month', label: t('__KEY__.month') }]}
              className={isWide ? 'w-64' : undefined}
              data-testid="__PAGE__-period"
            />
          </view>

          {/* Shows only while the last load failed; the action loads again. */}
          <Banner error={report.error} fallback={t('__KEY__.failed')} action={{ label: t('__KEY__.retry'), onClick: () => { void report.reload(); } }} data-testid="__PAGE__-failed" />

          <view className={isWide ? 'grid grid-cols-2 gap-3' : 'gap-3'}>
            <Card padding="sm">
              <Stat label={t('__KEY__.revenue')} value={money(revenue)} delta={byRevenue.delta} deltaDirection={byRevenue.direction} deltaLabel={said(t('__KEY__.revenue'), byRevenue)} description={versus} isLoading={loading} size="sm" data-testid="__PAGE__-revenue" />
            </Card>
            <Card padding="sm">
              <Stat label={t('__KEY__.orders')} value={format.number(orders)} delta={byOrders.delta} deltaDirection={byOrders.direction} deltaLabel={said(t('__KEY__.orders'), byOrders)} description={versus} isLoading={loading} size="sm" data-testid="__PAGE__-orders" />
            </Card>
          </view>

          <Card>
            <LineChart
              rows={days}
              x="label"
              y="revenue"
              title={t('__KEY__.revenue')}
              label={t('__KEY__.revenueByDay')}
              description={t('__KEY__.byDay')}
              formatValue={money}
              isLoading={loading}
              data-testid="__PAGE__-trend"
            />
          </Card>

          <Card padding="none" className="overflow-hidden">
            <text role="heading" aria-level={2} className="px-4 pt-4 pb-3 text-body font-semibold text-text">{t('__KEY__.top')}</text>
            <Table
              label={t('__KEY__.top')}
              keyField="product"
              isLoading={loading}
              columns={[
                { field: 'product', header: t('__KEY__.product'), width: '2fr' },
                { field: 'stock', header: t('__KEY__.stock'), cell: stockBadge },
                { field: 'sold', header: t('__KEY__.sold'), align: 'end', width: 64, format: sold => format.number(Number(sold)) },
                { field: 'revenue', header: t('__KEY__.revenue'), align: 'end', width: 96, format: amount => money(Number(amount)) },
              ]}
              rows={value?.top ?? []}
              className="rounded-none border-x-0 border-b-0"
              data-testid="__PAGE__-top"
            />
          </Card>
        </view>
      </scroll>
    </page>
  );
}
