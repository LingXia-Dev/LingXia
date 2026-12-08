import { t, useElement, useLocal, useView, type MessageKey } from '@lingxia/view';
import { BarChart } from '@liulidesign/charts/BarChart';
import { LineChart } from '@liulidesign/charts/LineChart';
import { Sparkline } from '@liulidesign/charts/Sparkline';
import { Stat } from '@liulidesign/charts/Stat';
import { Badge } from '@liulidesign/core/Badge';
import { Card } from '@liulidesign/core/Card';
import { SegmentedControl } from '@liulidesign/core/SegmentedControl';
import { Table, type TableRow } from '@liulidesign/core/Table';

type Period = 'week' | 'month' | 'year';

const grouped = (value: number, decimals = 0) => value.toFixed(decimals).replace(/\B(?=(\d{3})+(?!\d))/g, ',');
const euros = (value: number) => `€${grouped(value)}`;

// Day and month names are worded while rendering; a row keeps only its place in the period.
const weekdays = ['mon', 'tue', 'wed', 'thu', 'fri', 'sat', 'sun'];
const months = ['jan', 'feb', 'mar', 'apr', 'may', 'jun', 'jul', 'aug', 'sep', 'oct', 'nov', 'dec'];

// A shop's sales, by period. Every figure on the page is derived from these rows.
// A day's or month's refund rate, in percent, wavering around the period's level.
const wobble = (level: number, index: number) => Math.round((level + ((index * 7) % 5 - 2) * 0.15) * 10) / 10;

const series: Record<Period, { at: number; revenue: number; orders: number; refunds: number }[]> = {
  week: [4120, 3980, 4460, 4710, 5240, 6130, 5380].map((revenue, index) => ({ at: index, revenue, orders: [58, 55, 63, 66, 74, 91, 79][index], refunds: wobble(1.9, index) })),
  month: [3650, 3820, 4010, 3760, 4240, 4980, 4420, 3890, 4050, 4310, 4120, 4690, 5520, 4870, 4020, 4180, 4460, 4290, 4830, 5710, 5060,
    4120, 3980, 4460, 4710, 5240, 6130, 5380, 4350, 4520].map((revenue, index) => ({ at: index, revenue, orders: Math.round(revenue / 68), refunds: wobble(2.3, index) })),
  year: [98400, 91200, 104800, 109300, 118700, 112400, 121900, 117600, 126300, 134800, 141200, 0].map((revenue, index) => ({ at: index, revenue, orders: Math.round(revenue / 67), refunds: wobble(2.2, index) }))
    .slice(0, 11),
};
const before: Record<Period, { revenue: number; orders: number; refunds: number }> = {
  week: { revenue: 31280, orders: 462, refunds: 2.4 },
  month: { revenue: 124600, orders: 1851, refunds: 2.1 },
  year: { revenue: 1038000, orders: 15820, refunds: 2.6 },
};
const versus: Record<Period, MessageKey> = { week: 'content.dashboard.vsLastWeek', month: 'content.dashboard.vsOctober', year: 'content.dashboard.vs2025' };

// How a period's orders split by channel; the bars are these shares of its total.
const channelShare: { channel: MessageKey; share: number }[] = [
  { channel: 'content.dashboard.web', share: 0.47 }, { channel: 'content.dashboard.app', share: 0.31 },
  { channel: 'content.dashboard.shops', share: 0.16 }, { channel: 'content.dashboard.partners', share: 0.06 },
];
const span: Record<Period, MessageKey> = { week: 'content.dashboard.last7Days', month: 'content.dashboard.last30Days', year: 'content.dashboard.yearSoFar' };

const products = (): TableRow[] => [
  { product: t('content.dashboard.linenShirt'), stock: 'in', sold: 412, revenue: 24308 },
  { product: t('content.dashboard.canvasTote'), stock: 'in', sold: 386, revenue: 9264 },
  { product: t('content.dashboard.woolBeanie'), stock: 'low', sold: 301, revenue: 8127 },
  { product: t('content.dashboard.leatherBelt'), stock: 'in', sold: 174, revenue: 9396 },
  { product: t('content.dashboard.rainJacket'), stock: 'out', sold: 139, revenue: 16541 },
];
const stock = (row: TableRow) => (row.stock === 'in' ? <Badge label={t('content.dashboard.inStock')} tone="success" size="sm" />
  : row.stock === 'low' ? <Badge label={t('content.dashboard.lowStock')} tone="warning" size="sm" /> : <Badge label={t('content.dashboard.soldOut')} tone="danger" size="sm" />);

/** A change between two numbers, as the three things a Stat asks for. */
function change(now: number, was: number, unit: 'percent' | 'points' = 'percent') {
  const moved = unit === 'percent' ? ((now - was) / was) * 100 : now - was;
  const size = Math.abs(moved).toFixed(1);
  const text = unit === 'percent' ? `${size}%` : t('content.dashboard.points', { value: size });
  return { delta: text, deltaDirection: moved > 0.05 ? 'up' as const : moved < -0.05 ? 'down' as const : 'flat' as const, moved, text };
}

export function Content() {
  const { env } = useView();
  const frame = useElement();
  const figure = useElement();
  const period = useLocal<Period>('week');
  const day = useLocal<string | null>(null);
  const label = (at: number) => period.value === 'week' ? t('content.dashboard.weekday', { day: weekdays[at] })
    : period.value === 'month' ? t('content.dashboard.novemberDay', { day: at + 1 }) : t('content.dashboard.month', { month: months[at] });
  const rows = series[period.value].map(row => ({ ...row, label: label(row.at) }));
  const revenue = rows.reduce((sum, row) => sum + row.revenue, 0);
  const orders = rows.reduce((sum, row) => sum + row.orders, 0);
  const refundRate = rows.reduce((sum, row) => sum + row.refunds, 0) / rows.length;
  const channels = channelShare.map(each => ({ channel: t(each.channel), orders: Math.round(orders * each.share) }));
  const was = before[period.value];
  const [byRevenue, byOrders, byBasket, byRefunds] = [
    change(revenue, was.revenue), change(orders, was.orders), change(revenue / orders, was.revenue / was.orders), change(refundRate, was.refunds, 'points'),
  ];
  const words = (name: string, by: ReturnType<typeof change>) => t('content.dashboard.deltaWords', { name, direction: by.deltaDirection, change: by.text, versus: t(versus[period.value]) });
  const [revenueName, ordersName, basketName, refundsName] = [t('content.dashboard.revenue'), t('content.dashboard.orders'), t('content.dashboard.averageOrder'), t('content.dashboard.refundRate')];
  const over = (name: string) => t('content.dashboard.overThePeriod', { name });
  const width = frame.box?.width ?? (env.sizeClass === 'regular' ? 900 : 328);
  const isWide = width >= 640;
  // A tile holds its figure whole: the widest, measured in the Stat's type, plus the card's padding and border.
  const figures = [euros(revenue), grouped(orders), `€${grouped(revenue / orders, 2)}`, `${refundRate.toFixed(1)}%`];
  const tile = (figure.box?.width ?? 0) + 26;
  const perRow = isWide && width >= tile * 4 + 36 ? 4 : width >= tile * 2 + 12 ? 2 : 1;
  // Each tile shows its trend, so its sparkline fits its own range: an area would be measured from zero.
  const spark = (values: readonly number[], label: string) => <Sparkline values={values} curve="smooth" hasEndDot label={label} />;

  return (
    <view ref={frame} className="gap-5">
      <view className="gap-3">
        <view className="flex-row items-end justify-between gap-3">
          <view className="gap-0.5">
            <text role="heading" aria-level={1} className="text-title font-semibold tracking-tight text-text">{t('content.dashboard.sales')}</text>
            <text className="text-footnote text-muted">{t('content.dashboard.store')}</text>
          </view>
        </view>
        <SegmentedControl
          label={t('content.dashboard.period')}
          value={period.value}
          onChange={next => { period.set(next as Period); day.set(null); }}
          items={[{ value: 'week', label: t('content.dashboard.week') }, { value: 'month', label: t('content.dashboard.monthPeriod') }, { value: 'year', label: t('content.dashboard.year') }]}
          className={isWide ? 'w-80' : undefined}
          data-testid="period"
        />
      </view>

      <view className={perRow === 4 ? 'grid grid-cols-4 gap-3' : perRow === 2 ? 'grid grid-cols-2 gap-3' : 'gap-3'} data-testid="stats">
        <Card padding="sm"><Stat label={revenueName} value={euros(revenue)} delta={byRevenue.delta} deltaDirection={byRevenue.deltaDirection} deltaLabel={words(revenueName, byRevenue)} description={t(versus[period.value])} chart={spark(rows.map(row => row.revenue), over(revenueName))} size="sm" data-testid="stat-revenue" /></Card>
        <Card padding="sm"><Stat label={ordersName} value={grouped(orders)} delta={byOrders.delta} deltaDirection={byOrders.deltaDirection} deltaLabel={words(ordersName, byOrders)} description={t(versus[period.value])} chart={spark(rows.map(row => row.orders), over(ordersName))} size="sm" data-testid="stat-orders" /></Card>
        <Card padding="sm"><Stat label={basketName} value={`€${grouped(revenue / orders, 2)}`} delta={byBasket.delta} deltaDirection={byBasket.deltaDirection} deltaLabel={words(basketName, byBasket)} description={t(versus[period.value])} chart={spark(rows.map(row => row.revenue / row.orders), over(basketName))} size="sm" data-testid="stat-basket" /></Card>
        <Card padding="sm"><Stat label={refundsName} value={`${refundRate.toFixed(1)}%`} delta={byRefunds.delta} deltaDirection={byRefunds.deltaDirection} deltaTone={byRefunds.moved > 0 ? 'negative' : 'positive'} deltaLabel={words(refundsName, byRefunds)} description={t(versus[period.value])} chart={spark(rows.map(row => row.refunds), over(refundsName))} size="sm" data-testid="stat-refunds" /></Card>
      </view>

      <view className={isWide ? 'grid grid-cols-[2fr_1fr] gap-3' : 'gap-3'}>
        <Card>
          <LineChart
            rows={rows}
            x="label"
            y="revenue"
            label={t('content.dashboard.revenueByDay')}
            title={revenueName}
            description={period.value === 'year' ? t('content.dashboard.byMonth') : t('content.dashboard.byDay')}
            formatValue={euros}
            curve={period.value === 'week' ? 'straight' : 'smooth'}
            value={day.value}
            onChange={day.set}
            data-testid="revenue-chart"
          />
        </Card>
        <Card>
          <BarChart rows={channels} x="channel" y="orders" label={t('content.dashboard.ordersByChannel')} title={t('content.dashboard.ordersByChannel')} description={t(span[period.value])} formatValue={value => grouped(value)} size={isWide ? 'md' : 'sm'} data-testid="channels" />
        </Card>
      </view>

      {/* Titled inside its card, as the charts are; the table gives up its own frame to the card's. */}
      <Card padding="none" className="overflow-hidden">
        <view className="gap-0.5 px-4 pt-4 pb-3">
          <text role="heading" aria-level={2} className="text-body font-semibold text-text">{t('content.dashboard.topProducts')}</text>
          <text className="text-footnote text-muted">{t(span[period.value])}</text>
        </view>
        <Table
          label={t('content.dashboard.topProducts')}
          keyField="product"
          columns={[
            { field: 'product', header: t('content.dashboard.product'), width: '2fr' },
            { field: 'stock', header: t('content.dashboard.stock'), renderCell: stock },
            { field: 'sold', header: t('content.dashboard.sold'), align: 'end', width: 64, format: value => grouped(Number(value)) },
            { field: 'revenue', header: revenueName, align: 'end', width: 88, format: value => euros(Number(value)) },
          ]}
          rows={products()}
          className="rounded-none border-x-0 border-b-0"
          data-testid="products"
        />
      </Card>
      <view aria-hidden className="absolute size-0 overflow-hidden opacity-0 flex-row">
        <text ref={figure} className="shrink-0 whitespace-nowrap text-title font-semibold tracking-tight tabular-nums">{figures.reduce((most, each) => (each.length > most.length ? each : most))}</text>
      </view>
    </view>
  );
}
