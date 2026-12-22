import { createContext } from '@lingxia/view';
import type { ButtonSize, ButtonVariant } from '../Button/Button';

/** What a ButtonGroup tells the buttons inside it. */
export interface ButtonGroupState {
  /** The buttons share edges and round only the group's two ends. */
  attached: boolean;
  /** `vertical`: an attached group joins its buttons top to bottom. */
  orientation?: 'horizontal' | 'vertical';
  size?: ButtonSize;
  variant?: ButtonVariant;
  disabled: boolean;
  /** Joined to a field in an InputGroup: the field's 3:1 edge and no shadow, so the row is one shape. */
  fieldEdge?: boolean;
  /** In the menu of a group's buttons that did not fit: each button is a row of it. */
  inMenu?: boolean;
}

/** Set by ButtonGroup for the buttons inside it. */
export const ButtonGroupContext = createContext<ButtonGroupState | null>(null);
