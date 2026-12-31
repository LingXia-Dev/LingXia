import type { Child } from '@lingxia/view';
import { Kbd } from '@liulidesign/core/Kbd';
import { Menu } from '@liulidesign/core/Menu';
import { huapingText } from '../i18n/text';
import { type BoardActions, boardMenu } from './boardMenu';
import { huapingEditorRecipe as r } from './HuapingEditor.recipe';
import { caps } from './keys';

/** The keys of a chord, drawn at the end of a menu row. */
export const drawnKeys = (chord: string): Child => <Kbd keys={caps(chord)} />;

export interface SurfaceMenuProps {
  readonly actions: BoardActions;
  /** There is a keyboard: the rows say their keys. */
  readonly isKeyed: boolean;
  readonly disabled: boolean;
  readonly onOpenChange: (isOpen: boolean) => void;
  readonly testId?: string;
  /** What is drawn on. */
  readonly children: Child;
}

/** The board's own menu. It is a component of its own so that a pan, which changes none of its rows, does not write them again. */
export function SurfaceMenu({ actions, isKeyed, disabled, onOpenChange, testId, children }: SurfaceMenuProps) {
  return (
    <Menu openOn="context" label={huapingText('@huaping.actions')} items={boardMenu(actions, testId, false, isKeyed ? drawnKeys : undefined)} onOpenChange={onOpenChange} disabled={disabled} className={r.menu.base}>
      {children}
    </Menu>
  );
}
