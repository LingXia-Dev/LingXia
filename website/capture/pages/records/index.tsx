import { cx, t, useEnv, useLocal } from '@lingxia/view';
import type { PageConfig } from '@lingxia/view';
import { Icon } from '@liulidesign/core/Icon';
import { IconButton } from '@liulidesign/core/IconButton';
import { SegmentedControl } from '@liulidesign/core/SegmentedControl';
import { words } from '../../shared/words';

export const config = { navigationBar: 'none' } satisfies PageConfig;

export function render() {
  const env = useEnv();
  const w = words(env.language).records;
  const wide = env.sizeClass === 'regular', desk = env.viewport.width >= 1100;
  const kind = useLocal('all');
  const [first, ...rest] = w.items;
  return (
    <page title={w.title} className="bg-canvas">
      <scroll className="grow basis-0">
        <view className={cx('gap-5 pt-3 pb-32', wide ? 'px-8 pt-8' : 'px-5')}>
          <view className={cx('gap-5', wide && 'flex-row items-end justify-between')}>
          <view className="gap-1">
            <text role="heading" aria-level={1} className="text-3xl font-bold text-text">{w.title}</text>
            <text className="text-base text-muted">{w.note}</text>
          </view>
          <view className={cx(wide && 'w-72')}>
          <SegmentedControl label={w.title} bind={kind} items={[{ value: 'all', label: w.all }, { value: 'live', label: w.live }, { value: 'quiet', label: w.quiet }]} />
          </view>
          </view>
          <view className={cx('grid gap-y-5', desk ? 'grid-cols-5 gap-x-6' : wide ? 'grid-cols-3 gap-x-5' : 'grid-cols-2 gap-x-4')}>
            {rest.concat([first]).map(([cover, name, by]) => (
              <view key={cover} className="gap-2">
                <image src={`public/covers/${cover}.webp`} alt="" className="aspect-square w-full rounded-2xl" />
                <view>
                  <text className="text-base font-semibold text-text">{name}</text>
                  <text className="text-sm text-muted">{by}</text>
                </view>
              </view>
            ))}
          </view>
        </view>
      </scroll>
      <view className={cx(wide ? 'left-1/2 -translate-x-1/2 w-110 bottom-6' : 'inset-x-4 bottom-2', 'fixed flex-row items-center gap-3 rounded-3xl glass-regular p-2 pe-3 scroll-edge-auto')}>
        <image src={`public/covers/${first[0]}.webp`} alt="" className="size-12 rounded-2xl" />
        <view className="grow">
          <text className="text-base font-semibold text-text">{first[1]}</text>
          <text className="text-sm text-text">{first[2]}</text>
        </view>
        <IconButton icon="pause" label={t('listen.pause')} variant="ghost" onClick={() => undefined} />
        <Icon name="chevron-end" size="lg" />
      </view>
    </page>
  );
}
