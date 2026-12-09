import { cx, useList, useLocal, type ListHandle, type ScrollEdgeEvent } from '@lingxia/view';
import { liuliText } from '../i18n/text';
import { Glyph } from '../internal/Glyph';
import { jumpToLatestRecipe as r } from './JumpToLatest.recipe';
import { dataOf } from '../internal/data';

/** A growing List's place: pass `ref`, `anchor` and `scrollEdgeAction` to the List, the whole to a JumpToLatest. */
export interface FollowLatest {
  /** The List's handle, for `jumpToLatest`. */
  ref: ListHandle;
  /** None while the List is empty. */
  anchor: { index: number; align: 'end' } | undefined;
  scrollEdgeAction: (event: ScrollEdgeEvent) => void | Promise<unknown>;
  /** The newest message is in view. */
  atEnd: boolean;
  /** Messages that arrived while the reader was further up. */
  unseen: number;
  /** Scrolls to the newest message. */
  jumpToLatest: () => void;
}

/**
 * Keeps a List on its newest row, such as a conversation's last message or a log's last line, as rows
 * arrive while the reader is there, and holds still while they read further up, counting what arrives
 * meanwhile. `items` are the List's rows and `getKey` names each, so rows dropped from the start or a
 * conversation swapped out keep the count right.
 */
export function useFollowLatest<T>(items: readonly T[], getKey: (item: T) => string): FollowLatest {
  const count = items.length;
  const following = useLocal(true);
  const newestKey = count === 0 ? null : getKey(items[count - 1]);
  // The newest row the reader has seen, by key.
  const seen = useLocal<string | null>(newestKey);
  const ref = useList();
  const atEnd = following.value;
  const seenAt = atEnd || seen.value === null ? -1 : items.findIndex(item => getKey(item) === seen.value);
  // A seen row that is gone (the rows were swapped or cleared) leaves nothing to hold: follow the end.
  const held = seenAt < 0 ? count - 1 : seenAt;
  return {
    ref,
    // At the end every new message moves the anchor, so the List follows; further up it stays put, index and all.
    anchor: count === 0 ? undefined : { index: Math.max(0, held), align: 'end' },
    scrollEdgeAction: event => {
      if (event.edge !== 'end') return;
      following.set(event.at);
      seen.set(newestKey);
    },
    atEnd,
    unseen: atEnd ? 0 : count - 1 - held,
    jumpToLatest: () => { seen.set(newestKey); ref.scrollToIndex(Math.max(0, count - 1), { align: 'end' }); },
  };
}

export interface JumpToLatestProps {
  /** The List's `useFollowLatest`. */
  scroll: FollowLatest;
  /** The button's name. Defaults to "Jump to the latest message" in the page's language, with the count of new ones. */
  label?: string;
  className?: string;
  'data-testid'?: string;
}

/**
 * Shown while the reader is up the List: a button at the end corner over its bottom that goes
 * back to the newest message, with how many arrived meanwhile. Put it after the List in a box that holds both.
 */
export function JumpToLatest({ scroll, label, className, 'data-testid': testId, ...attributes }: JumpToLatestProps) {
  if (scroll.atEnd) return null;
  const { unseen } = scroll;
  return (
    <button
      aria-label={label ?? liuliText('@liuli.conversation.latest', { count: unseen })}
      onClick={scroll.jumpToLatest}
      data-testid={testId} {...dataOf(attributes)}
      className={cx(r.root.base, className)}
    >
      <Glyph name="arrow-down" className={r.icon.base} />
      {unseen > 0 && <text aria-hidden className={r.count.base}>{unseen > 99 ? '99+' : unseen}</text>}
    </button>
  );
}
