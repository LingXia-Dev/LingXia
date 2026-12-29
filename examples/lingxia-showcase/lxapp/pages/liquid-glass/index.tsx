import { cx, t, useAction, useEnv, useLocal } from '@lingxia/view';
import type { PageConfig } from '@lingxia/view';
import { Button } from '@liulidesign/core/Button';
import { Slider } from '@liulidesign/core/Slider';
import type { View } from './$types';

export const config = { navigationBar: 'none' } satisfies PageConfig;

const KINDS = ['regular', 'clear', 'prominent'] as const;
type Kind = (typeof KINDS)[number];

// Whole class names, so the build sees them.
const GLASS = { regular: 'glass-regular', clear: 'glass-clear', prominent: 'glass-prominent' };
const LABEL = {
  regular: 'font-semibold text-text',
  clear: 'font-bold text-on-media',
  prominent: 'font-semibold text-on-accent',
};

const press = 'items-center justify-center rounded-full transition-transform duration-fast ease-spring-bouncy motion-safe:active:scale-[1.04]';

export function render({ actions }: View) {
  const env = useEnv();
  const kind = useLocal<Kind>('regular');
  const gap = useLocal(8);
  const playing = useLocal(false);
  const saved = useLocal(0);
  const setAppearance = useAction(actions.setAppearance);
  const isDark = env.appearance === 'dark';
  const about = { regular: t('glass.regular.about'), clear: t('glass.clear.about'), prominent: t('glass.prominent.about') };
  const names = { regular: t('glass.regular.name'), clear: t('glass.clear.name'), prominent: t('glass.prominent.name') };

  return (
    <page title={t('lab.demo.appearance.liquidGlass.title')} data-testid="liquid-glass-page" className="bg-canvas text-text">
      {/* A busy backdrop, so blur and refraction show */}
      <view className="absolute inset-0 bg-linear-to-br from-[#ff4c62] via-[#24c6dc] to-[#7056ff]" />
      <view className="absolute left-8 top-16 size-45 rounded-full bg-[#ffe85c]" />
      <view className="absolute right-6 top-35 size-50 rounded-full bg-[#ff408c]" />
      <view className="absolute left-20 bottom-18 size-55 rounded-full bg-[#40f5be]" />
      {/* Clear glass over something bright takes a dim layer under it */}
      {kind.value === 'clear' && <view aria-hidden className="absolute inset-0 bg-media/50" />}

      <scroll data-testid="liquid-glass-scroll" className="grow basis-0">
        <view className="w-full max-w-xl self-center px-5 pt-10 pb-12 gap-5">
          {/* What is read stays solid */}
          <view data-testid="glass-header" className="flex-row items-center justify-between gap-3 rounded-3xl bg-surface p-5">
            <view className="gap-1 shrink">
              <text role="heading" aria-level={1} className="text-xl font-semibold text-text">{t('lab.demo.appearance.liquidGlass.title')}</text>
              <text className="text-sm text-muted">{t('glass.lead')}</text>
            </view>
            <Button
              size="sm"
              data-testid="glass-toggle-appearance"
              label={isDark ? t('glass.light') : t('glass.dark')}
              onClick={() => setAppearance.run(isDark ? 'light' : 'dark')}
            />
          </view>

          {/* Each kind of glass on a control, and what it is for beside it */}
          <view className="gap-3">
            {KINDS.map(each => (
              <view key={each} className="flex-row items-center gap-3">
                <view className={cx('rounded-full', each === 'clear' && kind.value !== 'clear' && 'bg-media/50')}>
                  <button
                    data-testid={`glass-kind-${each}`}
                    aria-pressed={kind.value === each}
                    onClick={() => kind.set(each)}
                    className={cx(press, GLASS[each], 'w-30 min-h-12')}
                  >
                    <text className={cx('text-sm', LABEL[each])}>{names[each]}</text>
                  </button>
                </view>
                <view className="grow basis-0 rounded-2xl bg-surface px-4 py-3">
                  <text className="text-sm text-text">{about[each]}</text>
                </view>
              </view>
            ))}
          </view>

          {/* Three controls that join once the gap between them is under 12px */}
          <view
            data-testid="glass-dock-group"
            className="flex-row items-center justify-center glass-merge min-h-20"
            style={{ gap: gap.value }}
          >
            <button data-testid="glass-dock-play" onClick={() => playing.set(!playing.value)} className={cx(press, GLASS[kind.value], 'min-w-20 h-14 px-5')}>
              <text className={cx('text-sm', LABEL[kind.value])}>{playing.value ? t('glass.pause') : t('glass.play')}</text>
            </button>
            <button data-testid="glass-dock-library" onClick={() => saved.set(0)} className={cx(press, GLASS[kind.value], 'min-w-24 h-14 px-5')}>
              <text className={cx('text-sm', LABEL[kind.value])}>{t('glass.library', { count: saved.value })}</text>
            </button>
            <button data-testid="glass-dock-add" aria-label={t('glass.add')} onClick={() => saved.set(saved.value + 1)} className={cx(press, GLASS[kind.value], 'size-14')}>
              <text translate="no" className={cx('text-xl', LABEL[kind.value])}>+</text>
            </button>
          </view>

          <view className="gap-2 rounded-3xl bg-surface p-5">
            <text className="text-sm text-text">{t('glass.joins', { gap: gap.value })}</text>
            <Slider label={t('glass.gap')} labelHidden min={0} max={24} value={gap.value} onChange={next => gap.set(next)} data-testid="glass-gap" />
          </view>
        </view>
      </scroll>
    </page>
  );
}
