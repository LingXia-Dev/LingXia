import { t, useLocal } from '@lingxia/view';
import type { PageConfig } from '@lingxia/view';
import type { VectorPath } from '@lingxia/view';
import { Icon } from '@liulidesign/core/Icon';

export const config = { navigationBar: 'none', appearance: 'dark' } satisfies PageConfig;

const next: VectorPath[] = [{ d: 'M5 5.500v13a1 1 0 0 0 1.550.830L16 13v5.500h2.500v-13H16V11L6.550 4.670A1 1 0 0 0 5 5.500z', fill: 'currentColor' }];
const previous: VectorPath[] = [{ d: 'M19 5.500v13a1 1 0 0 1-1.550.830L8 13v5.500H5.500v-13H8V11l9.450-6.330A1 1 0 0 1 19 5.500z', fill: 'currentColor' }];
const pause: VectorPath[] = [{ d: 'M7 5h3.500v14H7zM13.500 5H17v14h-3.500z', fill: 'currentColor' }];

const round = 'items-center justify-center rounded-full glass-regular text-text';

/** The player across a wide screen: the picture of the glass section. */
export function render() {
  // Each press of the middle button moves the outer two a step apart: scripts/loop.sh records the steps.
  const step = useLocal(0);
  const gap = 4 + 60 * (1 - Math.cos((step.value / 24) * Math.PI)) / 2;
  return (
    <page title={t('listen.title')} className="bg-canvas">
      <image src="public/night-wide.webp" alt="" className="absolute inset-0 size-full object-[50%_70%]" />
      <view className="grow items-center justify-center gap-10">
        <view className="flex-row items-center gap-3 rounded-full glass-regular px-7 py-4">
          <Icon name="volume" size="lg" />
          <view>
            <text className="text-lg font-semibold text-text">{t('listen.title')}</text>
            <text className="text-sm text-text">{t('listen.chapter')}</text>
          </view>
        </view>
        <view className="flex-row items-center glass-merge" style={{ gap }}>
          <button aria-label={t('listen.back')} onClick={() => undefined} className={`${round} size-28`}><vector aria-hidden paths={previous} viewBox={[0, 0, 24, 24]} className="size-9" /></button>
          <button aria-label={t('listen.pause')} data-testid="step" onClick={() => step.set(step.value + 1)} className={`${round} size-40`}><vector aria-hidden paths={pause} viewBox={[0, 0, 24, 24]} className="size-12" /></button>
          <button aria-label={t('listen.next')} onClick={() => undefined} className={`${round} size-28`}><vector aria-hidden paths={next} viewBox={[0, 0, 24, 24]} className="size-9" /></button>
        </view>
      </view>
    </page>
  );
}
