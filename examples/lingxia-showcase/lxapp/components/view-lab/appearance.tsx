// Appearance & environment demos of the View catalogue: each is the body of one demo.
import { useLocal, useView } from '@lingxia/view';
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
  const { env } = useView();
  const t = useSay();
  const runs = (runsByPage.get(instance) ?? 0) + 1;
  runsByPage.set(instance, runs);
  const theme = reads.value ? env.appearance : null;
  return (
    <>
      <Readout testId="lab-appearance-runs" state={`runs=${runs} theme=${theme ?? 'unread'}`}>{t(readouts.theme(runs, theme))}</Readout>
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
  const { safeArea, keyboard } = useView().env;
  const t = useSay();
  return (
    <>
      <Readout testId="lab-insets-state" state={`top=${safeArea.top} bottom=${safeArea.bottom} keyboard=${keyboard.height}`}>
        {t(readouts.insets(Math.round(safeArea.top), Math.round(safeArea.bottom), Math.round(keyboard.height)))}
      </Readout>
      <input data-testid="lab-insets-field" aria-label={t(labels.keyboardField)} placeholder={t(labels.tapForKeyboard)}
        className="px-3 py-2 rounded-lg border border-line-strong bg-surface text-sm" />
    </>
  );
}

/** The Appearance & environment group: every demo the text table names, drawn by its body. */
export const appearanceDemos = {
  theme: ThemeDemo,
  direction: DirectionDemo,
  state: StateDemo,
  screen: ScreenDemo,
  insets: InsetsDemo,
};
