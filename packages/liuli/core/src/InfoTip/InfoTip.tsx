import { cx, useId, useLocal } from '@lingxia/view';
import { Glyph } from '../internal/Glyph';
import { infoTipRecipe as r } from './InfoTip.recipe';
import { dataOf } from '../internal/data';

export type InfoTipPlacement = 'top' | 'bottom' | 'end' | 'start';
export type InfoTipSize = 'sm' | 'md';

export interface InfoTipProps {
  /** The info button's name: what the note is about ("About storage"). */
  label: string;
  /** The note: one or two short sentences. */
  content: string;
  /** Which side of the button the note opens on. @default 'top' */
  placement?: InfoTipPlacement;
  /** @default 'md' */
  size?: InfoTipSize;
  /** Controlled open state; pass `onOpenChange` with it. Unset, it opens and closes on its own. */
  open?: boolean;
  onOpenChange?: (open: boolean) => void;
  className?: string;
  /** On the info button; the note gets `<testid>-panel`. */
  'data-testid'?: string;
}

const areas = { top: 'top', bottom: 'bottom', end: 'inline-end', start: 'inline-start' } as const satisfies Record<InfoTipPlacement, string>;

/**
 * An info button that opens a short note about what is next to it. It opens on a tap, Enter or
 * Space, not on focus or hover; Escape or a tap elsewhere closes it.
 */
export function InfoTip({ label, content, placement = 'top', size = 'md', open, onOpenChange, className, 'data-testid': testId, ...attributes }: InfoTipProps) {
  const id = useId();
  const textId = `${id}-text`;
  const local = useLocal(false);
  const shown = open ?? local.value;
  const toggle = (next: boolean) => {
    local.set(next);
    onOpenChange?.(next);
  };
  return (
    <>
      <button
        popoverTarget={id}
        aria-label={label}
        aria-describedby={shown ? textId : undefined}
        data-state={shown ? 'open' : 'closed'}
        data-testid={testId} {...dataOf(attributes)}
        className={cx(r.trigger.base, r.trigger.size[size], className)}
      >
        <Glyph name="info" className={r.icon.size[size]} />
      </button>
      <popover
        id={id}
        role="tooltip"
        open={open}
        onOpenChange={toggle}
        data-testid={testId && `${testId}-panel`}
        style={{ positionArea: areas[placement] }}
        className={cx(r.bubble.base, r.bubble.offset[placement])}
      >
        <text id={textId} className={r.text.base}>{content}</text>
      </popover>
    </>
  );
}
