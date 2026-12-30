import { t, useLocal } from '@lingxia/view';
import type { PageConfig } from '@lingxia/view';
import { Button } from '@liulidesign/core/Button';
import { IconButton } from '@liulidesign/core/IconButton';
import { Item, ItemList } from '@liulidesign/core/Item';
import { Token } from '@liulidesign/core/Token';

export const config = { navigationBar: 'none' } satisfies PageConfig;

export function render() {
  const entry = useLocal(t('journal.text'));
  return (
    <page title={t('journal.title')} className="bg-canvas">
      <image bleed="top" src="public/dawn.webp" alt="" className="h-90 w-full object-[50%_56%]" />
      <view className="-mt-8 grow gap-3 rounded-t-3xl bg-canvas px-5 pt-6">
        <text role="heading" aria-level={1} className="text-3xl font-bold text-text">{t('journal.day')}</text>
        <view className="flex-row gap-2">
          <Token label={t('journal.weather')} startIcon="light" hue={3} />
          <Token label={t('journal.walked')} startIcon="route" hue={5} />
        </view>
        <textarea bind={entry} autoFocus aria-label={t('journal.title')} placeholder={t('journal.entry')} data-testid="entry" className="mt-1 min-h-32 text-lg text-text placeholder:text-muted" />
        <ItemList title={t('journal.earlier')}>
          <Item startIcon="image" label={t('journal.friday')} description={t('journal.fridayNote')} hasChevron to={{ page: 'trip' }} />
          <Item startIcon="volume" label={t('listen.title')} description={t('listen.chapter')} hasChevron to={{ page: 'listen' }} />
        </ItemList>
      </view>
      <view className="fixed inset-x-4 top-2 flex-row items-center justify-between">
        <IconButton icon="chevron-start" label={t('trip.back')} variant="glass" to={{ back: 1 }} />
        <Button label={t('journal.done')} variant="glass-prominent" to={{ back: 1 }} />
      </view>
    </page>
  );
}
