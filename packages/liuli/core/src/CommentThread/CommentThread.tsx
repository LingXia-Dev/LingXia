import { cx, useLocal, type Child, type PointerInputEvent } from '@lingxia/view';
import { Avatar } from '../Avatar/Avatar';
import { Badge } from '../Badge/Badge';
import { Button } from '../Button/Button';
import { Composer } from '../Composer/Composer';
import { IconButton } from '../IconButton/IconButton';
import { Timestamp, type LocalDateTime } from '../Timestamp/Timestamp';
import type { Hue } from '../hue';
import { liuliText } from '../i18n/text';
import { dataOf } from '../internal/data';
import { useHandOff } from '../internal/handOff';
import { commentThreadRecipe as r } from './CommentThread.recipe';

/** Who wrote a comment. */
export interface CommentAuthor {
  name: string;
  /** A picture of them; without it, their initials. */
  src?: string;
  hue?: Hue;
}

/** One comment in a thread. */
export interface CommentData {
  id: string;
  author: CommentAuthor;
  /** When it was posted, in the page's wall time: `YYYY-MM-DDTHH:mm`. */
  at: LocalDateTime;
  text: string;
  /** Changed after it was posted. @default false */
  edited?: boolean;
}

export interface CommentThreadProps {
  /** The thread's accessible name: "Comments on the header image". */
  label: string;
  /** The opening comment, then its replies in order. */
  comments: readonly CommentData[];
  /** The minute now, for times written as "5 minutes ago". By default the device's. */
  now?: LocalDateTime;
  /** Folds the thread to its opening comment and how many replies it has. @default false */
  resolved?: boolean;
  /** Gives the thread a Resolve button, and a Reopen button once resolved. */
  onResolvedChange?: (resolved: boolean) => void;
  /** Gives the thread a field for a reply; runs with its text, trimmed. */
  onReply?: (text: string) => void;
  /** What a comment offers its reader at the end of its line: an IconButton, or a Menu to edit or delete it. */
  renderActions?: (comment: CommentData) => Child;
  className?: string;
  /** On the thread; a comment is `<id>-comment-<comment id>`, the buttons `<id>-resolve` and `<id>-reopen`, the reply field `<id>-reply`. */
  'data-testid'?: string;
}

/** A discussion on one thing: the opening comment and its replies, a field to reply, and resolving it when it is settled. */
export function CommentThread({ label, comments, now, resolved = false, onResolvedChange, onReply, renderActions, className, 'data-testid': testId, ...attributes }: CommentThreadProps) {
  const draft = useLocal('');
  // Resolve and Reopen replace each other; focus follows the press to the one that appears.
  const resolving = useHandOff();
  const id = (part: string) => (testId === undefined ? undefined : `${testId}-${part}`);
  const [first] = comments;
  if (!first) return null;

  if (resolved) {
    const count = comments.length - 1;
    return (
      <view role="group" aria-label={label} data-testid={testId} {...dataOf(attributes)} className={cx(r.root.base, r.root.resolved, className)}>
        <view className={r.folded.base}>
          <Avatar name={first.author.name} src={first.author.src} hue={first.author.hue} size="sm" decorative />
          <view className={r.summary.base}>
            <text className={r.summaryText.base}>{`${first.author.name}: ${first.text}`}</text>
            <view className={r.status.base}>
              <Badge label={liuliText('@liuli.comments.resolved')} tone="success" size="sm" />
              {count > 0 && <text className={r.count.base}>{liuliText('@liuli.comments.replies', { count })}</text>}
            </view>
          </view>
          {onResolvedChange && <Button label={liuliText('@liuli.comments.reopen')} variant="ghost" size="sm" ref={resolving.ref} onClick={resolving.then(() => onResolvedChange(false))} data-testid={id('reopen')} />}
        </view>
      </view>
    );
  }

  return (
    <view role="group" aria-label={label} data-testid={testId} {...dataOf(attributes)} className={cx(r.root.base, className)}>
      <view role="list" className={r.comments.base}>
        {comments.map((comment, index) => (
          <view key={comment.id} role="listitem" data-testid={id(`comment-${comment.id}`)} className={r.comment.base}>
            <Avatar name={comment.author.name} src={comment.author.src} hue={comment.author.hue} size="sm" decorative />
            <view className={r.body.base}>
              <view className={r.meta.base}>
                <text className={r.author.base}>{comment.author.name}</text>
                <Timestamp value={comment.at} now={now} className={r.time.base} />
                {comment.edited && <text className={r.time.base}>{`· ${liuliText('@liuli.comments.edited')}`}</text>}
                <view className={r.spacer.base} />
                {renderActions?.(comment)}
                {index === 0 && onResolvedChange && (
                  <IconButton icon="check" label={liuliText('@liuli.comments.resolve')} size="sm" ref={resolving.ref} onClick={resolving.then(() => onResolvedChange(true))} data-testid={id('resolve')} />
                )}
              </view>
              <text className={r.text.base}>{comment.text}</text>
            </view>
          </view>
        ))}
      </view>
      {onReply && (
        <Composer
          label={liuliText('@liuli.comments.reply')}
          placeholder={liuliText('@liuli.comments.reply')}
          bind={draft}
          onSubmit={({ text }) => { if (text) { onReply(text); draft.set(''); } }}
          data-testid={id('reply')}
        />
      )}
    </view>
  );
}

export interface CommentPinProps {
  /** Who opened the thread: their face marks the place. */
  author: CommentAuthor;
  /** Where it sits, as shares of the picture's width and height from its top left: 0 to 1. */
  x: number;
  y: number;
  /** How many replies the thread has, read with the pin. @default 0 */
  replies?: number;
  /** The pin of the thread open beside the picture. @default false */
  selected?: boolean;
  /** @default false */
  resolved?: boolean;
  onClick?: () => void;
  'data-testid'?: string;
}

/** A thread's place on a picture or a page, marked by the face of who opened it. Put it in a CommentLayer's `pins`. */
export function CommentPin({ author, x, y, replies = 0, selected = false, resolved = false, onClick, 'data-testid': testId }: CommentPinProps) {
  const name = replies > 0 ? liuliText('@liuli.comments.pinReplies', { name: author.name, count: replies }) : liuliText('@liuli.comments.pin', { name: author.name });
  // A picture is not mirrored, so its places are measured from its left in every language.
  const at = { left: `${Math.max(0, Math.min(1, x)) * 100}%` as const, top: `${Math.max(0, Math.min(1, y)) * 100}%` as const };
  return (
    <button aria-label={name} aria-pressed={selected} onClick={onClick} data-testid={testId} className={cx(r.pin.base, selected && r.pin.selected, resolved && r.pin.resolved)} style={at}>
      <Avatar name={author.name} src={author.src} hue={author.hue} size="sm" decorative />
    </button>
  );
}

/** Where a comment goes on a picture, as shares of its width and height. */
export interface CommentPlace { readonly x: number; readonly y: number }

export interface CommentLayerProps {
  /** What the comments are on: a picture, a page drawn at its own size. */
  children: Child;
  /** CommentPins, placed over it. */
  pins?: Child;
  /** Makes a tap on the picture start a comment there; runs with the place as shares of its width and height. */
  onPlace?: (place: CommentPlace) => void;
  className?: string;
  /** On the layer; the area that takes a tap is `<id>-target`. */
  'data-testid'?: string;
}

/** A picture with comment pins over it; with `onPlace`, a tap on it starts a comment at that place. */
export function CommentLayer({ children, pins, onPlace, className, 'data-testid': testId }: CommentLayerProps) {
  const place = onPlace && {
    onPointer: (event: PointerInputEvent) => {
      if (event.phase !== 'up' || !(event.width > 0) || !(event.height > 0)) return;
      onPlace({ x: Math.max(0, Math.min(1, event.x / event.width)), y: Math.max(0, Math.min(1, event.y / event.height)) });
    },
  };
  return (
    <view data-testid={testId} className={cx(r.layer.base, className)}>
      {children}
      {place && <view {...place} aria-label={liuliText('@liuli.comments.place')} data-testid={testId === undefined ? undefined : `${testId}-target`} className={r.target.base} />}
      {pins}
    </view>
  );
}
