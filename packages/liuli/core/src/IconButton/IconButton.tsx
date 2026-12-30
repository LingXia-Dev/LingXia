import { cx, useContext, type ElementHandle } from '@lingxia/view';
import { ButtonGroupContext } from '../internal/buttonGroup';
import { Button, type ButtonActions, type ButtonSize, type ButtonVariant, type ButtonEdge } from '../Button/Button';
import type { GlassButtonProps } from '../internal/glassButton';
import type { IconRef } from '../Icon/Icon';
import type { Press } from '../internal/press';
import { PASSED_WIRING, registerPressable, registerTriggerWrapper, type TriggerWiring } from '../internal/trigger';
import { Tooltip } from '../Tooltip/Tooltip';
import { iconButtonRecipe as r } from './IconButton.recipe';

export interface IconButtonOwnProps {
  /** The accessible name: what pressing it does ("Delete note"). Not drawn, so it is never optional. */
  label: string;
  /** The icon, by name or as a definition. */
  icon: IconRef;
  /** In a ButtonGroup the group's variant, unless set here. Quiet by default: an icon button is rarely the main action. `glass` for a control floating over content, `glass-prominent` for the one primary action there. @default 'ghost' */
  variant?: ButtonVariant;
  /** 32, 40 or 48 points square. In a ButtonGroup the group's size, unless set here. @default 'md' */
  size?: ButtonSize;
  /** At the edge of a row: the square's inset hangs past that side, so the icon's drawing lines up with the content edge. */
  edge?: ButtonEdge;
  /** A press leaves the focused editor editing, its caret, selection and keyboard kept: for a format bar. @default false */
  keepFocus?: boolean;
  /** A `useElement()` handle attached to the button: to bring focus back to it after an action. */
  ref?: ElementHandle;
  /** @default false */
  disabled?: boolean;
  /** Why it is disabled: read as its description while disabled; not drawn. */
  disabledMessage?: string;
  /** Shows a spinner in place of the icon and ignores presses. @default false */
  loading?: boolean;
  /** Shows `label` as a hint while a pointer rests on it or keyboard focus is on it. @default true */
  hasTooltip?: boolean;
  className?: string;
  'data-testid'?: string;
}

export type IconButtonProps = IconButtonOwnProps & GlassButtonProps & Press<ButtonActions>;

/** A button that shows only an icon, with a name every assistive technology reads and a hint that shows it. */
export function IconButton({ label, icon, variant, size, hasTooltip = true, className, ...rest }: IconButtonProps) {
  // As an overlay's trigger it takes that overlay's wiring, and hands it to its own hint.
  const { [PASSED_WIRING]: passed, ...own } = rest as typeof rest & { [PASSED_WIRING]?: TriggerWiring };
  const group = useContext(ButtonGroupContext);
  // Quiet on its own; inside a group that sets a variant, the group's.
  // `own` and `variant` were checked together, as this button's props.
  const props = { ...own, variant: variant ?? (group?.variant ? undefined : 'ghost') } as IconButtonProps;
  const button = <Button {...props} {...{ lxIconOnly: true }} label={label} startIcon={icon} size={size} className={cx(r.root.base, className)} />;
  // A menu row draws its label.
  if (group?.inMenu) return button;
  // A Tooltip around it shows the hint instead.
  const isHinted = hasTooltip && passed?.interestFor === undefined;
  return <Tooltip content={label} disabled={!isHinted} data-testid={own['data-testid']} {...{ [PASSED_WIRING]: passed }}>{button}</Tooltip>;
}
registerPressable(IconButton);
registerTriggerWrapper(IconButton);
