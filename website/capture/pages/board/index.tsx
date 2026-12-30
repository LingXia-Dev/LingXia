import { cx, format, useEnv, useLocal } from '@lingxia/view';
import type { PageConfig } from '@lingxia/view';
import { GaugeChart } from '@liulidesign/charts/GaugeChart';
import { Heatmap } from '@liulidesign/charts/Heatmap';
import { LineChart } from '@liulidesign/charts/LineChart';
import { PieChart } from '@liulidesign/charts/PieChart';
import { Stat } from '@liulidesign/charts/Stat';
import { SegmentedControl } from '@liulidesign/core/SegmentedControl';
import { words } from '../../shared/words';

export const config = { navigationBar: 'none' } satisfies PageConfig;

const card = 'rounded-2xl border border-line bg-surface p-5';
const hours = ['7', '9', '11', '13', '15', '17', '19'];

/** One page for a phone and a desktop window: cards in a column, or side by side. */
export function render() {
  const env = useEnv();
  const w = words(env.language).board;
  const year = useLocal('this');
  const wide = env.sizeClass === 'regular';
  const months = w.months.map((month, i) => ({ month, now: [1840, 3260, 4380, 4710, 2690, 1540][i]!, before: [1610, 2870, 4050, 4120, 2480, 1320][i]! }));
  const starts = w.starts.map((name, i) => ({ name, n: [7820, 5160, 3410, 2030][i]! }));
  const goals = w.rings.map((name, i) => ({ name, done: [42, 17, 26][i]!, of: [50, 24, 45][i]! }));
  const busy = w.week.flatMap((day, y) => hours.map((hour, x) => ({ day, hour, n: Math.round(80 * Math.exp(-((x - 2) ** 2) / 5) * (y > 4 ? 1.25 : 0.55) + 34 * Math.exp(-((x - 5) ** 2) / 2) + ((x * 5 + y * 3) % 7)) })));
  return (
    <page title={w.title} className="bg-canvas">
      <scroll className="grow basis-0">
        <view className={cx('gap-4', wide ? 'p-8' : 'px-5 pt-3 pb-8')}>
          <view className={cx('gap-4 pb-1', wide && 'flex-row items-end justify-between')}>
            <view className="gap-1">
              <text role="heading" aria-level={1} className="text-3xl font-bold text-text">{w.title}</text>
              <text className="text-base text-muted">{w.note}</text>
            </view>
            <view className={cx(wide && 'w-64')}>
              <SegmentedControl label={w.title} bind={year} items={[{ value: 'this', label: w.year }, { value: 'last', label: w.last }]} />
            </view>
          </view>
          <view className="flex-row gap-4">
            {w.stats.slice(0, wide ? 3 : 2).map(([label, value, delta, way]) => (
              <view key={label} className={`${card} grow basis-0`}>
                <Stat label={label!} value={value!} delta={delta!} deltaDirection={way === 'up' ? 'up' : 'down'} deltaLabel={`${delta} ${w.vs}`} {...(wide ? { description: w.vs } : {})} />
              </view>
            ))}
          </view>
          <view className={cx('gap-4', wide && 'flex-row')}>
            <view className={cx(card, wide && 'grow-2 basis-0')}>
              <LineChart rows={months} x="month" y={[{ field: 'now', label: w.year }, { field: 'before', label: w.last }]} title={w.visits} curve="smooth" size={wide ? 'md' : 'sm'} />
            </view>
            <view className={cx(card, wide && 'grow basis-0')}>
              <GaugeChart variant="rings" rows={goals} x="name" y="done" maxField="of" title={w.goals} />
            </view>
          </view>
          <view className={cx('gap-4', wide && 'flex-row')}>
            <view className={cx(card, wide && 'grow basis-0')}>
              <PieChart rows={starts} x="name" y="n" title={w.share} totalLabel={w.total} formatShare={n => format.number(n, { style: 'percent' })} />
            </view>
            <view className={cx(card, wide && 'grow-2 basis-0')}>
              <Heatmap rows={busy} x="hour" y="day" valueField="n" title={w.hours} />
            </view>
          </view>
        </view>
      </scroll>
    </page>
  );
}
