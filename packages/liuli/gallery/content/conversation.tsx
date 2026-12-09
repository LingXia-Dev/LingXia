import { List, t, useEnv, useLocal, type MessageKey } from '@lingxia/view';
import { Avatar } from '@liulidesign/core/Avatar';
import { Composer } from '@liulidesign/core/Composer';
import { JumpToLatest, useFollowLatest } from '@liulidesign/core/JumpToLatest';
import { Divider } from '@liulidesign/core/Divider';
import { IconButton } from '@liulidesign/core/IconButton';
import { MessageBubble } from '@liulidesign/core/MessageBubble';
import { StatusDot } from '@liulidesign/core/StatusDot';

// The sample's words are keys, so they follow a language switch; what the reader sends is kept as typed.
type Entry =
  | { id: string; kind: 'day'; label: MessageKey }
  | { id: string; kind: 'message'; mine: boolean; text: string | { key: MessageKey }; time: string; failed?: boolean };

const earlier: Entry[] = [
  { id: 'd1', kind: 'day', label: 'content.conversation.yesterday' },
  { id: 'm1', kind: 'message', mine: false, text: { key: 'content.conversation.coastOnSaturday' }, time: '18:02' },
  { id: 'm2', kind: 'message', mine: false, text: { key: 'content.conversation.bringTheTent' }, time: '18:02' },
  { id: 'm3', kind: 'message', mine: true, text: { key: 'content.conversation.tentPacked' }, time: '18:10' },
  { id: 'm4', kind: 'message', mine: true, text: { key: 'content.conversation.leavingAtEight' }, time: '18:10' },
  { id: 'd2', kind: 'day', label: 'content.conversation.today' },
  { id: 'm5', kind: 'message', mine: false, text: { key: 'content.conversation.eightWorks' }, time: '08:41' },
  { id: 'm6', kind: 'message', mine: true, text: { key: 'content.conversation.roadPastPier' }, time: '08:44' },
  { id: 'm7', kind: 'message', mine: false, text: { key: 'content.conversation.openedOnMonday' }, time: '08:45' },
  { id: 'm8', kind: 'message', mine: true, text: { key: 'content.conversation.seeTheCar' }, time: '08:59', failed: true },
];

export function Content() {
  const entries = useLocal<readonly Entry[]>(earlier);
  const draft = useLocal('');
  const last = useLocal<MessageKey | ''>('');
  const list = entries.value;
  const scroll = useFollowLatest(list, entry => entry.id);
  // On a phone the page gives it its height, less the keyboard; beside the gallery's sidebar it sits in a scroll and brings its own.
  const isWide = useEnv().sizeClass === 'regular';
  // A bubble joins the one beside it when the same person wrote both.
  const sameWriter = (a: Entry | undefined, b: Entry) => a !== undefined && a.kind === 'message' && b.kind === 'message' && a.mine === b.mine;
  const send = ({ text }: { text: string }) => {
    entries.set([...list, { id: `m${list.length + 1}`, kind: 'message', mine: true, text, time: '09:00' }]);
    draft.set('');
  };
  const retry = (id: string) => entries.set(list.map(entry => (entry.id === id && entry.kind === 'message' ? { ...entry, failed: false, time: '09:00' } : entry)));
  return (
    <view className={isWide ? 'h-[640px] gap-4' : 'grow basis-0 min-h-0 gap-4'}>
      {/* Beside the sidebar the workspace already shows the page's title. */}
      {!isWide && <text role="heading" aria-level={1} className="text-title font-semibold tracking-tight text-text">{t('guide.conversation.title')}</text>}
      <view className="grow basis-0 min-h-0 overflow-hidden rounded-container border border-line bg-canvas">
        <view className="flex-row items-center gap-3 px-4 py-3 border-b border-line bg-surface">
          <Avatar name="Kai Chen" size="sm" decorative />
          <view className="grow basis-0 min-w-0 gap-0.5">
            <text translate="no" className="text-body font-medium text-text">Kai Chen</text>
            <StatusDot label={t('content.conversation.online')} tone="success" size="sm" />
          </view>
          <IconButton label={t('content.conversation.details')} icon="info" size="sm" onClick={() => last.set('content.conversation.openedDetails')} />
        </view>
        <view className="grow basis-0 min-h-0">
        <List
          aria-label={t('content.conversation.messagesWith', { name: 'Kai Chen' })}
          items={list}
          getKey={entry => entry.id}
          // The newest message is kept in view as each one arrives, unless the reader is further up.
          ref={scroll.ref}
          anchor={scroll.anchor}
          scrollEdgeAction={scroll.scrollEdgeAction}
          renderItem={(entry, index) => {
            if (entry.kind === 'day') return <Divider label={t(entry.label)} className="py-2" />;
            const [before, after] = [list[index - 1], list[index + 1]];
            const startsRun = !sameWriter(before, entry);
            const endsRun = after === undefined || !sameWriter(entry, after);
            return (
              <MessageBubble
                side={entry.mine ? 'end' : 'start'}
                text={typeof entry.text === 'string' ? entry.text : t(entry.text.key)}
                avatar={!entry.mine && endsRun ? <Avatar name="Kai Chen" size="sm" decorative /> : undefined}
                hasAvatarSpace={!entry.mine}
                joinedBefore={!startsRun}
                joinedAfter={!endsRun}
                status={entry.failed ? 'failed' : undefined}
                meta={entry.failed ? t('content.conversation.notSent') : endsRun ? entry.time : undefined}
                action={entry.failed ? <IconButton label={t('content.conversation.sendAgain')} icon="refresh" size="sm" onClick={() => retry(entry.id)} data-testid={`retry-${entry.id}`} /> : undefined}
                className={endsRun ? 'pb-2' : 'pb-0.5'}
                data-testid={`message-${entry.id}`}
              />
            );
          }}
          className="grow basis-0 min-h-0 px-3 pt-3 overscroll-contain"
        />
        <JumpToLatest scroll={scroll} data-testid="latest" />
        </view>
        <view className="px-3 py-2 border-t border-line bg-surface">
          <Composer bind={draft} label={t('content.conversation.messageTo', { name: 'Kai Chen' })} placeholder={t('content.conversation.messagePlaceholder', { name: 'Kai' })} onSubmit={send} startContent={<IconButton label={t('content.conversation.attach')} icon="attach" onClick={() => last.set('content.conversation.openedFilePicker')} />} data-testid="composer" />
        </view>
      </view>
      {last.value !== '' && <text role="status" className="text-footnote text-muted">{t(last.value)}</text>}
    </view>
  );
}
