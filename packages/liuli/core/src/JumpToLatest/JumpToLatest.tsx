import { cx, useList, useLocal, type ListHandle, type ScrollEdgeEvent } from '@lingxia/view';
import { liuliText } from '../i18n/text';
import { Glyph } from '../internal/Glyph';
import { jumpToLatestRecipe as r } from './JumpToLatest.recipe';
import { dataOf } from '../internal/data';

/** What `useFollowLatest` reports of a List anchored at its end. */
export interface FollowLatest<T> {
  /** Spread onto the List. */
  readonly list: {
    items: readonly T[];
    getKey: (item: T, index: number) => string;
    ref: ListHandle;
    anchor: 'end';
    scrollEdgeAction: (event: ScrollEdgeEvent) => void | Promise<unknown>;
  };
  /** The List is at its end; true when empty. */
  readonly atEnd: boolean;
  /** Rows that arrived since it left the end. */
  readonly unseen: number;
  /** Goes to the newest row; the List follows from there. */
  jumpToLatest(options?: { durationMs?: number }): void;
}

/**
 * Following is the List's own (`anchor="end"`); the hook reports whether it is at its end and counts
 * what arrived since it left. A row already in view at the end is not held: the list is at its end and
 * keeps following. Key the conversation by its thread.
 */
export function useFollowLatest<T>(
  items: readonly T[],
  getKey: (item: T, index: number) => string,
  options?: {
    /** Hears every scroll edge, such as `start` to load older rows; what it returns, such as the load's Promise, is what the List receives. */
    scrollEdgeAction?: (event: ScrollEdgeEvent) => void | Promise<unknown>;
  },
): FollowLatest<T> {
  const count = items.length;
  const ref = useList();
  // The List's last end edge, whatever moved it; it opens at its end.
  const end = useLocal(true);
  // The newest row when the List left its end, by key.
  const seen = useLocal<string | null>(null);
  const atEnd = count === 0 || end.value;
  let unseen = 0;
  if (!atEnd) {
    // Counted back from the newest row; once the seen row is gone, every row is new.
    let at = count - 1;
    while (at >= 0 && getKey(items[at], at) !== seen.value) at--;
    unseen = at < 0 ? count : count - 1 - at;
  }
  const newest = count === 0 ? null : getKey(items[count - 1], count - 1);
  const onEdge = options?.scrollEdgeAction;
  return {
    list: {
      items,
      getKey,
      ref,
      anchor: 'end',
      scrollEdgeAction: event => {
        if (event.edge === 'end' && event.at !== end.value) {
          if (!event.at) seen.set(newest);
          end.set(event.at);
        }
        return onEdge?.(event);
      },
    },
    atEnd,
    unseen,
    jumpToLatest: options => ref.scrollToEnd(options),
  };
}

/** What JumpToLatest reads from a `useFollowLatest`. */
export type JumpToLatestScroll = Pick<FollowLatest<unknown>, 'atEnd' | 'unseen' | 'jumpToLatest'>;

export interface JumpToLatestProps {
  /** The List's `useFollowLatest`. */
  scroll: JumpToLatestScroll;
  /** How many are new, on the badge and in the default label, for a count of its own, such as unread messages only. Defaults to `scroll.unseen`. */
  count?: number;
  /** The button's name. Defaults to "Jump to the latest message" in the page's language, with the count of new ones. */
  label?: string;
  /** Draws the floating button in Liquid Glass over scrolling messages. @default false */
  glass?: boolean;
  className?: string;
  'data-testid'?: string;
}

/**
 * Shown while the List is away from its end: a button at the end corner over its bottom that goes
 * back to the newest message, with how many arrived meanwhile. Put it after the List in a box that holds both.
 */
export function JumpToLatest({ scroll, count, label, glass = false, className, 'data-testid': testId, ...attributes }: JumpToLatestProps) {
  if (scroll.atEnd) return null;
  const unseen = count ?? scroll.unseen;
  return (
    <button
      aria-label={label ?? liuliText('@liuli.conversation.latest', { count: unseen })}
      onClick={() => scroll.jumpToLatest()}
      data-testid={testId} {...dataOf(attributes)}
      className={cx(r.root.base, glass && r.root.glass, className)}
    >
      <Glyph name="arrow-down" className={r.icon.base} />
      {unseen > 0 && <text aria-hidden className={r.count.base}>{unseen > 99 ? '99+' : unseen}</text>}
    </button>
  );
}
