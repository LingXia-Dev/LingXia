import { useEnv, useView } from '@lingxia/view';
import type { PageConfig } from '@lingxia/view';
import { Icon } from '@liulidesign/core/Icon';
import type { IconName } from '@liulidesign/core/Icon';
import type page from './index';
import { words } from '../../shared/words';

export const config = { navigationBar: 'none' } satisfies PageConfig;

const apps: { icon: IconName; tone: string }[] = [
  { icon: 'play', tone: 'bg-rose-500' }, { icon: 'star', tone: 'bg-indigo-500' }, { icon: 'calendar', tone: 'bg-amber-500' }, { icon: 'location', tone: 'bg-teal-600' },
];

export function render() {
  const { actions } = useView<typeof page>();
  const w = words(useEnv().language).home;
  return (
    <page title={w.title} className="bg-canvas">
      <scroll bleed="top" className="grow basis-0">
        <view className="relative h-100 justify-end overflow-hidden">
          <image src="public/dusk.webp" alt="" className="absolute inset-0 size-full object-[50%_40%]" />
          <view aria-hidden className="absolute inset-0 bg-linear-to-t from-black/50 to-transparent" />
          <view className="gap-5 px-5 pb-6">
            <view className="gap-1">
              <text className="text-base font-medium text-white/85">{w.hello}</text>
              <text role="heading" aria-level={1} className="text-4xl font-bold text-white">{w.title}</text>
            </view>
            <view className="flex-row justify-between">
              {apps.map(({ icon, tone }, i) => (
                <button key={icon} data-testid={`open-${i}`} className="w-18 items-center gap-2 active:opacity-70" onClick={() => actions.shop()}>
                  <view className={`size-15 items-center justify-center rounded-2xl text-white ${tone}`}><Icon name={icon} size="lg" /></view>
                  <text className="text-sm font-medium text-white">{w.apps[i]}</text>
                </button>
              ))}
            </view>
          </view>
        </view>
      </scroll>
    </page>
  );
}
