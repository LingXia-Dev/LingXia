import { format, t, useLocal, useView } from '@lingxia/view';
import { Button } from '@liulidesign/core/Button';
import { EmptyState } from '@liulidesign/core/EmptyState';
import { Item, ItemList } from '@liulidesign/core/Item';
import { ListDetail } from '@liulidesign/core/ListDetail';
import { JinshuEditor } from '@liulidesign/jinshu/JinshuEditor';
import type { View } from './$types';

export function render({ data, actions }: View) {
  const { env } = useView();
  const open = useLocal<string | null>(null);
  const isWide = env.sizeClass === 'regular';
  // Side by side a document is always open; on a phone the list is the first screen.
  const current = data.docs.find(doc => doc.id === open.value) ?? (isWide ? data.docs[0] ?? null : null);
  const create = async () => open.set(await actions.create({ title: t('__KEY__.untitled') }));

  return (
    <page title={t('__KEY__.title')}>
      <ListDetail value={current?.id ?? null} onChange={open.set} listLabel={t('__KEY__.title')} paneWidth={300} data-testid="__PAGE__-split">
        <ListDetail.List>
          <view className="gap-3">
            <Button label={t('__KEY__.new')} startIcon="add" width="fill" clickAction={create} data-testid="__PAGE__-new" />
            {data.docs.length > 0 ? (
              <ItemList label={t('__KEY__.title')} isFlush={isWide}>
                {data.docs.map(doc => (
                  <Item
                    key={doc.id}
                    label={doc.title}
                    description={t('__KEY__.edited', { when: format.date(doc.updated, 'monthDayTime') })}
                    isSelected={isWide ? doc.id === current?.id : undefined}
                    onClick={() => open.set(doc.id)}
                    data-testid={`__PAGE__-row-${doc.id}`}
                  />
                ))}
              </ItemList>
            ) : (
              <EmptyState title={t('__KEY__.none')} description={t('__KEY__.noneHelp')} size="sm" data-testid="__PAGE__-empty" />
            )}
          </view>
        </ListDetail.List>
        <ListDetail.Detail title={current?.title} placeholder={<EmptyState title={t('__KEY__.noneOpen')} description={t('__KEY__.noneOpenHelp')} />}>
          {/* The editor saves as the person types; leaving with a save still running asks first. */}
          {current ? <JinshuEditor key={current.id} channel={actions.syncDoc} docKey={current.id} data-testid="__PAGE__-editor" /> : null}
        </ListDetail.Detail>
      </ListDetail>
    </page>
  );
}
