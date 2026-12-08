import { useLocal } from '@lingxia/view';
import { Avatar } from '../Avatar/Avatar';
import { Button } from '../Button/Button';
import { CodeBlock } from '../Code/Code';
import { MessageActions, MessageBubble, MessageDivider, MessageNote, MessageReasoning, MessageToolCall, MessageTyping, type MessageFeedback, type MessageReaction } from './MessageBubble';

/** An assistant's answer with how it got there folded above it; the second is still thinking. */
export function Reasoning() {
  return (
    <view className="gap-1">
      <MessageReasoning
        label="Thought for 8 seconds"
        text="The trip is Saturday and the forecast shows rain after four. The ferry at 14:10 gets in before that; the 16:40 does not. So the earlier ferry, and the tent can wait in the car."
        isDefaultOpen
        hasAvatarSpace
        data-testid="reasoning"
      />
      <MessageBubble avatar={<Avatar name="Assistant" initials="A" size="sm" isDecorative />} author="Assistant" text="Take the 14:10 ferry: it lands before the rain." />
      <view className="h-2" />
      <MessageReasoning label="Thinking" text="Checking the return times for Sunday" isStreaming hasAvatarSpace data-testid="thinking" />
    </view>
  );
}

/** A short exchange: theirs at the start with a name and a face, mine at the end; a run shares its inner corners. */
export function Exchange() {
  return (
    <view className="gap-1">
      <MessageBubble author="Kai Chen" avatar={<Avatar name="Kai Chen" size="sm" isDecorative />} text="Are we still on for the coast on Saturday?" isJoinedAfter data-testid="theirs" />
      <MessageBubble hasAvatarSpace text="I can drive if you bring the tent." isJoinedBefore meta="09:41" />
      <view className="h-2" />
      <MessageBubble side="end" text="Yes! Leaving at eight." isJoinedAfter data-testid="mine" />
      <MessageBubble side="end" text="The directions are at https://example.com/maps/place/a-very-long-address-that-does-not-fit-on-one-line" isJoinedBefore meta="09:42" data-testid="long" />
    </view>
  );
}

/** Reactions under a message: press one to add or take back yours, or add another from the row of emoji. */
export function Reactions() {
  const reactions = useLocal<readonly MessageReaction[]>([{ emoji: '👍', count: 2 }, { emoji: '🎉', count: 1, isMine: true }]);
  const react = ({ emoji, isMine }: { emoji: string; isMine: boolean }) => {
    const found = reactions.value.find(each => each.emoji === emoji);
    const next = found
      ? reactions.value.map(each => (each.emoji === emoji ? { ...each, count: each.count + (isMine ? 1 : -1), isMine } : each))
      : [...reactions.value, { emoji, count: 1, isMine: true }];
    reactions.set(next.filter(each => each.count > 0));
  };
  return (
    <view className="gap-1">
      <MessageBubble author="Kai Chen" avatar={<Avatar name="Kai Chen" size="sm" isDecorative />} text="Booked the campsite for Saturday!" meta="09:40" />
      <MessageActions hasAvatarSpace reactions={reactions.value} onReact={react} data-testid="trip" />
    </view>
  );
}

/** The conversation's own lines: the day, where unread starts, an answer to copy, redo or rate, and the other side writing. */
export function Conversation() {
  const feedback = useLocal<MessageFeedback>(null);
  const retried = useLocal(0);
  const answer = 'Low tide on Saturday is at 11:40, so the causeway is open from about 10 until 13.';
  return (
    <view className="gap-1">
      <MessageNote text="Today" data-testid="day" />
      <MessageBubble side="end" text="When can we cross to the island?" meta="09:40" />
      <MessageDivider data-testid="unread" />
      <MessageBubble text={retried.value === 0 ? answer : `${answer} (written again)`} />
      <MessageActions copyText={answer} onRetry={() => retried.set(retried.value + 1)} feedback={feedback.value} onFeedbackChange={next => feedback.set(next)} data-testid="answer" />
      <MessageTyping label="Kai is typing" avatar={<Avatar name="Kai Chen" size="sm" isDecorative />} data-testid="typing" />
    </view>
  );
}

/** Mentions, topics and commands drawn in the text; a person's name opens them. */
export function Tokens() {
  const opened = useLocal('');
  const tokens = [{ char: '@', onClick: (word: string) => opened.set(`Opened ${word}`) }, { char: '#' }, { char: '/' }];
  return (
    <view className="gap-1">
      <MessageBubble author="Kai Chen" text="@Ana.Lima can you add the ferry times to #weekend-trip? Then try /summarize (or ask @sam_ortiz)." tokens={tokens} data-testid="mention" />
      <MessageBubble side="end" text="On it, @Kai. Email me at ana@example.com." tokens={tokens} data-testid="reply" />
      {opened.value !== '' && <text role="status" className="text-footnote text-muted">{opened.value}</text>}
    </view>
  );
}

/** Web and e-mail addresses in a message are links the app opens; a mention beside them stays a token. */
export function Links() {
  const opened = useLocal('');
  return (
    <view className="gap-1">
      <MessageBubble
        author="Kai Chen"
        text="@Ana the ferry times are at www.ferries.example/summer, or mail desk@ferries.example."
        tokens={[{ char: '@' }]}
        onLinkClick={href => opened.set(`Opened ${href}`)}
        data-testid="links"
      />
      <MessageBubble side="end" text="Got it: https://ferries.example/summer?day=sat" onLinkClick={href => opened.set(`Opened ${href}`)} data-testid="links-reply" />
      {opened.value !== '' && <text role="status" className="text-footnote text-muted">{opened.value}</text>}
    </view>
  );
}

/** How a message of mine stands: on its way, sent, and not sent, with a way to try again. */
export function States() {
  const tries = useLocal(0);
  return (
    <view className="gap-3">
      <MessageBubble side="end" text="On my way." status="sending" meta="Sending" data-testid="sending" />
      <MessageBubble side="end" text="Parked by the gate." status="sent" meta="Sent · 10:02" />
      <MessageBubble
        side="end"
        text="Can you see the car?"
        status="failed"
        meta={tries.value === 0 ? 'Not sent' : `Not sent, tried ${tries.value + 1} times`}
        action={<Button label="Try again" variant="link" size="sm" onClick={() => tries.set(tries.value + 1)} data-testid="retry" />}
        data-testid="failed"
      />
    </view>
  );
}

/** The home tile. */
export function Specimen() {
  return (
    <view className="w-36 gap-1">
      <MessageBubble text="Saturday?" />
      <MessageBubble side="end" text="Yes!" />
    </view>
  );
}

/** An assistant's steps with tools: done, failed and running fold to a line; one that deletes files waits to be allowed, then is done or denied. */
export function ToolCalls() {
  const answer = useLocal<'waiting' | 'allowed' | 'denied'>('waiting');
  return (
    <view className="gap-0.5">
      <MessageToolCall label="Searched the notes for 'packing list'" status="done" meta="3 results" hasAvatarSpace data-testid="searched">
        <text>Packing list (Saturday), Tent checklist, Ferry times</text>
      </MessageToolCall>
      <MessageToolCall label="npm test" status="failed" meta="4.2 s" isDefaultOpen hasAvatarSpace data-testid="tests">
        <CodeBlock label="Test output" code={'FAIL  src/trip.test.ts\n  ferry › lands before the rain\n    expected 14:10, got 16:40'} />
      </MessageToolCall>
      <MessageToolCall label="Reading the forecast for Saturday" status="running" hasAvatarSpace data-testid="forecast" />
      {answer.value === 'waiting'
        ? (
          <MessageToolCall
            label="Delete 3 old drafts in Notes"
            status="waiting"
            approval={{ allowLabel: 'Delete 3 drafts', isDestructive: true, onAllow: () => answer.set('allowed'), onDeny: () => answer.set('denied') }}
            hasAvatarSpace
            data-testid="delete"
          >
            <text>{'Trip ideas (old)\nTent checklist (copy)\nUntitled note'}</text>
          </MessageToolCall>
        )
        : <MessageToolCall label="Delete 3 old drafts in Notes" status={answer.value === 'allowed' ? 'done' : 'denied'} hasAvatarSpace data-testid="delete" />}
    </view>
  );
}
