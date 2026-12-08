// Generated from the doc file by scripts/generate.mjs; do not edit.
import { Exchange, States, Tokens, Links, Reasoning, Conversation, Reactions, ToolCalls } from '../../core/src/MessageBubble/MessageBubble.examples';
import { t } from '@lingxia/view';
import { Lead, PageSection, Stage } from '../components/Layout';
import { doc } from '../components/docText';

export function Content() {
  return (
    <>
      <Lead text={doc("MessageBubble.lead", "Use a message bubble for each message of a conversation.")}>
        <Exchange />
      </Lead>
      <PageSection title={t('section.variants')}>
        <Stage caption={doc("MessageBubble.examples.States", "On its way, sent, and not sent with a way to try again")}>
          <States />
        </Stage>
        <Stage caption={doc("MessageBubble.examples.Tokens", "Mentions, topics and commands in the text; a mention opens")}>
          <Tokens />
        </Stage>
        <Stage caption={doc("MessageBubble.examples.Links", "Web and e-mail addresses in the text, as links the app opens")}>
          <Links />
        </Stage>
        <Stage caption={doc("MessageBubble.examples.Reasoning", "MessageReasoning: how an assistant got to its answer, one line until opened; a spinner while it is still thinking")}>
          <Reasoning />
        </Stage>
        <Stage caption={doc("MessageBubble.examples.Conversation", "MessageNote, MessageDivider, MessageActions and MessageTyping in a conversation")}>
          <Conversation />
        </Stage>
        <Stage caption={doc("MessageBubble.examples.Reactions", "Reactions in MessageActions: each a count to press, and a row of emoji to add one")}>
          <Reactions />
        </Stage>
        <Stage caption={doc("MessageBubble.examples.ToolCalls", "MessageToolCall: each step with a tool on one line, its details behind it; a step that waits asks to be allowed")}>
          <ToolCalls />
        </Stage>
      </PageSection>
    </>
  );
}
