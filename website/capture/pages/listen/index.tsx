import { t, useLocal } from '@lingxia/view';
import type { PageConfig } from '@lingxia/view';
import { Icon } from '@liulidesign/core/Icon';
import { IconButton } from '@liulidesign/core/IconButton';

export const config = { navigationBar: 'none', appearance: 'dark' } satisfies PageConfig;

const press = 'items-center justify-center rounded-full glass-regular text-text transition-transform ease-spring-bouncy motion-safe:active:scale-[1.05]';

export function render() {
  const playing = useLocal(true);
  const at = useLocal(142);
  const clock = (s: number) => `${Math.floor(s / 60)}:${String(s % 60).padStart(2, '0')}`;
  return (
    <page title={t('listen.title')} className="bg-canvas">
      <image src="public/night.webp" alt="" className="absolute inset-0 size-full object-[78%_50%]" />
      <view aria-hidden className="absolute inset-x-0 bottom-0 h-120 bg-linear-to-t from-black/70 to-transparent" />
      <view className="flex-row justify-between px-4 pt-2">
        <IconButton icon="chevron-down" label={t('trip.back')} variant="glass" to={{ back: 1 }} />
        <IconButton icon="dark" label={t('listen.sleep')} variant="glass" onClick={() => undefined} />
      </view>
      <view className="grow" />
      <view className="gap-8 px-6 pb-6">
        <view className="gap-3">
          <text className="text-sm font-medium text-white/75">{t('listen.chapter')}</text>
          <text role="heading" aria-level={1} className="text-3xl font-bold text-white">{t('listen.title')}</text>
          <text className="text-lg text-white/85">{t('listen.line')}</text>
        </view>
        <view className="gap-2">
          <slider bind={at} min={0} max={380} aria-label={t('listen.place')} className="w-full" />
          <view className="flex-row justify-between">
            <text className="text-xs text-white/75">{clock(at.value)}</text>
            <text className="text-xs text-white/75">6:20</text>
          </view>
        </view>
        <view className="flex-row items-center justify-center gap-2 glass-merge" data-testid="player">
          <button aria-label={t('listen.back')} onClick={() => at.set(Math.max(0, at.value - 15))} className={`${press} size-16`}><Icon name="undo" size="lg" /></button>
          <button aria-label={playing.value ? t('listen.pause') : t('listen.play')} onClick={() => playing.set(!playing.value)} className={`${press} size-20`}><Icon name={playing.value ? 'pause' : 'play'} size="lg" /></button>
          <button aria-label={t('listen.next')} onClick={() => at.set(0)} className={`${press} size-16`}><Icon name="chevron-end" size="lg" /></button>
        </view>
      </view>
    </page>
  );
}
