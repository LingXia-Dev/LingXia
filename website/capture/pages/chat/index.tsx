import { t, useEnv, useLocal } from '@lingxia/view';
import type { PageConfig } from '@lingxia/view';
import { Avatar } from '@liulidesign/core/Avatar';
import { Composer } from '@liulidesign/core/Composer';
import { IconButton } from '@liulidesign/core/IconButton';
import { MessageBubble } from '@liulidesign/core/MessageBubble';
import { words } from '../../shared/words';

export const config = { navigationBar: 'none' } satisfies PageConfig;

export function render() {
  const w = words(useEnv().language).chat;
  const draft = useLocal('');
  return (
    <page title={w.title} className="bg-canvas px-4 pb-2">
      <view className="flex-row items-center gap-3 pt-2 pb-3">
        <IconButton icon="chevron-start" label={t('trip.back')} variant="ghost" onClick={() => undefined} />
        <view className="grow">
          <text role="heading" aria-level={1} className="text-lg font-semibold text-text">{w.title}</text>
          <text className="text-sm text-muted">{w.people}</text>
        </view>
        <IconButton icon="info" label={w.details} variant="ghost" onClick={() => undefined} />
      </view>
      <image src="public/camp.webp" alt="" className="h-44 w-full rounded-2xl" />
      <text className="self-center py-4 text-sm text-muted">{w.day}</text>
      <view className="gap-1">
        <MessageBubble author={w.a[0]} avatar={<Avatar name={w.a[0]} size="sm" decorative />} text={w.a[1]} joinedAfter />
        <MessageBubble hasAvatarSpace text={w.a[2]} joinedBefore />
        <view className="h-2" />
        <MessageBubble side="end" text={w.b} />
        <view className="h-2" />
        <MessageBubble author={w.c[0]} avatar={<Avatar name={w.c[0]} size="sm" decorative />} text={w.c[1]} />
        <view className="h-2" />
        <MessageBubble side="end" text={w.d} meta={w.time} />
      </view>
      <view className="grow" />
      <Composer bind={draft} label={w.field} placeholder={w.hint} onSubmit={() => draft.set('')} />
    </page>
  );
}
