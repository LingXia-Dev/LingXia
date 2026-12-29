import { cx, useContext, type Local, type ElementHandle } from '@lingxia/view';
import { ButtonGroupContext } from '../internal/buttonGroup';
import { buttonRecipe as b } from '../Button/Button.recipe';
import type { IconRef } from '../Icon/Icon';
import { useInCluster, useInGlassBar } from '../internal/cluster';
import { warnOnce } from '../internal/warn';
import { useToggleFace } from '../internal/toggleFace';
import { CheckboxRow } from '../internal/menu';
import { registerPressable, identityOf, useTrigger } from '../internal/trigger';

export type ToggleButtonSize = 'sm' | 'md' | 'lg';

export type ToggleButtonBinding =
  | {
      /** A View-local cell the control reads and writes. */
      bind: Local<boolean>;
      value?: never;
      onChange?: (value: boolean) => void;
    }
  | {
      bind?: never;
      /** Whether it is on. */
      value: boolean;
      /** Runs with the new state on a press. */
      onChange: (value: boolean) => void;
    };

/** What a toggle shows beside or instead of its label. */
export type ToggleButtonLook =
  | {
      /** An icon by name from the set, or a definition, before the label. */
      icon?: IconRef;
      /** The icon while on, where the icon itself shows the state: `volume` and `mute`. The fill and edge still show it too. */
      pressedIcon?: IconRef;
      labelHidden?: false;
    }
  | {
      icon: IconRef;
      pressedIcon?: IconRef;
      /** Shows the icon alone, in a square, for a toolbar; the label still names it. @default false */
      labelHidden: true;
    };

export type ToggleButtonVariant = 'secondary' | 'ghost' | 'glass';

export type ToggleButtonProps = ToggleButtonBinding & ToggleButtonLook & {
  /** A `useElement()` handle on the button: to focus it from code, as a Popover's `initialFocus`. */
  ref?: ElementHandle;
  /** The text and the accessible name; it stays the same on and off ("Unread", not "Show unread"/"Hide unread"). */
  label: string;
  /** In a ButtonGroup the group's size, unless set here. @default 'md' */
  size?: ToggleButtonSize;
  /** `ghost` for a toolbar beside icon buttons: no edge, the fill alone shows it on. `glass` for a control floating over content; it fills with the accent while on. In a ghost or glass ButtonGroup, that variant unless set here; in a glass TopBar, `ghost`. @default 'secondary' */
  variant?: ToggleButtonVariant;
  /** A press leaves the focused editor editing, its caret, selection and keyboard kept: for a format bar. @default false */
  keepFocus?: boolean;
  /** @default false */
  disabled?: boolean;
  className?: string;
  'data-testid'?: string;
};

/** A button that turns one option on or off and shows which: a filter, a view option, a toolbar's bold. */
export function ToggleButton({ ref, label, bind, value: own, onChange: ownChange, size: ownSize, variant: ownVariant, keepFocus, disabled: ownDisabled = false, icon, pressedIcon, labelHidden, className, 'data-testid': testId, ...attributes }: ToggleButtonProps) {
  const isPressed = bind ? bind.value : own;
  const onPressedChange = (next: boolean) => { bind?.set(next); ownChange?.(next); };
  const group = useContext(ButtonGroupContext);
  const disabled = ownDisabled || group?.disabled === true;
  // A toggle never moves between a group's row and its menu: each place mounts its own.
  if (group?.inMenu) return <CheckboxRow type="checkbox" label={label} icon={icon} value={isPressed} onChange={onPressedChange} disabled={disabled} data-testid={testId} />;
  const trigger = useTrigger();
  const size = ownSize ?? group?.size ?? 'md';
  const inGlassBar = useInGlassBar();
  const variant = ownVariant ?? (group?.variant === 'ghost' || (inGlassBar && group?.variant === undefined) ? 'ghost' : group?.variant === 'glass' || group?.variant === 'glass-prominent' ? 'glass' : undefined);
  const attachedGlass = group?.attached && (group.variant === 'glass' || group.variant === 'glass-prominent') && variant === 'glass' ? (group.orientation === 'vertical' ? 'vertical' : 'horizontal') : undefined;
  const isProminent = attachedGlass !== undefined && group?.variant === 'glass-prominent';
  const face = useToggleFace({ label, size, variant, isOn: isPressed, icon, pressedIcon, labelHidden, attachedGlass, isProminent });
  const isClustered = useInCluster() && !group?.attached;
  if (isClustered && variant === 'glass') warnOnce(`ToggleButton "${label}": glass on a glass bar is a plain fill; use variant="ghost"`);
  const attached = group?.attached && (group.orientation === 'vertical' ? b.root.attachedVertical : b.root.attached);
  return (
    <button
      ref={ref}
      aria-label={label}
      aria-pressed={isPressed}
      aria-describedby={trigger?.describedBy}
      popoverTarget={trigger?.popoverTarget}
      interestFor={trigger?.interestFor}
      data-state={isPressed ? 'on' : 'off'}
      disabled={disabled}
      keepFocus={keepFocus || undefined}
      {...identityOf(testId, attributes, trigger)}
      id={trigger?.id}
      onClick={() => onPressedChange(!isPressed)}
      style={face.style}
      className={cx(face.className, isClustered && b.root.clustered, attached, attachedGlass !== undefined && isProminent !== isPressed && b.root.attachedAccentFocus, className)}
    >
      {face.content}
    </button>
  );
}
registerPressable(ToggleButton);
