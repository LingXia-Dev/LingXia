import { cx } from '@lingxia/view';
import { liuliText } from '../i18n/text';
import { Button } from '../Button/Button';
import { Glyph } from './Glyph';
import { useStackedAction } from './largeText';
import { SpinnerMark } from './spinner';
import { FirstLine } from './firstLine';
import { dataOf } from './data';
import { toastRecipe as r } from '../Toast/Toast.recipe';
import type { ToastAction, ToastTone } from '../Toast/Toast';

const toneGlyph = { neutral: null, info: 'info', success: 'success', warning: 'warning', danger: 'error' } as const;

export type ToastFaceProps = {
  message: string;
  /** @default 'neutral' */
  tone?: ToastTone;
  action?: ToastAction;
  /** A spinner in the tone's glyph's place, and the toast reported busy. @default false */
  loading?: boolean;
  /** Shows a dismiss button. */
  onDismiss?: () => void;
  /** The dismiss button's name, with `onDismiss`. */
  dismissLabel?: string;
  /** Draws the toast card in Liquid Glass. @default false */
  glass?: boolean;
  className?: string;
  /** On the toast; the action gets `<testid>-action`, the dismiss button `<testid>-dismiss`. */
  'data-testid'?: string;
};

/** The toast as drawn. Pages show toasts through `ToastRegion` and `useToast()`; this is its face. */
export function ToastFace({ message, tone = 'neutral', action, loading = false, onDismiss, dismissLabel = liuliText('@liuli.dismiss'), glass = false, className, 'data-testid': testId, ...attributes }: ToastFaceProps) {
  const glyph = toneGlyph[tone];
  // At accessibility text sizes, or with a long action label, the action goes under the message, so the message keeps the card's width.
  const { row, action: actionBox, isStacked: isUnder } = useStackedAction(action !== undefined);
  const words = <text className={isUnder ? r.message.under : r.message.base}>{message}</text>;
  const follow = action !== undefined && (
    <view ref={actionBox} className={r.action.base}>
      <Button label={action.label} onClick={action.onClick} variant="link" size="sm" data-testid={testId && `${testId}-action`} />
    </view>
  );
  return (
    <view ref={action !== undefined ? row : undefined} data-testid={testId} {...dataOf(attributes)} aria-busy={loading || undefined} className={cx(r.toast.base, glass && r.toast.glass, onDismiss === undefined && r.toast.plain, className)}>
      {(loading || glyph) && (
        // One slot for the glyph and the spinner, on the message's first line.
        <FirstLine strut={r.message.type}>
          {loading
            ? <SpinnerMark side={20} className={cx(r.icon.base, r.icon.tone[tone], r.spinner.base)} />
            : glyph && <Glyph name={glyph} side={20} className={cx(r.icon.base, r.icon.tone[tone])} />}
        </FirstLine>
      )}
      {isUnder ? <view className={r.stack.base}>{words}{follow}</view> : <>{words}{follow}</>}
      {onDismiss !== undefined && (
        <button aria-label={dismissLabel} onClick={onDismiss} data-testid={testId && `${testId}-dismiss`} className={r.dismiss.base}>
          <Glyph name="close" className={r.dismissIcon.base} />
        </button>
      )}
    </view>
  );
}
