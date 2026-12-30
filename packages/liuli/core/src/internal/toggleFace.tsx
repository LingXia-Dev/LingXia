import { cx, type Child } from '@lingxia/view';
import type { IconRef } from '../Icon/Icon';
import type { ToggleButtonSize, ToggleButtonVariant } from '../ToggleButton/ToggleButton';
import { toggleButtonRecipe as r } from '../ToggleButton/ToggleButton.recipe';
import { Glyph, glyphGrowth, useTextGrowth } from './Glyph';

const glyphSides = { sm: 16, md: 18, lg: 20 } satisfies Record<ToggleButtonSize, number>;
const squareSides = { sm: 32, md: 40, lg: 48 } satisfies Record<ToggleButtonSize, number>;

/**
 * A toggle's face and box: the classes for its state, the square an
 * icon-only toggle keeps as its glyph grows with text, and what it draws.
 */
export function useToggleFace(look: { label: string; size: ToggleButtonSize; variant?: ToggleButtonVariant; isOn: boolean; icon?: IconRef; pressedIcon?: IconRef; labelHidden?: boolean; attachedGlass?: 'horizontal' | 'vertical'; isProminent?: boolean }) {
  const { label, size, variant = 'secondary', isOn, icon, pressedIcon, labelHidden, attachedGlass, isProminent = false } = look;
  const attached = isProminent ? r.root.attachedGlass.prominent : r.root.attachedGlass;
  const glyph = useTextGrowth(glyphSides[size], glyphGrowth);
  const side = labelHidden && glyph ? squareSides[size] + glyph.width - glyphSides[size] : undefined;
  const shown = isOn && pressedIcon !== undefined ? pressedIcon : icon;
  const content: Child = (
    <>
      {shown !== undefined && <Glyph name={shown} side={glyphSides[size]} className={r.glyph.size[size]} />}
      {!labelHidden && <text className={cx(r.label.base, r.label.size[size])}>{label}</text>}
    </>
  );
  return {
    className: cx(r.root.base, variant === 'ghost' ? r.root.ghost[isOn ? 'on' : 'off'] : variant === 'glass' ? (attachedGlass ? cx(attached[isOn ? 'on' : 'off'], r.root.attachedGlass[attachedGlass]) : r.root.glass[isOn ? 'on' : 'off']) : isOn ? r.root.on : r.root.off, labelHidden ? r.root.square[size] : r.root.size[size]),
    style: side === undefined ? undefined : { width: side, height: side },
    content,
  };
}

