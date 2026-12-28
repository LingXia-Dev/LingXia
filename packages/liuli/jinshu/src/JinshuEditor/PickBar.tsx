/** What can be done with the blocks, or items of a list, selected together. */
import { IconButton } from '@liulidesign/core/IconButton';
import type { IconRef } from '@liulidesign/core/Icon';
import { Menu, type MenuEntry } from '@liulidesign/core/Menu';
import { Tooltip } from '@liulidesign/core/Tooltip';
import { useLocal } from '@lingxia/view';
import { jinshuText } from '../i18n/text';
import { jinshuEditorRecipe as e } from './JinshuEditor.recipe';

/** What takes the blocks' text whole: the keyboard's own Copy and Cut, or only the bar's, as the field that hears the keyboard is told of neither; `refused` once the bar's could not. */
export type ClipReach = 'keys' | 'bar' | 'refused';

/** Scissors, drawn as Liuli's own icons are; its set has none. */
const CUT_ICON = {
  paths: ['M9 6a3 3 0 1 1-6 0 3 3 0 0 1 6 0', 'M8.12 8.12 12 12', 'M20 4 8.12 15.88', 'M9 18a3 3 0 1 1-6 0 3 3 0 0 1 6 0', 'M14.8 14.8 20 20'],
};

export interface PickBarProps {
  readonly count: number;
  /** Little room: the number stands for the words. */
  readonly isNarrow: boolean;
  /** For list items: what else can be done with them. */
  readonly itemMenu?: () => MenuEntry[];
  readonly canMoveUp: boolean;
  readonly canMoveDown: boolean;
  readonly canAskAgent: boolean;
  readonly clip: ClipReach;
  /** Selects all that stand beside them, or what holds them once they are; absent when nothing is left to select. */
  readonly onAll?: () => void;
  readonly onMove: (step: -1 | 1) => void;
  readonly onDuplicate: () => void;
  readonly onCut: () => void;
  readonly onCopy: () => void;
  readonly onAskAgent: () => void;
  readonly onDelete: () => void;
  readonly onDone: () => void;
  readonly 'data-testid'?: string;
}

export function PickBar({ count, isNarrow, itemMenu, canMoveUp, canMoveDown, canAskAgent, clip, onAll, onMove, onDuplicate, onCut, onCopy, onAskAgent, onDelete, onDone, 'data-testid': testId }: PickBarProps) {
  const isMore = useLocal(false);
  const more = jinshuText('@jinshu.editor.pick.more');
  const selected = jinshuText('@jinshu.editor.pick.count', { count, of: itemMenu ? 'items' : 'blocks' });
  const action = (label: string, icon: IconRef, onClick: () => void, disabled = false) => (
    <Tooltip content={label} placement="top"><IconButton label={label} icon={icon} size="sm" disabled={disabled} onClick={onClick} /></Tooltip>
  );
  return (
    <view className={e.pickBar.stack}>
      {clip !== 'keys' && <text role="status" className={e.pickBar.note}>{jinshuText('@jinshu.editor.pick.tooLong', { clip })}</text>}
      <view role="toolbar" aria-label={jinshuText('@jinshu.editor.pick.toolbar')} data-testid={testId} className={e.pickBar.base}>
        <text role="status" aria-label={selected} className={e.pickBar.count}>{isNarrow ? count : selected}</text>
        <scroll className={e.pickBar.scroll}>
          <view className={e.pickBar.row}>
            {action(jinshuText('@jinshu.editor.pick.all'), 'checklist', () => onAll?.(), !onAll)}
            {action(jinshuText('@jinshu.editor.blockMenu.moveUp'), 'arrow-up', () => onMove(-1), !canMoveUp)}
            {action(jinshuText('@jinshu.editor.blockMenu.moveDown'), 'arrow-down', () => onMove(1), !canMoveDown)}
            {itemMenu && (
              <Menu label={more} size="sm" placement="top" open={isMore.value} onOpenChange={open => isMore.set(open)} items={isMore.value ? itemMenu() : []}>
                <Tooltip content={more} placement="top"><IconButton label={more} icon="more-vertical" size="sm" /></Tooltip>
              </Menu>
            )}
            {action(jinshuText('@jinshu.editor.pick.duplicate'), 'layers', onDuplicate)}
            {action(jinshuText('@jinshu.editor.pick.cut'), CUT_ICON, onCut)}
            {action(jinshuText('@jinshu.editor.pick.copy'), 'copy', onCopy)}
            {canAskAgent && action(jinshuText('@jinshu.editor.blockMenu.askAgent'), 'message', onAskAgent)}
            {action(jinshuText('@jinshu.editor.pick.delete'), 'delete', onDelete)}
          </view>
        </scroll>
        {action(jinshuText('@jinshu.editor.pick.done'), 'close', onDone)}
      </view>
    </view>
  );
}
