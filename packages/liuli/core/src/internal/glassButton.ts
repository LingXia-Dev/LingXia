import type { Color } from '@lingxia/view';
import type { ButtonVariant } from '../Button/Button';

type GlassButtonVariant = Extract<ButtonVariant, 'glass' | 'glass-prominent'>;

/** What only a glass variant takes. */
export type GlassButtonProps =
  | {
      variant: GlassButtonVariant;
      /** Ties this button to the glass control that replaces it under the same direct parent, so one moves into the other: both take the same `useId()`, and one is rendered at a time. */
      glassId?: string;
      /** Tints the glass with a theme or CSS color. Not alone in saying what the button does: a solid look may drop it. */
      glassTint?: Color;
    }
  | { glassId?: never; glassTint?: never };
