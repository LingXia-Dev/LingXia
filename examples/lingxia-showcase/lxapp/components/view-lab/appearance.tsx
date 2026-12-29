// Appearance & environment demos of the View catalogue: each is the body of one demo.
import { t, useEnv, useLocal } from '@lingxia/view';
import { Button } from '@liulidesign/core/Button';
import { Readout, useSay } from './demo';
import { labels, readouts } from './text';
import { ScreenDemo } from './screen';

// Counts this page instance's View runs (keyed by a local's binding: the module outlives the page).
// A theme change repaints a page that never read the theme without running it, and runs one that did.
const runsByPage = new WeakMap<object, number>();
export function ThemeDemo() {
  const reads = useLocal(false);
  const instance = useLocal(0);
  const env = useEnv();
  const t = useSay();
  const runs = (runsByPage.get(instance) ?? 0) + 1;
  runsByPage.set(instance, runs);
  const theme = reads.value ? env.appearance : null;
  return (
    <>
      <Readout data-testid="lab-appearance-runs" state={`runs=${runs} theme=${theme ?? 'unread'}`}>{t(readouts.theme(runs, theme))}</Readout>
      <view className="flex-row">
        <Button data-testid="lab-appearance-toggle" size="sm" variant="secondary" onClick={() => reads.set(!reads.value)} label={t(reads.value ? labels.stopTheme : labels.readTheme)} />
      </view>
    </>
  );
}

export function DirectionDemo() {
  const t = useSay();
  return (
    <>
      {(['ltr', 'rtl'] as const).map(dir => (
        <view key={dir} dir={dir} data-testid={`lab-direction-${dir}`} className="flex-row items-center gap-2 ps-3 pe-1 py-2 rounded-s-xl border-s-4 border-accent bg-surface-sunken">
          <vector paths={[{ d: 'M9 18l6-6-6-6', fill: 'none', stroke: 'currentColor', strokeWidth: 1.5 }]} className="shrink-0 w-5 h-5 text-text rtl:-scale-x-100" />
          {dir === 'rtl'
            ? <text translate="no" className="grow basis-0 text-sm text-start">مرحبا بالعالم</text>
            : <text className="grow basis-0 text-sm text-start">{t(labels.hello)}</text>}
          <text className="text-xs text-muted ms-auto">{dir}</text>
        </view>
      ))}
    </>
  );
}

// `data-*` reads the element's own props; `has-*` and `focus-within:` follow what is below it.
export function StateDemo() {
  const agreed = useLocal(false);
  const open = useLocal(false);
  const note = useLocal('');
  const t = useSay();
  return (
    <>
      <view data-testid="lab-variants-agree" className="flex-row items-center gap-3 rounded-xl px-4 py-3 bg-surface-sunken has-checked:bg-accent-solid has-checked:text-on-accent-solid">
        <checkbox data-testid="lab-variants-checkbox" bind={agreed} aria-label={t(labels.agreeBox)} />
        <text className="text-sm">{t(agreed.value ? labels.agreed : labels.agree)}</text>
      </view>
      <button data-testid="lab-variants-toggle" data-state={open.value ? 'open' : 'closed'} onClick={() => open.set(!open.value)}
        className="rounded-xl px-4 py-3 text-sm bg-surface-sunken data-[state=open]:bg-accent-solid data-[state=open]:text-on-accent-solid data-[state=open]:py-5">
        {t(open.value ? labels.openTaller : labels.closedShort)}
      </button>
      <view data-testid="lab-variants-field" className="rounded-xl p-3 gap-1 border border-line focus-within:border-accent focus-within:bg-surface-sunken">
        <text className="text-xs text-muted">{t(labels.note)}</text>
        <input data-testid="lab-variants-input" bind={note} placeholder={t(labels.focusMe)} aria-label={t(labels.note)} className="text-sm" />
      </view>
    </>
  );
}

// What the page is told about the screen: the insets it keeps clear, and the keyboard over it.
export function InsetsDemo() {
  const { safeArea, keyboard } = useEnv();
  const t = useSay();
  return (
    <>
      <Readout data-testid="lab-insets-state" state={`top=${safeArea.top} bottom=${safeArea.bottom} keyboard=${keyboard.height}`}>
        {t(readouts.insets(Math.round(safeArea.top), Math.round(safeArea.bottom), Math.round(keyboard.height)))}
      </Readout>
      <input data-testid="lab-insets-field" aria-label={t(labels.keyboardField)} placeholder={t(labels.tapForKeyboard)}
        className="px-3 py-2 rounded-lg border border-line-strong bg-surface text-sm" />
    </>
  );
}

/** The Appearance & environment group: every demo the text table names, drawn by its body. */

export function LiquidGlassDemo() {
  const variant = useLocal<'regular' | 'clear' | 'prominent'>('regular');
  const merged = useLocal(false);
  const glassClass = variant.value === 'clear'
    ? 'glass-clear'
    : variant.value === 'prominent'
      ? 'glass-prominent'
      : 'glass-regular';
  const cardInk = variant.value === 'prominent' ? 'text-on-accent' : variant.value === 'clear' ? 'text-on-media' : 'text-text';
  return (
    <view className="gap-3">
      <view
        data-testid="lab-liquid-glass-stage"
        className="relative overflow-hidden rounded-2xl p-5 gap-5 bg-[#0f172a]"
        style={{ minHeight: 240 }}
      >
        <view className="absolute inset-0 bg-linear-to-br from-[#1e3a8a] via-[#0ea5e9] to-[#f43f5e]" />
        <view className="absolute rounded-full bg-linear-to-tr from-[#fb923c] to-[#fde047]" style={{ left: -10, top: -20, width: 170, height: 170 }} />
        <view className="absolute rounded-full bg-linear-to-bl from-[#ec4899] to-[#8b5cf6]" style={{ right: -20, top: 10, width: 190, height: 190 }} />
        <view className="absolute rounded-full bg-linear-to-tr from-[#14b8a6] to-[#38bdf8]" style={{ left: 120, bottom: -40, width: 210, height: 210 }} />
        {/* Clear glass over something bright takes a dim layer under it */}
        {variant.value === 'clear' && <view aria-hidden className="absolute inset-0 bg-media/50" />}

        {/* One glass card: it lights where it is pressed */}
        <view
          data-testid="lab-liquid-glass-card"
          className={`${glassClass} rounded-2xl p-4 gap-1 transition-transform duration-200 ease-spring-bouncy hover:scale-[1.015]`}
        >
          <text translate="no" className={`text-sm font-semibold ${cardInk}`}>
            {variant.value === 'regular' ? 'glass-regular' : variant.value === 'clear' ? 'glass-clear' : 'glass-prominent'}
          </text>
          <text className={`text-xs ${variant.value === 'clear' ? 'font-bold' : 'font-medium'} ${cardInk}`}>{t('lab.glass.press')}</text>
        </view>

        {/* Two buttons that join when one moves near the other */}
        <view className="items-center gap-2">
          <view
            data-testid="lab-liquid-glass-group"
            className="flex-row items-center justify-center"
            style={{ gap: 14, glassMerge: 14 }}
          >
            <button
              data-testid="lab-liquid-glass-deploy"
              onClick={() => merged.set(!merged.value)}
              className={`${glassClass} items-center justify-center rounded-full px-6 transition-transform duration-300 ease-spring-bouncy hover:scale-[1.04] active:scale-[0.95]`}
              style={{ height: 48 }}
            >
              <text className={`text-sm font-semibold ${cardInk}`}>{merged.value ? t('lab.glass.part') : t('lab.glass.join')}</text>
            </button>
            <button
              data-testid="lab-liquid-glass-droplet"
              aria-label={merged.value ? t('lab.glass.part') : t('lab.glass.join')}
              onClick={() => merged.set(!merged.value)}
              className={`${glassClass} items-center justify-center rounded-full transition-transform duration-300 ease-spring-bouncy hover:scale-[1.06] active:scale-[0.94]`}
              style={{
                width: 48,
                height: 48,
                translate: merged.value ? [-16, 0] : [0, 0],
              }}
            >
              <text translate="no" className={`text-sm font-semibold ${cardInk}`}>
                {merged.value ? '✓' : '→'}
              </text>
            </button>
          </view>
        </view>
      </view>

      <view className="flex-row flex-wrap gap-2">
        {(['regular', 'clear', 'prominent'] as const).map(v => (
          <Button
            key={v}
            size="sm"
            variant={variant.value === v ? 'primary' : 'secondary'}
            data-testid={`lab-liquid-glass-mode-${v}`}
            label={v}
            onClick={() => variant.set(v)}
          />
        ))}
        <Button
          size="sm"
          variant={merged.value ? 'primary' : 'secondary'}
          data-testid="lab-liquid-glass-fuse"
          label={merged.value ? t('lab.glass.part') : t('lab.glass.join')}
          onClick={() => merged.set(!merged.value)}
        />
      </view>
    </view>
  );
}

export const appearanceDemos = {
  liquidGlass: LiquidGlassDemo,
  theme: ThemeDemo,
  direction: DirectionDemo,
  state: StateDemo,
  screen: ScreenDemo,
  insets: InsetsDemo,
};
