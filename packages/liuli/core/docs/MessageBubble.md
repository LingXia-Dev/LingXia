<!-- Generated from the doc file by scripts/generate.mjs; do not edit. -->

# MessageBubble

One message of a conversation. Status: preview.

```ts
import { MessageBubble, MessageReasoning, MessageToolCall, MessageNote, MessageTyping, MessageDivider, MessageActions } from '@liulidesign/core/MessageBubble';
```

MessageBubble draws one message: the user's own at the end edge in the accent's soft step, anyone else's at the start on a quiet tint, with a name and a face over the first of a run. Under it goes a line the app writes, the time or how the message stands, and for one that failed a way to send it again. A conversation is the View's list of these with a Composer under it; the Conversation pattern shows them together. MessageReasoning folds how an assistant got to its answer into one line above the message, and MessageToolCall each step it took with a tool: a line with where the run stands, its details behind it, and Allow and Deny while the step waits on the user.

## Examples

### A short exchange

```tsx
import { Avatar } from '@liulidesign/core/Avatar';
import { MessageBubble } from '@liulidesign/core/MessageBubble';

/** A short exchange: theirs at the start with a name and a face, mine at the end; a run shares its inner corners. */
export function Exchange() {
  return (
    <view className="gap-1">
      <MessageBubble author="Kai Chen" avatar={<Avatar name="Kai Chen" size="sm" decorative />} text="Are we still on for the coast on Saturday?" joinedAfter data-testid="theirs" />
      <MessageBubble hasAvatarSpace text="I can drive if you bring the tent." joinedBefore meta="09:41" />
      <view className="h-2" />
      <MessageBubble side="end" text="Yes! Leaving at eight." joinedAfter data-testid="mine" />
      <MessageBubble side="end" text="The directions are at https://example.com/maps/place/a-very-long-address-that-does-not-fit-on-one-line" joinedBefore meta="09:42" data-testid="long" />
    </view>
  );
}
```

### Mentions, topics and commands

```tsx
import { useLocal } from '@lingxia/view';
import { MessageBubble } from '@liulidesign/core/MessageBubble';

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
```

### Web and e-mail addresses as links

```tsx
import { useLocal } from '@lingxia/view';
import { MessageBubble } from '@liulidesign/core/MessageBubble';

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
```

### Sending, sent and not sent

```tsx
import { useLocal } from '@lingxia/view';
import { Button } from '@liulidesign/core/Button';
import { MessageBubble } from '@liulidesign/core/MessageBubble';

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
```

### An assistant's reasoning, folded above its answer

```tsx
import { Avatar } from '@liulidesign/core/Avatar';
import { MessageBubble, MessageReasoning } from '@liulidesign/core/MessageBubble';

/** An assistant's answer with how it got there folded above it; the second is still thinking. */
export function Reasoning() {
  return (
    <view className="gap-1">
      <MessageReasoning
        label="Thought for 8 seconds"
        text="The trip is Saturday and the forecast shows rain after four. The ferry at 14:10 gets in before that; the 16:40 does not. So the earlier ferry, and the tent can wait in the car."
        defaultOpen
        hasAvatarSpace
        data-testid="reasoning"
      />
      <MessageBubble avatar={<Avatar name="Assistant" initials="A" size="sm" decorative />} author="Assistant" text="Take the 14:10 ferry: it lands before the rain." />
      <view className="h-2" />
      <MessageReasoning label="Thinking" text="Checking the return times for Sunday" streaming hasAvatarSpace data-testid="thinking" />
    </view>
  );
}
```

### An assistant's tool steps: done, failed, running, and one waiting to be allowed

```tsx
import { useLocal } from '@lingxia/view';
import { CodeBlock } from '@liulidesign/core/Code';
import { MessageToolCall } from '@liulidesign/core/MessageBubble';

/** An assistant's steps with tools: done, failed and running fold to a line; one that deletes files waits to be allowed, then is done or denied. */
export function ToolCalls() {
  const answer = useLocal<'waiting' | 'allowed' | 'denied'>('waiting');
  return (
    <view className="gap-0.5">
      <MessageToolCall label="Searched the notes for 'packing list'" status="done" meta="3 results" hasAvatarSpace data-testid="searched">
        <text>Packing list (Saturday), Tent checklist, Ferry times</text>
      </MessageToolCall>
      <MessageToolCall label="npm test" status="failed" meta="4.2 s" defaultOpen hasAvatarSpace data-testid="tests">
        <CodeBlock label="Test output" code={'FAIL  src/trip.test.ts\n  ferry › lands before the rain\n    expected 14:10, got 16:40'} />
      </MessageToolCall>
      <MessageToolCall label="Reading the forecast for Saturday" status="running" hasAvatarSpace data-testid="forecast" />
      {answer.value === 'waiting'
        ? (
          <MessageToolCall
            label="Delete 3 old drafts in Notes"
            status="waiting"
            approval={{ allowLabel: 'Delete 3 drafts', destructive: true, onAllow: () => answer.set('allowed'), onDeny: () => answer.set('denied') }}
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
```

### A day, new messages, an answer to rate, and the other side typing

```tsx
import { useLocal } from '@lingxia/view';
import { Avatar } from '@liulidesign/core/Avatar';
import { MessageActions, MessageBubble, MessageDivider, MessageNote, MessageTyping, type MessageFeedback } from '@liulidesign/core/MessageBubble';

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
      <MessageTyping label="Kai is typing" avatar={<Avatar name="Kai Chen" size="sm" decorative />} data-testid="typing" />
    </view>
  );
}
```

### Emoji reactions under a message

```tsx
import { useLocal } from '@lingxia/view';
import { Avatar } from '@liulidesign/core/Avatar';
import { MessageActions, MessageBubble, type MessageReaction } from '@liulidesign/core/MessageBubble';

/** Reactions under a message: press one to add or take back yours, or add another from the row of emoji. */
export function Reactions() {
  const reactions = useLocal<readonly MessageReaction[]>([{ emoji: '👍', count: 2 }, { emoji: '🎉', count: 1, mine: true }]);
  const react = ({ emoji, mine }: { emoji: string; mine: boolean }) => {
    const found = reactions.value.find(each => each.emoji === emoji);
    const next = found
      ? reactions.value.map(each => (each.emoji === emoji ? { ...each, count: each.count + (mine ? 1 : -1), mine } : each))
      : [...reactions.value, { emoji, count: 1, mine: true }];
    reactions.set(next.filter(each => each.count > 0));
  };
  return (
    <view className="gap-1">
      <MessageBubble author="Kai Chen" avatar={<Avatar name="Kai Chen" size="sm" decorative />} text="Booked the campsite for Saturday!" meta="09:40" />
      <MessageActions hasAvatarSpace reactions={reactions.value} onReact={react} data-testid="trip" />
    </view>
  );
}
```

## Props

| Prop | Type | Default | Description |
| --- | --- | --- | --- |
| `text` | `string` |  | The message. Long words and addresses break to fit. |
| `children` | `Child` |  | In place of `text`: a Markdown, a Thumbnail, a file row. |
| `tokens` | `readonly MessageToken[]` | `[]` | Words in `text` drawn as tokens, by the character that starts them: `[{ char: '@', onClick: openProfile }, { char: '#' }]`. |
| `onLinkClick` | `((href: string) => void)` |  | Makes web and e-mail addresses in `text` links, opened with their address (`https://…`, `mailto:…`); check it is one to open. Without it they are text. |
| `streaming` | `boolean` | `false` | Still being written: `text` fills its lines as the words come, and divides them well once it is done. A Markdown in `children` takes its own. |
| `side` | `MessageSide` | `'start'` |  |
| `author` | `string` |  | Who wrote it, shown over the first bubble of their run. |
| `avatar` | `Child` |  | Their Avatar, at the bubble\'s start. For the other bubbles of a run pass `hasAvatarSpace` to keep the edge. |
| `hasAvatarSpace` | `boolean` | `false` | Keeps the avatar\'s width empty. |
| `meta` | `string` |  | A line under the bubble, as the app writes it: the time, "Sending", "Not sent". |
| `status` | `MessageStatus` |  | `failed` adds an error mark to `meta`; say what failed in `meta`. |
| `action` | `Child` |  | Beside `meta`, for a failed message: a Button that sends it again. |
| `joinedBefore` | `boolean` | `false` | Whether the same person\'s bubble comes right before this one: tightens the corner toward it. |
| `joinedAfter` | `boolean` | `false` | Whether the same person\'s bubble comes right after. |
| `className` | `string` |  |  |
| `data-testid` | `string` |  |  |

## MessageReasoning props

| Prop | Type | Default | Description |
| --- | --- | --- | --- |
| `label` (required) | `string` |  | The one line that is always shown, and the toggle's name: "Thought for 8 seconds". |
| `text` (required) | `string` |  | The reasoning itself, shown while open. |
| `streaming` | `boolean` | `false` | Still being written: a spinner sits before the label and the toggle reports busy. |
| `hasAvatarSpace` | `boolean` | `false` | Keeps an avatar's width empty before it, so it lines up with the bubbles of a run. |
| `defaultOpen` | `boolean` | `false` | Open on first render, uncontrolled. |
| `open` | `boolean` |  | Controlled open state; pass `onOpenChange` with it. Unset, it opens and closes on its own. |
| `onOpenChange` | `((open: boolean) => void)` |  |  |
| `className` | `string` |  |  |
| `data-testid` | `string` |  | On the toggle; the text gets `<testid>-text`. |

## MessageToolCall props

| Prop | Type | Default | Description |
| --- | --- | --- | --- |
| `status` (required) | `MessageToolCallStatus` |  |  |
| `approval` | `MessageToolCallApproval` |  | The two answers, shown under the line with the details open while it waits. |
| `label` (required) | `string` |  | What the tool does or did, in one line: "Searched the web for tide times", "npm test". |
| `meta` | `string` |  | A short fact after the label: "2.4 s", "3 results". |
| `children` | `Child` |  | The details, shown while open: its arguments and what it returned, as a CodeBlock, a Markdown or text. Without them the line does not open. |
| `hasAvatarSpace` | `boolean` | `false` | Keeps an avatar's width empty before it, so it lines up with the bubbles of a run. |
| `defaultOpen` | `boolean` | `false` | Open on first render, uncontrolled. |
| `open` | `boolean` |  | Controlled open state; pass `onOpenChange` with it. Unset, it opens and closes on its own. |
| `onOpenChange` | `((open: boolean) => void)` |  |  |
| `className` | `string` |  |  |
| `data-testid` | `string` |  | On the line; the details get `<testid>-details`, the answers `<testid>-allow` and `<testid>-deny`. |

## MessageNote props

| Prop | Type | Default | Description |
| --- | --- | --- | --- |
| `text` (required) | `string` |  | What happened, as the app words it: "Today", "Kai joined", "Switched to the fast model". |
| `className` | `string` |  |  |
| `data-testid` | `string` |  |  |

## MessageTyping props

| Prop | Type | Default | Description |
| --- | --- | --- | --- |
| `label` | `string` |  | Who is writing, read by a screen reader: "Kai is typing". Defaults to "Typing" in the page's language. |
| `avatar` | `Child` |  | Their Avatar, at the start, as on their bubbles. |
| `hasAvatarSpace` | `boolean` | `false` | Keeps the avatar's width empty. |
| `className` | `string` |  |  |
| `data-testid` | `string` |  |  |

## MessageDivider props

| Prop | Type | Default | Description |
| --- | --- | --- | --- |
| `label` | `string` |  | Its words. Defaults to "New messages" in the page's language. |
| `className` | `string` |  |  |
| `data-testid` | `string` |  |  |

## MessageActions props

| Prop | Type | Default | Description |
| --- | --- | --- | --- |
| `copyText` | `string` |  | The answer's text: a copy button puts it on the clipboard. |
| `onRetry` | `(() => void)` |  | Writes the answer again. |
| `feedback` | `MessageFeedback` | `null` | What the person said of it; with `onFeedbackChange`, thumbs up and down, pressed again to take back. |
| `onFeedbackChange` | `((feedback: MessageFeedback) => void)` |  |  |
| `reactions` | `readonly MessageReaction[]` | `[]` | The emoji people answered with, each with how many and whether the person is among them. |
| `onReact` | `((reaction: MessageReactionToggle) => void)` |  | Makes each reaction a toggle of the person's own, and adds a button that offers `reactionChoices`. Runs with the emoji and whether the person now has it. |
| `reactionChoices` | `readonly string[]` | `['👍', '❤️', '😂', '😮', '😢', '🙏']` | The emoji the add button offers. |
| `hasAvatarSpace` | `boolean` | `false` | Keeps an avatar's width empty before it, so it lines up with the bubbles of a run. |
| `className` | `string` |  |  |
| `data-testid` | `string` |  | On the row; the buttons get `<testid>-copy`, `-retry`, `-good`, `-bad`, `-react`, each reaction `-reaction-<emoji>`. |

## Anatomy

| Part | Element | Required | Description |
| --- | --- | --- | --- |
| root | `<view>` | yes | The row: it puts the bubble at its side. |
| line | `<view>` | yes | The avatar and the bubble, the avatar level with the bubble's last line. |
| avatar | `<view>` | no | The writer's Avatar, or its width kept empty down a run. |
| author | `<text>` | no | Who wrote it, over the first bubble of a run. |
| bubble | `<view>` | yes | The message: up to four fifths of the row, 520 px at most. |
| meta | `<view>` | no | The line under the bubble: time, state, and the retry action. |
| reasoningToggle | `<button>` | no | MessageReasoning's one line: a button named by `label`, with a spinner while `streaming`. |
| reasoningText | `<text>` | no | The reasoning, behind a rule at the start; it can be selected. |
| toolLine | `<button>` | no | MessageToolCall's line: the mark for where it stands, the label, "Failed" or "Denied" in words, the meta; a button when it has details. |
| toolDetails | `<view>` | no | Its details, behind the same rule as the reasoning; open while the step waits. |
| toolAnswers | `<view>` | no | Deny, then Allow, while it waits. |
| note | `<text>` | no | MessageNote: a quiet caption centered between the messages. |
| typing | `<view>` | no | MessageTyping: their bubble with three dots that rise in turn, still where motion is reduced; read as a status. |
| divider | `<view>` | no | MessageDivider: "New messages" between two accent hairlines. |
| actions | `<view>` | no | MessageActions: reactions, copy, try again, and thumbs up and down that toggle. |
| reaction | `<ToggleButton>` | no | A reaction: its emoji and count, a toggle of the person's own with `onReact`, read as "👍 2 reactions" without. |
| choices | `<view>` | no | With `onReact`: the emoji the add button offers, in a popover. |

## What an app may override

- `className`: classes merged after the component's own, so they win.
- `className` on MessageReasoning: classes merged after the component's own, so they win.
- `className` on MessageToolCall: classes merged after the component's own, so they win.
- `className` on MessageNote: classes merged after the component's own, so they win.
- `className` on MessageTyping: classes merged after the component's own, so they win.
- `className` on MessageDivider: classes merged after the component's own, so they win.
- `className` on MessageActions: classes merged after the component's own, so they win.
- Scale tokens it reads, set in the app's stylesheet under `@theme`: `--text-caption`, `--text-footnote`, `--text-body`, `--text-title`, `--radius-control`, `--radius-container`, `--radius-checkbox`, `--animate-typing-1`, `--animate-typing-2`, `--animate-typing-3`.
- Color roles it paints with, set by the theme: `accent`, `accent-soft`, `danger`, `focus`, `line`, `on-accent-soft`, `surface-sunken`, `text`, `text-muted`.

## Accessibility

- Pattern: none.
- Name: none; its content is read.
- Description: none.
- States: expanded (from MessageReasoning: open, or defaultOpen and the presses since); busy (from MessageReasoning: streaming; MessageToolCall: status running); expanded (from MessageToolCall with details: open, or defaultOpen and the presses since).
- Enter or Space: Opens and closes a MessageReasoning, or a MessageToolCall that has details.
- Press target: .
- It is read in order: the name, the message, then the line under it. Put the list in the View's list so a screen reader steps message by message.
- A failed message says so in words and with an error mark under the bubble, not with color alone.
- The side tells whose it is to the eye; say it in `author` for the ear, or name the list by who is speaking.
- A tool step is named by its label and where it stands ("npm test, failed"), so the mark is never the only sign.

| Contrast | Pair | Minimum | Light | Dark |
| --- | --- | --- | --- | --- |
| my message | `on-accent-soft` on `accent-soft` | 4.5:1 | 8.54:1 | 9.49:1 |
| their message | `text` on `text/6` over `canvas` | 4.5:1 | 13.54:1 | 13.46:1 |
| meta | `text-muted` on `canvas` | 4.5:1 | 5.50:1 | 7.33:1 |
| reasoning, its line and its text | `text-muted` on `canvas` | 4.5:1 | 5.50:1 | 7.33:1 |
| failure words | `danger` on `canvas` | 4.5:1 | 4.87:1 | 5.98:1 |
| a waiting tool step's mark | `accent` on `canvas` | 3:1 | 5.25:1 | 6.83:1 |
| a waiting tool step's label | `text` on `canvas` | 4.5:1 | 15.19:1 | 15.31:1 |

Ratios are computed from @lingxia/view/theme and rounded down.

## Guidance

- Do: Write `meta` in full: "Not sent", "Sending", a time.
- Do: Join the bubbles of one person's run and name the run once.
- Do: Label a tool step by what it does, in the user's words: "Searched the web for tide times", not the tool's name.
- Do: Name what allowing does when it cannot be undone: `allowLabel` "Delete 3 files" with `destructive`.
- Do: Set `streaming` while the message is still being written, so no word already read moves to another line; a Markdown in it takes its own.
- Don't: Color bubbles per person; side and name tell them apart.
- Don't: Put a whole form in a bubble; a bubble holds a message, a picture or a file.

## Limits

- No threads or read receipts.

Related: Composer, Avatar, Markdown.
