import { List, format, t, useLocal } from '@lingxia/view';
import { Avatar } from '@liulidesign/core/Avatar';
import { Composer, type ComposerMessage } from '@liulidesign/core/Composer';
import { EmptyState } from '@liulidesign/core/EmptyState';
import { JumpToLatest, useFollowLatest } from '@liulidesign/core/JumpToLatest';
import { MessageBubble, MessageTyping } from '@liulidesign/core/MessageBubble';
import { StatusDot } from '@liulidesign/core/StatusDot';
import type { View } from './$types';

type Message = View['data']['messages'][number];

export function render({ data, actions }: View) {
  const draft = useLocal('');
  const list = data.messages;
  // The List keeps the newest message in view as each arrives, unless the reader has scrolled up;
  // the hook counts what arrived meanwhile. Another conversation is another list: key it by its thread.
  const scroll = useFollowLatest(list, message => message.id);
  const sameWriter = (a: Message | undefined, b: Message) => a !== undefined && a.mine === b.mine;
  // A long paste is held beside the draft, not in it: it goes first, then what was typed.
  const send = (message: ComposerMessage) => {
    actions.send({ text: [...message.pasted, message.text].filter(Boolean).join('\n\n') });
    draft.set('');
  };

  return (
    <page title={t('__KEY__.title', { name: data.contact })}>
      <view className="flex-row items-center gap-3 px-4 py-3 border-b border-line bg-surface">
        <Avatar name={data.contact} size="sm" decorative />
        <view className="grow basis-0 min-w-0 gap-0.5">
          <text role="heading" aria-level={1} className="text-body font-medium text-text">{data.contact}</text>
          <StatusDot label={t('__KEY__.online')} tone="success" size="sm" />
        </view>
      </view>
      <view className="grow basis-0 min-h-0">
        {list.length === 0 ? (
          <EmptyState title={t('__KEY__.empty')} description={t('__KEY__.emptyHelp', { name: data.contact })} className="grow" />
        ) : (
          <List
            {...scroll.list}
            aria-label={t('__KEY__.messages', { name: data.contact })}
            renderItem={(message, index) => {
              // A bubble joins the one beside it when the same person wrote both.
              const startsRun = !sameWriter(list[index - 1], message);
              const endsRun = !sameWriter(list[index + 1], message);
              return (
                <MessageBubble
                  side={message.mine ? 'end' : 'start'}
                  text={message.text}
                  avatar={!message.mine && endsRun ? <Avatar name={data.contact} size="sm" decorative /> : undefined}
                  hasAvatarSpace={!message.mine}
                  joinedBefore={!startsRun}
                  joinedAfter={!endsRun}
                  meta={endsRun ? format.date(message.at, 'time') : undefined}
                  className={endsRun ? 'pb-2' : 'pb-0.5'}
                  data-testid={`__PAGE__-message-${message.id}`}
                />
              );
            }}
            className="grow basis-0 min-h-0 px-3 pt-3 overscroll-contain"
          />
        )}
        {data.typing ? <MessageTyping label={t('__KEY__.typing', { name: data.contact })} className="px-3 pb-2" data-testid="__PAGE__-typing" /> : null}
        <JumpToLatest scroll={scroll} data-testid="__PAGE__-latest" />
      </view>
      <view className="px-3 py-2 border-t border-line bg-surface">
        <Composer
          bind={draft}
          label={t('__KEY__.composer', { name: data.contact })}
          placeholder={t('__KEY__.placeholder')}
          sendLabel={t('__KEY__.send')}
          onSubmit={send}
          data-testid="__PAGE__-composer"
        />
      </view>
    </page>
  );
}
