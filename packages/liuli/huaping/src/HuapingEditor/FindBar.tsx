import { type Editor, useLocal, useRef, useTimer } from '@lingxia/view';
import { Icon } from '@liulidesign/core/Icon';
import { IconButton } from '@liulidesign/core/IconButton';
import { huapingText } from '../i18n/text';
import { pasteInto } from '../internal/paste';
import type { DrawingElement } from '../schema/types';
import { huapingEditorRecipe as r } from './HuapingEditor.recipe';

export interface FindBarProps {
  /** Whoever opens the bar focuses it: the board's own field has the keyboard until then. */
  readonly field: Editor;
  readonly elements: readonly DrawingElement[];
  /** Goes to what was found: the text, or the shape it labels. */
  readonly onShow: (id: string) => void;
  /** Told all that is found, to be marked on the board; empty when the search ends. */
  readonly onMatches?: (ids: readonly string[]) => void;
  readonly onDismiss: () => void;
  readonly testId?: string;
}

/** Typing goes on for as long as the letters come faster than this. */
const PAUSE_MS = 150;

/** The elements with these words, in drawing order; a label counts as its shape. */
function found(elements: readonly DrawingElement[], typed: string): string[] {
  const words = typed.trim().toLowerCase();
  if (!words) return [];
  return elements.flatMap(element => {
    if (element.isDeleted) return [];
    const text = element.type === 'text' ? element.originalText : ((element as { name?: string | null }).name ?? '');
    return text.toLowerCase().includes(words) ? [(element.type === 'text' && element.containerId) || element.id] : [];
  });
}

/** Finds words on the board: the first match shows while they are typed, Enter and the arrows go through the rest. */
export function FindBar({ field, elements, onShow, onMatches, onDismiss, testId }: FindBarProps) {
  const words = useLocal('');
  /** The match last gone to, by its id: the board may change under the search. */
  const at = useLocal<string | null>(null);
  const pause = useTimer();
  /** The words the board was last searched for. */
  const searched = useRef('');
  const matches = useRef<{ elements: readonly DrawingElement[]; typed: string; ids: string[] } | null>(null);
  const matchesFor = (typed: string) => {
    if (matches.current?.elements !== elements || matches.current.typed !== typed)
      matches.current = { elements, typed, ids: found(elements, typed) };
    return matches.current.ids;
  };
  const ids = matchesFor(words.value);
  const place = at.value === null ? -1 : ids.indexOf(at.value);
  const show = (id: string) => {
    at.set(id);
    onShow(id);
  };
  const search = (typed: string) => {
    pause.cancel();
    if (searched.current === typed.trim()) return false;
    searched.current = typed.trim();
    const all = matchesFor(typed);
    onMatches?.(all);
    if (all.length) show(all[0]);
    return true;
  };
  const type = (typed: string) => {
    words.set(typed);
    at.set(null);
    pause.after(PAUSE_MS, () => search(typed));
  };
  const go = (by: 1 | -1) => {
    search(words.value);
    if (ids.length) show(ids[(Math.max(place, 0) + by + ids.length) % ids.length]);
  };
  // Enter before the pause is over takes the first match at once.
  const enter = () => {
    if (!search(words.value)) go(1);
  };
  const close = () => {
    pause.cancel();
    onMatches?.([]);
    onDismiss();
  };
  const take = (act: () => void) => (event: { preventDefault(): void }) => {
    event.preventDefault();
    act();
  };
  const [back, on] = [take(() => go(-1)), take(() => go(1))];
  return (
    <view role="group" aria-label={huapingText('@huaping.find')} className={r.find.base} data-testid={testId}>
      <view className={r.find.box}>
        <Icon name="search" size="sm" className={r.find.icon} />
        <input
          ref={field}
          dir="auto"
          type="search"
          aria-label={huapingText('@huaping.find')}
          placeholder={huapingText('@huaping.findPlaceholder')}
          value={words.value}
          onChange={type}
          onPaste={pasteInto(field, { isOneLine: true })}
          autoCapitalize="none"
          autoComplete="off"
          spellCheck={false}
          enterKeyHint="search"
          onSubmit={enter}
          keys={{ Escape: take(close), 'Shift+Enter': back, ArrowUp: back, ArrowDown: on }}
          className={r.find.field}
          data-testid={testId && `${testId}-words`}
        />
        <text role="status" className={r.find.count}>{words.value.trim() ? huapingText('@huaping.foundPlace', { place: Math.max(place, 0) + 1, count: ids.length }) : ''}</text>
      </view>
      <view aria-hidden className={r.find.divider} />
      <IconButton size="sm" variant="ghost" keepFocus icon="chevron-up" label={huapingText('@huaping.findStep', { way: 'previous' })} disabled={!ids.length} onClick={() => go(-1)} data-testid={testId && `${testId}-previous`} />
      <IconButton size="sm" variant="ghost" keepFocus icon="chevron-down" label={huapingText('@huaping.findStep', { way: 'next' })} disabled={!ids.length} onClick={() => go(1)} data-testid={testId && `${testId}-next`} />
      <IconButton size="sm" variant="ghost" keepFocus icon="close" label={huapingText('@huaping.dismiss')} onClick={close} data-testid={testId && `${testId}-close`} />
    </view>
  );
}
