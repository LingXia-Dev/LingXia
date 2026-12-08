import type { ElementHandle } from '@lingxia/view';
import type { FieldOwnProps } from '../Field/Field';
import { PickerField, type PickerBinding } from '../internal/PickerField';
import { timeInputRecipe } from './TimeInput.recipe';

export type TimeInputProps = FieldOwnProps & PickerBinding & {
  /** A `useElement()` handle on the time field: to focus it from code, as a Popover's `initialFocus`. */
  ref?: ElementHandle;
  /** Shown while empty, such as "Choose a time"; never a substitute for `label`. */
  placeholder?: string;
  /** The earliest time offered, `HH:MM`. */
  min?: string;
  /** The latest time offered, `HH:MM`. */
  max?: string;
  /** Seconds between the times offered: 300 offers every 5 minutes. @default 60 */
  step?: number;
  /** Runs when the field takes focus. */
  onFocus?: () => void;
  /** Runs when the field loses focus: the moment to check a time the person has finished with. */
  onBlur?: () => void;
  /** A button at the end that empties the field, shown while it holds a time and is enabled. @default false */
  hasClear?: boolean;
  /** Names the clear button. Defaults to "Clear" and the field's label, in the page's language. */
  clearLabel?: string;
  /** Classes for the field column. */
  className?: string;
  /** Classes for the bordered box. */
  controlClassName?: string;
  /** On the editor. */
  'data-testid'?: string;
};

/**
 * A labelled time field. A tap opens the View's time picker, in the user's 12- or 24-hour clock.
 * The value is `HH:MM` (or `HH:MM:SS`), or `null` while empty.
 */
export function TimeInput(props: TimeInputProps) {
  return <PickerField {...props} type="time" icon="clock" recipe={timeInputRecipe} />;
}
