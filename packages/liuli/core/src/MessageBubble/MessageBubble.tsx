import { cx, useLocal, type Child } from '@lingxia/view';
import { Button } from '../Button/Button';
import { CopyButton } from '../CopyButton/CopyButton';
import { IconButton } from '../IconButton/IconButton';
import { Popover } from '../Popover/Popover';
import { ToggleButton } from '../ToggleButton/ToggleButton';
import { liuliText } from '../i18n/text';
import { Glyph } from '../internal/Glyph';
import { SpinnerMark } from '../internal/spinner';
import { messageBubbleRecipe as r } from './MessageBubble.recipe';
import { dataOf } from '../internal/data';
import { scanBareLink } from '../internal/autolink';

/** `end` is the user\'s own message; `start` is someone else\'s. */
export type MessageSide = 'start' | 'end';
export type MessageStatus = 'sending' | 'sent' | 'failed';

/** A kind of word drawn as a token in the message: `@` people, `#` topics, `/` commands. */
export interface MessageToken {
  /** The character that starts the word, as in Composer's `triggers`. */
  char: string;
  /** Makes each such word a link: runs with the word, its character included. */
  onClick?: (word: string) => void;
}

type Run = { text: string; token?: MessageToken; href?: string };

/** Bare addresses in a stretch of text, as link runs. */
function linksOf(text: string): Run[] {
  const runs: Run[] = [];
  let plain = '';
  for (let at = 0; at < text.length;) {
    const found = scanBareLink(text, at);
    if (found) {
      if (plain) runs.push({ text: plain });
      plain = '';
      runs.push({ text: found.text, href: found.href });
      at += found.text.length;
    } else plain += text[at++];
  }
  if (plain) runs.push({ text: plain });
  return runs;
}

/** A token's word: its character after a space, a line's start or a bracket, then letters, digits, `_`, `.` or `-`, not ending in `.` or `-`. */
function runsOf(text: string, tokens: readonly MessageToken[]): Run[] {
  if (tokens.length === 0) return [{ text }];
  const escape = (char: string) => char.replace(/[\\^$.*+?()[\]{}|-]/g, '\\$&');
  const pattern = new RegExp(`(^|[\\s(\\[])([${tokens.map(each => escape(each.char)).join('')}][\\p{L}\\p{N}_](?:[\\p{L}\\p{N}_.-]*[\\p{L}\\p{N}_])?)`, 'gu');
  const runs: Run[] = [];
  let from = 0;
  for (const match of text.matchAll(pattern)) {
    const start = match.index + match[1].length;
    if (start > from) runs.push({ text: text.slice(from, start) });
    runs.push({ text: match[2], token: tokens.find(each => each.char === match[2][0]) });
    from = start + match[2].length;
  }
  if (from < text.length) runs.push({ text: text.slice(from) });
  return runs;
}

export interface MessageBubbleProps {
  /** The message. Long words and addresses break to fit. */
  text?: string;
  /** In place of `text`: a Markdown, a Thumbnail, a file row. */
  children?: Child;
  /** Words in `text` drawn as tokens, by the character that starts them: `[{ char: '@', onClick: openProfile }, { char: '#' }]`. @default [] */
  tokens?: readonly MessageToken[];
  /** Makes web and e-mail addresses in `text` links, opened with their address (`https://…`, `mailto:…`); check it is one to open. Without it they are text. */
  onLinkClick?: (href: string) => void;
  /** Still being written: `text` fills its lines as the words come, and divides them well once it is done. A Markdown in `children` takes its own. @default false */
  streaming?: boolean;
  /** @default 'start' */
  side?: MessageSide;
  /** Who wrote it, shown over the first bubble of their run. */
  author?: string;
  /** Their Avatar, at the bubble\'s start. For the other bubbles of a run pass `hasAvatarSpace` to keep the edge. */
  avatar?: Child;
  /** Keeps the avatar\'s width empty. @default false */
  hasAvatarSpace?: boolean;
  /** A line under the bubble, as the app writes it: the time, "Sending", "Not sent". */
  meta?: string;
  /** `failed` adds an error mark to `meta`; say what failed in `meta`. */
  status?: MessageStatus;
  /** Beside `meta`, for a failed message: a Button that sends it again. */
  action?: Child;
  /** Whether the same person\'s bubble comes right before this one: tightens the corner toward it. @default false */
  joinedBefore?: boolean;
  /** Whether the same person\'s bubble comes right after. @default false */
  joinedAfter?: boolean;
  className?: string;
  'data-testid'?: string;
}

/** One message of a conversation. */
export function MessageBubble({
  text, children, tokens = [], onLinkClick, streaming = false, side = 'start', author, avatar, hasAvatarSpace = false, meta, status, action,
  joinedBefore = false, joinedAfter = false, className, 'data-testid': testId, ...attributes
}: MessageBubbleProps) {
  const failed = status === 'failed';
  const hasAvatar = avatar !== undefined || hasAvatarSpace;
  return (
    <view data-testid={testId} {...dataOf(attributes)} className={cx(r.root.base, r.root.side[side], className)}>
      <view className={cx(r.line.base, r.line.side[side])}>
        {hasAvatar && <view className={r.avatar.base}>{avatar}</view>}
        <view className={cx(r.column.base, r.column.side[side])}>
          {author !== undefined && <text className={r.author.base}>{author}</text>}
          <view className={cx(r.bubble.base, r.bubble.side[side], joinedBefore && r.bubble.joinBefore[side], joinedAfter && r.bubble.joinAfter[side])}>
            {children ?? (
              <text className={cx(r.text.base, streaming ? r.text.growing : r.text.whole)}>
                {text === undefined || (tokens.length === 0 && onLinkClick === undefined) ? text : runsOf(text, tokens).flatMap(run => (run.token === undefined && onLinkClick ? linksOf(run.text) : [run])).map((run, index, runs) => {
                  if (run.href !== undefined && onLinkClick) {
                    const href = run.href;
                    const ordinal = runs.slice(0, index).filter(each => each.href !== undefined).length;
                    return <link key={`link-${index}`} onClick={() => onLinkClick(href)} data-testid={testId && `${testId}-link-${ordinal}`} className={cx(r.link.base, r.link.side[side])}>{run.text}</link>;
                  }
                  if (run.token === undefined) return run.text;
                  const ordinal = runs.slice(0, index).filter(each => each.token !== undefined).length;
                  const { onClick } = run.token;
                  const className = cx(r.token.base, r.token.side[side]);
                  return onClick === undefined
                    ? <span key={`token-${index}`} className={className}>{run.text}</span>
                    : <link key={`token-${index}`} onClick={() => onClick(run.text)} data-testid={testId && `${testId}-token-${ordinal}`} className={className}>{run.text}</link>;
                })}
              </text>
            )}
          </view>
        </view>
      </view>
      {(meta !== undefined || action !== undefined) && (
        <view className={cx(r.meta.base, hasAvatar && r.meta.afterAvatar)}>
          {failed && <Glyph name="error" className={r.statusIcon.base} />}
          {meta !== undefined && <text className={cx(r.metaText.base, failed && r.metaText.failed)}>{meta}</text>}
          {action}
        </view>
      )}
    </view>
  );
}

export interface MessageReasoningProps {
  /** The one line that is always shown, and the toggle's name: "Thought for 8 seconds". */
  label: string;
  /** The reasoning itself, shown while open. */
  text: string;
  /** Still being written: a spinner sits before the label and the toggle reports busy. @default false */
  streaming?: boolean;
  /** Keeps an avatar's width empty before it, so it lines up with the bubbles of a run. @default false */
  hasAvatarSpace?: boolean;
  /** Open on first render, uncontrolled. @default false */
  defaultOpen?: boolean;
  /** Controlled open state; pass `onOpenChange` with it. Unset, it opens and closes on its own. */
  open?: boolean;
  onOpenChange?: (open: boolean) => void;
  className?: string;
  /** On the toggle; the text gets `<testid>-text`. */
  'data-testid'?: string;
}

/** How an assistant got to its answer, folded to one quiet line over the message it belongs to. */
export function MessageReasoning({ label, text, streaming = false, hasAvatarSpace = false, defaultOpen = false, open, onOpenChange, className, 'data-testid': testId, ...attributes }: MessageReasoningProps) {
  const local = useLocal(defaultOpen);
  const expanded = open ?? local.value;
  const toggle = () => {
    if (open === undefined) local.set(!expanded);
    onOpenChange?.(!expanded);
  };
  return (
    <view className={cx(r.reasoning.base, hasAvatarSpace && r.reasoning.afterAvatar, className)}>
      <button aria-label={label} aria-expanded={expanded} aria-busy={streaming || undefined} onClick={toggle} data-testid={testId} {...dataOf(attributes)} className={r.reasoningToggle.base}>
        {streaming && <SpinnerMark className={r.reasoningSpinner.base} />}
        <text className={r.reasoningLabel.base}>{label}</text>
        <Glyph name="chevron-down" className={cx(r.reasoningChevron.base, expanded && r.reasoningChevron.open)} />
      </button>
      {/* Kept in the tree so the box can close around it; closed, it is clipped to nothing and hidden. */}
      <view aria-hidden={!expanded || undefined} className={cx(r.reasoningBox.base, !expanded && r.reasoningBox.closed)}>
        <text data-testid={testId && `${testId}-text`} className={r.reasoningText.base}>{text}</text>
      </view>
    </view>
  );
}

/** Where a tool run stands: `waiting` is held until the user allows or denies it; `denied` is one they refused. */
export type MessageToolCallStatus = 'running' | 'done' | 'failed' | 'denied' | 'waiting';

export interface MessageToolCallApproval {
  onAllow: () => void;
  onDeny: () => void;
  /** The allow button's words: "Delete files". Defaults to "Allow" in the page's language. */
  allowLabel?: string;
  /** The deny button's words. Defaults to "Deny" in the page's language. */
  denyLabel?: string;
  /** Allowing removes, spends or sends something that cannot be taken back: the allow button is drawn destructive. @default false */
  destructive?: boolean;
}

export type MessageToolCallState =
  | {
      status: 'waiting';
      /** The two answers, shown under the line with the details open while it waits. */
      approval: MessageToolCallApproval;
    }
  | { status: MessageToolCallStatus; approval?: never };

export type MessageToolCallProps = MessageToolCallState & {
  /** What the tool does or did, in one line: "Searched the web for tide times", "npm test". */
  label: string;
  /** A short fact after the label: "2.4 s", "3 results". */
  meta?: string;
  /** The details, shown while open: its arguments and what it returned, as a CodeBlock, a Markdown or text. Without them the line does not open. */
  children?: Child;
  /** Keeps an avatar's width empty before it, so it lines up with the bubbles of a run. @default false */
  hasAvatarSpace?: boolean;
  /** Open on first render, uncontrolled. @default false */
  defaultOpen?: boolean;
  /** Controlled open state; pass `onOpenChange` with it. Unset, it opens and closes on its own. */
  open?: boolean;
  onOpenChange?: (open: boolean) => void;
  className?: string;
  /** On the line; the details get `<testid>-details`, the answers `<testid>-allow` and `<testid>-deny`. */
  'data-testid'?: string;
};

const glyphs = { done: 'success', failed: 'error', denied: 'blocked', waiting: 'shield' } as const;

/** One step an assistant took with a tool, folded to a quiet line with its state; one that waits on the user asks to be allowed. */
export function MessageToolCall(props: MessageToolCallProps) {
  const { label, status, approval, meta, children, hasAvatarSpace = false, defaultOpen = false, open, onOpenChange, className, 'data-testid': testId } = props;
  const local = useLocal(defaultOpen);
  const isWaiting = status === 'waiting';
  const canOpen = children !== undefined && !isWaiting;
  const expanded = isWaiting || (children !== undefined && (open ?? local.value));
  const toggle = () => {
    if (open === undefined) local.set(!expanded);
    onOpenChange?.(!expanded);
  };
  const name = liuliText('@liuli.toolCall.state', { label, status, hasMeta: meta === undefined ? 'no' : 'yes', meta: meta ?? '' });
  // Read once, as the line's name: the words drawn on it are hidden from assistive tech.
  const line = (
    <>
      {status === 'running'
        ? <SpinnerMark className={r.reasoningSpinner.base} />
        : <Glyph name={glyphs[status]} className={cx(r.toolMark.base, r.toolMark.status[status])} />}
      <text aria-hidden className={cx(r.toolLabel.base, isWaiting && r.toolLabel.waiting)}>{label}</text>
      {status === 'failed' && <text aria-hidden className={r.toolWord.failed}>{liuliText('@liuli.toolCall.failed')}</text>}
      {status === 'denied' && <text aria-hidden className={r.toolWord.denied}>{liuliText('@liuli.toolCall.denied')}</text>}
      {meta !== undefined && <text aria-hidden className={r.toolMeta.base}>{meta}</text>}
    </>
  );
  return (
    <view className={cx(r.tool.base, hasAvatarSpace && r.tool.afterAvatar, className)}>
      {canOpen
        ? (
          <button aria-label={name} aria-expanded={expanded} aria-busy={status === 'running' || undefined} onClick={toggle} data-testid={testId} {...dataOf(props)} className={cx(r.toolLine.base, r.toolLine.toggle)}>
            {line}
            <Glyph name="chevron-down" className={cx(r.reasoningChevron.base, expanded && r.reasoningChevron.open)} />
          </button>
        )
        : <view role="group" aria-label={name} aria-busy={status === 'running' || undefined} data-testid={testId} {...dataOf(props)} className={r.toolLine.base}>{line}</view>}
      {children !== undefined && (
        // Kept in the tree so the box can close around it; closed, it is clipped to nothing and hidden.
        <view aria-hidden={!expanded || undefined} className={cx(r.reasoningBox.base, !expanded && r.reasoningBox.closed)}>
          <view data-testid={testId && `${testId}-details`} className={r.toolDetails.base}>{children}</view>
        </view>
      )}
      {approval !== undefined && (
        <view className={r.toolAnswers.base}>
          <Button size="sm" variant="secondary" label={approval.denyLabel ?? liuliText('@liuli.toolCall.deny')} onClick={approval.onDeny} data-testid={testId && `${testId}-deny`} />
          <Button size="sm" variant={approval.destructive ? 'destructive' : 'primary'} label={approval.allowLabel ?? liuliText('@liuli.toolCall.allow')} onClick={approval.onAllow} data-testid={testId && `${testId}-allow`} />
        </view>
      )}
    </view>
  );
}

export interface MessageNoteProps {
  /** What happened, as the app words it: "Today", "Kai joined", "Switched to the fast model". */
  text: string;
  className?: string;
  'data-testid'?: string;
}

/** A line of the conversation's own between the messages: a day, someone joining, a change of model. */
export function MessageNote({ text, className, 'data-testid': testId, ...attributes }: MessageNoteProps) {
  return <text data-testid={testId} {...dataOf(attributes)} className={cx(r.note.base, className)}>{text}</text>;
}

export interface MessageTypingProps {
  /** Who is writing, read by a screen reader: "Kai is typing". Defaults to "Typing" in the page's language. */
  label?: string;
  /** Their Avatar, at the start, as on their bubbles. */
  avatar?: Child;
  /** Keeps the avatar's width empty. @default false */
  hasAvatarSpace?: boolean;
  className?: string;
  'data-testid'?: string;
}

/** The other side is writing: three dots in a bubble of theirs, until their message comes. */
export function MessageTyping({ label = liuliText('@liuli.message.typing'), avatar, hasAvatarSpace = false, className, 'data-testid': testId, ...attributes }: MessageTypingProps) {
  const hasAvatar = avatar !== undefined || hasAvatarSpace;
  return (
    <view role="status" aria-label={label} data-testid={testId} {...dataOf(attributes)} className={cx(r.line.base, r.line.side.start, className)}>
      {hasAvatar && <view className={r.avatar.base}>{avatar}</view>}
      <view aria-hidden className={cx(r.typing.base, r.bubble.side.start)}>
        {(['one', 'two', 'three'] as const).map(dot => <view key={dot} className={cx(r.typingDot.base, r.typingDot.phase[dot])} />)}
      </view>
    </view>
  );
}

export interface MessageDividerProps {
  /** Its words. Defaults to "New messages" in the page's language. */
  label?: string;
  className?: string;
  'data-testid'?: string;
}

/** Over the first message not yet read: a hairline with its words, in the accent. */
export function MessageDivider({ label = liuliText('@liuli.message.unread'), className, 'data-testid': testId, ...attributes }: MessageDividerProps) {
  return (
    <view data-testid={testId} {...dataOf(attributes)} className={cx(r.divider.base, className)}>
      <view aria-hidden className={r.dividerLine.base} />
      <text className={r.dividerLabel.base}>{label}</text>
      <view aria-hidden className={r.dividerLine.base} />
    </view>
  );
}

/** What the person thought of an answer. */
export type MessageFeedback = 'good' | 'bad' | null;

export interface MessageActionsProps {
  /** The answer's text: a copy button puts it on the clipboard. */
  copyText?: string;
  /** Writes the answer again. */
  onRetry?: () => void;
  /** What the person said of it; with `onFeedbackChange`, thumbs up and down, pressed again to take back. @default null */
  feedback?: MessageFeedback;
  onFeedbackChange?: (feedback: MessageFeedback) => void;
  /** The emoji people answered with, each with how many and whether the person is among them. @default [] */
  reactions?: readonly MessageReaction[];
  /** Makes each reaction a toggle of the person's own, and adds a button that offers `reactionChoices`. Runs with the emoji and whether the person now has it. */
  onReact?: (reaction: MessageReactionToggle) => void;
  /** The emoji the add button offers. @default ['👍', '❤️', '😂', '😮', '😢', '🙏'] */
  reactionChoices?: readonly string[];
  /** Keeps an avatar's width empty before it, so it lines up with the bubbles of a run. @default false */
  hasAvatarSpace?: boolean;
  className?: string;
  /** On the row; the buttons get `<testid>-copy`, `-retry`, `-good`, `-bad`, `-react`, each reaction `-reaction-<emoji>`. */
  'data-testid'?: string;
}

/** A reaction the person toggled: the emoji, and whether they now have it. */
export interface MessageReactionToggle { readonly emoji: string; readonly mine: boolean }

/** One emoji people answered a message with. */
export interface MessageReaction {
  emoji: string;
  /** How many reacted with it, the person included. */
  count: number;
  /** The person is among them: drawn pressed, and a press takes theirs back. @default false */
  mine?: boolean;
}

/** Quiet buttons under a message: its reactions, copy it, write it again, say whether it helped. */
export function MessageActions({
  copyText, onRetry, feedback = null, onFeedbackChange, reactions = [], onReact, reactionChoices = ['👍', '❤️', '😂', '😮', '😢', '🙏'], hasAvatarSpace = false, className, 'data-testid': testId, ...attributes
}: MessageActionsProps) {
  const isPicking = useLocal(false);
  const shown = reactions.filter(each => each.count > 0);
  const chips = shown.map(each => {
    const name = liuliText('@liuli.message.reaction', { emoji: each.emoji, count: each.count });
    const id = testId && `${testId}-reaction-${each.emoji}`;
    return onReact
      ? <ToggleButton key={each.emoji} label={`${each.emoji} ${each.count}`} size="sm" value={each.mine === true} onChange={isOn => onReact({ emoji: each.emoji, mine: isOn })} className={r.reaction.base} data-testid={id} />
      : <text key={each.emoji} aria-label={name} className={cx(r.reaction.base, r.reaction.still)} data-testid={id}>{`${each.emoji} ${each.count}`}</text>;
  });
  // Choosing one the person already has leaves it as it is.
  const choose = (emoji: string) => {
    isPicking.set(false);
    if (!shown.some(each => each.emoji === emoji && each.mine)) onReact?.({ emoji, mine: true });
  };
  const add = onReact && (
    <Popover
      label={liuliText('@liuli.message.reactions')}
      open={isPicking.value}
      onOpenChange={isPicking.set}
      content={(
        <view className={r.choices.base}>
          {reactionChoices.map(emoji => (
            <button key={emoji} aria-label={emoji} onClick={() => choose(emoji)} className={r.choice.base} data-testid={testId && `${testId}-choose-${emoji}`}>
              <text className={r.choice.emoji}>{emoji}</text>
            </button>
          ))}
        </view>
      )}
    >
      <IconButton label={liuliText('@liuli.message.addReaction')} icon="add-reaction" variant="ghost" size="sm" data-testid={testId && `${testId}-react`} />
    </Popover>
  );
  const thumb = (kind: 'good' | 'bad') => onFeedbackChange !== undefined && (
    <ToggleButton
      label={liuliText(kind === 'good' ? '@liuli.message.good' : '@liuli.message.bad')}
      icon="like"
      labelHidden
      variant="ghost"
      size="sm"
      value={feedback === kind}
      onChange={isPressed => onFeedbackChange(isPressed ? kind : null)}
      className={kind === 'bad' ? r.actionsBad.base : undefined}
      data-testid={testId && `${testId}-${kind}`}
    />
  );
  return (
    <view data-testid={testId} {...dataOf(attributes)} className={cx(r.actions.base, hasAvatarSpace && r.actions.afterAvatar, className)}>
      {chips.length > 0 && <view role={onReact ? undefined : 'list'} className={r.reactions.base}>{onReact ? chips : chips.map((chip, at) => <view key={shown[at].emoji} role="listitem">{chip}</view>)}</view>}
      {add}
      {copyText !== undefined && <CopyButton text={copyText} data-testid={testId && `${testId}-copy`} />}
      {onRetry !== undefined && <IconButton label={liuliText('@liuli.tryAgain')} icon="refresh" variant="ghost" size="sm" onClick={onRetry} data-testid={testId && `${testId}-retry`} />}
      {thumb('good')}
      {thumb('bad')}
    </view>
  );
}
