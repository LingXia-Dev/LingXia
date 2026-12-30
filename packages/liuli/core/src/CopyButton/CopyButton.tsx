import { copy, cx, useId, useLocal, type ElementHandle } from '@lingxia/view';
import { Button, type ButtonSize, type ButtonVariant } from '../Button/Button';
import { IconButton } from '../IconButton/IconButton';
import { liuliText } from '../i18n/text';
import { reportFailure } from '../internal/report';
import { useInGlassBar } from '../internal/cluster';
import { copyButtonRecipe as r } from './CopyButton.recipe';
import { dataOf } from '../internal/data';

export interface CopyButtonProps {
  /** A `useElement()` handle on the button: to focus it from code, as a Popover's `initialFocus`. */
  ref?: ElementHandle;
  /** What a press puts on the clipboard. A function runs at the press, for text that costs something to build. */
  text: string | (() => string);
  /** Words on the button: "Copy link". Without them it is an icon button named "Copy" in the page's language. */
  label?: string;
  /** @default 'sm' */
  size?: ButtonSize;
  /** @default 'ghost' as an icon, 'secondary' with a label ('ghost' in a glass TopBar) */
  variant?: ButtonVariant;
  /** Runs once the text is on the clipboard, with that text: to count copies or move on, not to copy. */
  onCopy?: (text: string) => void;
  className?: string;
  /** On the button, and on the bubble as `<testid>-status`. */
  'data-testid'?: string;
}

/** How long "Copied" shows after a copy, in ms. */
const shownFor = 1500;

/**
 * A button that puts text on the system clipboard, where other apps can paste it. A tick and a
 * "Copied" bubble say it worked; "Could not copy" says it did not. The page's Logic does the write.
 */
export function CopyButton({ ref, text, label, size = 'sm', variant, onCopy, className, 'data-testid': testId, ...attributes }: CopyButtonProps) {
  const id = useId();
  const outcome = useLocal<'copied' | 'failed' | null>(null);
  const shown = useLocal(false);
  const press = async () => {
    const value = typeof text === 'function' ? text() : text;
    try {
      await copy(value);
      outcome.set('copied');
      onCopy?.(value);
    } catch (error) {
      outcome.set('failed');
      reportFailure('CopyButton', label ?? liuliText('@liuli.copy'), error);
    }
    shown.set(true);
  };
  const labeled = useInGlassBar() ? 'ghost' : 'secondary';
  const isCopied = outcome.value === 'copied' && shown.value;
  const name = label ?? (isCopied ? liuliText('@liuli.copied') : liuliText('@liuli.copy'));
  const icon = isCopied ? 'check' : 'copy';
  return (
    <>
      <view id={`${id}-anchor`} className={cx(r.root.base, className)}>
        {label === undefined
          ? <IconButton ref={ref} label={name} icon={icon} size={size} variant={variant ?? 'ghost'} onClick={press} data-testid={testId} {...dataOf(attributes)} />
          : <Button ref={ref} label={name} startIcon={icon} size={size} variant={variant ?? labeled} width="content" onClick={press} data-testid={testId} {...dataOf(attributes)} />}
      </view>
      <popover
        id={id} mode="manual"
        open={shown.value}
        closeAfterMs={shownFor}
        onOpenChange={open => { if (!open) shown.set(false); }}
        anchor={`${id}-anchor`}
        role="status"
        style={{ positionArea: 'top' }}
        className={r.bubble.base}
        data-testid={testId && `${testId}-status`}
      >
        <text className={r.bubbleText.base}>{outcome.value === 'failed' ? liuliText('@liuli.copyFailed') : liuliText('@liuli.copied')}</text>
      </popover>
    </>
  );
}
