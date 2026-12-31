import { IconButton } from '@liulidesign/core/IconButton';
import { ButtonGroup } from '@liulidesign/core/ButtonGroup';
import { Icon } from '@liulidesign/core/Icon';
import { huapingText } from '../i18n/text';
import type { HuapingSaveStatus } from '../source/types';
import { huapingEditorRecipe as r } from './HuapingEditor.recipe';

const STATE_ICONS = { saved: 'success', dirty: 'upload', saving: 'upload', conflict: 'warning', failed: 'error' } as const;

/** That something waits which the page itself asks about. */
function Waits({ isShort }: { isShort: boolean }) {
  const words = huapingText('@huaping.waits');
  return isShort ? <view role="status" aria-label={words}><Icon name="message" size="sm" label={words} className={r.status.icon} /></view> : <text role="status" className={r.status.base}>{words}</text>;
}

/** Whether the drawing is stored: in words, or on a narrow board as an icon that says them, unless the Save button's own icon does. */
function SaveState({ status, isShort, hasButton }: { status: HuapingSaveStatus; isShort: boolean; hasButton: boolean }) {
  const words = huapingText('@huaping.saveState', { state: status });
  const isBad = status === 'failed' || status === 'conflict';
  if (isShort) return <view role="status" aria-label={words}>{(isBad || !hasButton) && <Icon name={STATE_ICONS[status]} size="sm" label={words} className={isBad ? r.status.iconDanger : r.status.icon} />}</view>;
  return <text role="status" className={status === 'failed' ? r.status.danger : r.status.base}>{words}</text>;
}

export interface HistoryBarProps {
  readonly hasTurns: boolean;
  readonly canUndo: boolean;
  readonly canRedo: boolean;
  /** Absent where nothing is saved. */
  readonly saveStatus?: HuapingSaveStatus;
  readonly isAutoSaved: boolean;
  readonly canSave: boolean;
  readonly canOnlyRead: boolean;
  /** What is drawn has not reached Logic. */
  readonly waits: boolean;
  /** Icons in place of words. */
  readonly isShort: boolean;
  readonly onTurn: (direction: 'undo' | 'redo') => void;
  readonly onSave: () => void;
  readonly testId?: string;
}

/** Undo, redo, Save, and how the drawing is saved. */
export function HistoryBar({ hasTurns, canUndo, canRedo, saveStatus, isAutoSaved, canSave, canOnlyRead, waits, isShort, onTurn, onSave, testId }: HistoryBarProps) {
  const isSaving = saveStatus === 'saving';
  const isSaved = saveStatus === 'saved';
  return (
    <view className={r.bar.base}>
      <ButtonGroup label={huapingText('@huaping.history')} variant="ghost" size="sm">
        {hasTurns && <IconButton keepFocus label={huapingText('@huaping.undo')} icon="undo" disabled={!canUndo} onClick={() => onTurn('undo')} data-testid={testId && `${testId}-undo`} />}
        {hasTurns && <IconButton keepFocus label={huapingText('@huaping.redo')} icon="redo" disabled={!canRedo} onClick={() => onTurn('redo')} data-testid={testId && `${testId}-redo`} />}
        {saveStatus && !isAutoSaved && <IconButton keepFocus label={huapingText('@huaping.save')} icon={isShort && isSaved ? STATE_ICONS.saved : 'save'} loading={isShort && isSaving} disabled={!canSave || isSaved || isSaving} onClick={onSave} data-testid={testId && `${testId}-save`} />}
      </ButtonGroup>
      {saveStatus && !canOnlyRead && <SaveState status={saveStatus} isShort={isShort} hasButton={!isAutoSaved} />}
      {waits && <Waits isShort={isShort} />}
    </view>
  );
}
