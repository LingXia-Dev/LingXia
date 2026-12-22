import { useLocal, type ReorderEvent } from '@lingxia/view';
import { liuliText } from '../i18n/text';
import { Glyph } from './Glyph';
import { reorderRecipe as r } from './reorder.recipe';

/** A row's grip: a mouse drags it, keys and a reader move the row by it. */
export function ReorderGrip({ label, 'data-testid': testId }: { label: string; 'data-testid'?: string }) {
  return (
    <view reorderHandle aria-label={label} className={r.grip.base} data-testid={testId}>
      <Glyph name="grip" className={r.glyph.base} />
    </view>
  );
}

/**
 * The container's `onReorder` and the status line that announces each move, which a list mounts
 * once beside its rows: the engine moves focus with the grip but says nothing itself.
 */
export function useReorder(count: number, onReorder: ((event: ReorderEvent) => void) | undefined) {
  // The place, not the words: words are formatted in render, where the page's language is known.
  const moves = useLocal({ place: 0, count: 0 });
  const handle = onReorder && ((event: ReorderEvent) => {
    moves.set({ place: event.toIndex + 1, count: moves.value.count + 1 });
    onReorder(event);
  });
  const { place } = moves.value;
  // A second move to the same place must still read as a change: an invisible mark alternates.
  const said = place > 0 ? liuliText('@liuli.movedTo', { place, count }) + (moves.value.count % 2 ? '' : '\u200B') : '';
  const status = onReorder ? <text role="status" className={r.status.base}>{said}</text> : null;
  return { onReorder: handle, status };
}
