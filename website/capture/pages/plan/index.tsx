import { t, useLocal } from '@lingxia/view';
import type { PageConfig } from '@lingxia/view';
import { BarChart } from '@liulidesign/charts/BarChart';
import { Button } from '@liulidesign/core/Button';
import { Checkbox } from '@liulidesign/core/Checkbox';
import { Progress } from '@liulidesign/core/Progress';
import { SegmentedControl } from '@liulidesign/core/SegmentedControl';
import { Slider } from '@liulidesign/core/Slider';
import { Switch } from '@liulidesign/core/Switch';

export const config = { navigationBar: 'none' } satisfies PageConfig;

const climb = [{ day: '1', m: 122 }, { day: '2', m: 387 }, { day: '3', m: 540 }, { day: '4', m: 268 }, { day: '5', m: 176 }];

/** Many parts in one accent: the page the theme pictures show. */
export function render() {
  const pace = useLocal('steady');
  const day = useLocal<string | null>('3');
  const rest = useLocal(40);
  const alerts = useLocal(true);
  const water = useLocal(true);
  const lamp = useLocal(true);
  return (
    <page title={t('plan.title')} className="gap-4 bg-canvas px-5 pt-2 pb-6">
      <view className="gap-1">
        <text role="heading" aria-level={1} className="text-3xl font-bold text-text">{t('plan.title')}</text>
        <text className="text-base text-muted">{t('plan.note')}</text>
      </view>
      <SegmentedControl label={t('plan.pace')} bind={pace} items={[
        { value: 'easy', label: t('plan.easy') }, { value: 'steady', label: t('plan.steady') }, { value: 'brisk', label: t('plan.brisk') },
      ]} />
      <view className="rounded-2xl border border-line bg-surface p-4">
        <BarChart rows={climb} x="day" y="m" title={t('plan.climb')} label={t('plan.climb')} bind={day} size="sm" />
      </view>
      <view className="gap-4 rounded-2xl border border-line bg-surface p-4">
        <Slider bind={rest} label={t('plan.rest')} valueLabel={t('plan.minutes', { n: rest.value })} />
        <Switch bind={alerts} label={t('plan.alerts')} />
        <Checkbox bind={water} label={t('plan.water')} />
        <Checkbox bind={lamp} label={t('plan.lamp')} />
      </view>
      <Progress label={t('plan.packed')} value={9} max={12} valueLabel={t('plan.packedValue')} />
      <view className="grow" />
      <Button label={t('trip.start')} startIcon="route" size="lg" variant="primary" onClick={() => undefined} />
    </page>
  );
}
