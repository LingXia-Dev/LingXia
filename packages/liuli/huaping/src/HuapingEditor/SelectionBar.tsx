import { ButtonGroup } from '@liulidesign/core/ButtonGroup';
import { IconButton } from '@liulidesign/core/IconButton';
import { Menu } from '@liulidesign/core/Menu';
import { ToggleButton } from '@liulidesign/core/ToggleButton';
import { huapingText } from '../i18n/text';
import { type BoardActions, boardMenu } from './boardMenu';
import { brushIcon, cropIcon, duplicateIcon } from './icons';
import { drawnKeys } from './SurfaceMenu';
import { huapingEditorRecipe as r } from './HuapingEditor.recipe';

export interface SelectionBarProps {
  readonly count: number;
  readonly actions: BoardActions;
  /** There is a keyboard: the rows of its menu say their keys. */
  readonly isKeyed?: boolean;
  /** Picks several things one by one, for a finger that has no Shift. */
  readonly adding?: { readonly isOn: boolean; readonly toggle: () => void };
  /** Has room for more than what is done all the time. */
  readonly isRoomy?: boolean;
  readonly testId?: string;
}

/** What is done most with what is picked; the rest behind More, and all of it in the board's menu. */
export function SelectionBar({ count, actions, isKeyed = false, adding, isRoomy = false, testId }: SelectionBarProps) {
  const id = (name: string) => testId && `${testId}-${name}`;
  const { editText, crop, duplicate, brush, remove, unlock } = actions;
  return (
    <view className={r.bar.base} data-testid={testId}>
      <text role="status" className={r.status.base}>{huapingText('@huaping.selected', { count })}</text>
      {adding && <ToggleButton keepFocus size="sm" variant="ghost" label={huapingText('@huaping.pickSeveral')} icon="checklist" labelHidden value={adding.isOn} onChange={adding.toggle} data-testid={id('several')} />}
      <ButtonGroup label={huapingText('@huaping.actions')} variant="ghost" size="sm">
        {unlock
          ? [<IconButton key="unlock" keepFocus label={huapingText('@huaping.unlock')} icon="unlock" onClick={unlock} data-testid={id('unlock')} />]
          : [
              editText && <IconButton key="text" label={huapingText('@huaping.editText')} icon="text-input" onClick={editText} data-testid={id('text')} />,
              crop && <IconButton key="crop" keepFocus label={huapingText('@huaping.crop')} icon={cropIcon} onClick={crop} data-testid={id('crop')} />,
              <IconButton key="copy" keepFocus label={huapingText('@huaping.duplicate')} icon={duplicateIcon} onClick={duplicate} data-testid={id('duplicate')} />,
              isRoomy && brush && <IconButton key="brush" keepFocus label={huapingText('@huaping.brush')} icon={brushIcon} onClick={brush} data-testid={id('brush')} />,
              <IconButton key="delete" keepFocus label={huapingText('@huaping.delete')} icon="delete" onClick={remove} data-testid={id('delete')} />,
              <Menu key="more" label={huapingText('@huaping.more')} items={boardMenu(isRoomy ? { ...actions, brush: undefined } : actions, testId, true, isKeyed ? drawnKeys : undefined)} placement="top" alignment="end">
                <IconButton keepFocus label={huapingText('@huaping.more')} icon="more" data-testid={id('more')} />
              </Menu>,
            ]}
      </ButtonGroup>
    </view>
  );
}
