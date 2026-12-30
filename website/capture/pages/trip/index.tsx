import { t, useEnv } from '@lingxia/view';
import type { PageConfig } from '@lingxia/view';
import { LineChart } from '@liulidesign/charts/LineChart';
import { Button } from '@liulidesign/core/Button';
import { ButtonGroup } from '@liulidesign/core/ButtonGroup';
import { IconButton } from '@liulidesign/core/IconButton';
import { Item, ItemList } from '@liulidesign/core/Item';

export const config = { navigationBar: 'none' } satisfies PageConfig;

const profile = [
  { km: '0', m: 612 }, { km: '2', m: 648 }, { km: '4', m: 734 }, { km: '6', m: 702 }, { km: '8', m: 655 },
  { km: '10', m: 780 }, { km: '12', m: 968 }, { km: '14', m: 1042 }, { km: '16', m: 760 }, { km: '17.6', m: 618 },
];

function Fact({ label, value }: { label: string; value: string }) {
  return (
    <view className="grow basis-0 gap-1">
      <text className="text-xs text-muted">{label}</text>
      <text className="text-xl font-semibold text-text">{value}</text>
    </view>
  );
}

export function render() {
  const isDark = useEnv().appearance === 'dark';
  return (
    <page title={t('trip.title')} className="bg-canvas">
      <scroll bleed="top" className="grow basis-0" data-testid="trip-scroll">
        <view className="relative h-110 justify-end overflow-hidden">
          <image src={isDark ? 'public/night.webp' : 'public/dusk.webp'} alt="" className="absolute inset-0 size-full object-[50%_60%]" />
          <view aria-hidden className="absolute inset-x-0 bottom-0 h-40 bg-linear-to-t from-black/60 to-transparent" />
          <view className="gap-1 px-5 pb-12">
            <text role="heading" aria-level={1} className="text-4xl font-bold text-white">{t('trip.title')}</text>
            <text className="text-base font-medium text-white/85">{t('trip.place')}</text>
          </view>
        </view>
        <view className="-mt-8 gap-6 rounded-t-3xl bg-canvas px-5 pt-6 pb-32">
          <view className="flex-row">
            <Fact label={t('trip.distance')} value="17.6 km" />
            <Fact label={t('trip.climb')} value="540 m" />
            <Fact label={t('trip.time')} value={t('trip.hours')} />
          </view>
          <view className="rounded-2xl border border-line bg-surface p-4">
            <LineChart rows={profile} x="km" y="m" title={t('trip.profile')} description={t('trip.profileNote')} curve="smooth" minDomain={500} xLabels="ends" size="sm" />
          </view>
          <view className="gap-3">
            <text role="heading" aria-level={2} className="text-lg font-semibold text-text">{t('trip.days')}</text>
            <ItemList label={t('trip.days')}>
              <Item startIcon="location" label={t('trip.day1')} description={t('trip.day1Note')} hasChevron to={{ page: 'listen' }} />
              <Item startIcon="flag" label={t('trip.day2')} description={t('trip.day2Note')} hasChevron to={{ page: 'journal' }} />
            </ItemList>
          </view>
        </view>
      </scroll>
      <view className="fixed inset-x-4 top-2 flex-row justify-between">
        <IconButton icon="chevron-start" label={t('trip.back')} variant="glass" onClick={() => undefined} />
        <ButtonGroup label={t('trip.title')} variant="glass" attached>
          <IconButton icon="bookmark" label={t('trip.save')} onClick={() => undefined} />
          <IconButton icon="share" label={t('trip.share')} onClick={() => undefined} />
        </ButtonGroup>
      </view>
      <view className="fixed inset-x-5 bottom-3 flex-row items-center justify-center gap-2 glass-merge scroll-edge-auto">
        <IconButton icon="volume" label={t('trip.listen')} size="lg" variant="glass" to={{ page: 'listen' }} />
        <Button label={t('trip.start')} startIcon="route" size="lg" variant="glass-prominent" className="grow" onClick={() => undefined} />
        <IconButton icon="edit" label={t('trip.journal')} size="lg" variant="glass" to={{ page: 'journal' }} />
      </view>
    </page>
  );
}
