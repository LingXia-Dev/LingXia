/** The edit history: what changed, who changed it and when, with a way to the place and undo of that step. */
import { cx } from '@lingxia/view';
import { Button } from '@liulidesign/core/Button';
import { Rows } from '../internal/Rows';
import { lineOf } from '../internal/longText';
import { nameWith } from '../internal/names';
import { jinshuText } from '../i18n/text';
import type { HistoryEntry, Origin } from '../schema/types';
import { MomentText } from './EditorNotice';
import { jinshuEditorRecipe as e } from './JinshuEditor.recipe';
import { originName, anywayText, refusalText, stepText } from './words';

export interface HistoryPanelProps {
  /** Oldest first, as the source sends them. */
  readonly entries: readonly HistoryEntry[];
  /** The step whose undo changed nothing, and who changed the same blocks since. */
  readonly refused?: { readonly batchId?: string; readonly changedBy?: readonly Origin[] } | null;
  /** The first changed block that is still in the document, to go to. */
  readonly placeOf: (entry: HistoryEntry) => string | null;
  readonly onShow: (blockId: string) => void;
  /** With `includeLaterEdits` it gives up what someone changed there since. */
  readonly onUndo?: (batchId: string, includeLaterEdits?: boolean) => void;
}

/** From this many on the panel is full, and builds only those near what it shows. */
const MANY_ENTRIES = 24;

export function HistoryPanel({ entries, refused, placeOf, onShow, onUndo }: HistoryPanelProps) {
  if (entries.length === 0) {
    return (
      <view className={e.history.base}>
        <text className={e.history.empty}>{jinshuText('@jinshu.editor.history.empty')}</text>
      </view>
    );
  }
  const newest = [...entries].reverse();
  const drawEntry = (entry: HistoryEntry) => {
    const said = stepText(entry);
    const place = placeOf(entry);
    const stuck = refused && refused.batchId === entry.batchId ? refused : null;
    const words = (
      <>
        <text className={cx(e.history.note, entry.undone ? e.history.noteUndone : e.history.noteDone)}>{lineOf(said)}</text>
        <view className={e.history.meta}>
          <text className={e.history.origin}>{originName(entry.origin)}</text>
          <MomentText at={entry.at} className={e.history.time} />
        </view>
        {stuck && <text role="alert" className={e.history.refused}>{refusalText(stuck.changedBy)}</text>}
        {stuck?.changedBy && <text className={e.history.refused}>{anywayText('undo', stuck.changedBy)}</text>}
      </>
    );
    return (
      <view key={entry.batchId} className={e.history.entry}>
        {place ? (
          <button aria-label={nameWith('@jinshu.editor.history.show', { note: said })} onClick={() => onShow(place)} className={cx(e.history.entryBody, e.history.entryButton)}>
            {words}
          </button>
        ) : (
          <view className={e.history.entryBody}>{words}</view>
        )}
        {!entry.undone && onUndo && (!stuck || stuck.changedBy) && (
          <Button label={jinshuText(stuck ? '@jinshu.editor.history.undoAnyway' : '@jinshu.editor.undo')} size="sm" variant="ghost" onClick={() => onUndo(entry.batchId, stuck !== null)} />
        )}
      </view>
    );
  };
  return (
    <view className={e.history.base}>
      {entries.length >= MANY_ENTRIES
        ? <Rows isLong items={newest} keyOf={entry => entry.batchId} renderRow={drawEntry} className={e.history.many} />
        : <scroll className={e.history.scroll}><view className={e.history.list}>{newest.map(drawEntry)}</view></scroll>}
    </view>
  );
}
