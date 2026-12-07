import { format, t, useLocal, useView } from '@lingxia/view';
import { Avatar } from '@liulidesign/core/Avatar';
import { Badge } from '@liulidesign/core/Badge';
import { Button } from '@liulidesign/core/Button';
import { EmptyState } from '@liulidesign/core/EmptyState';
import { Item, ItemList } from '@liulidesign/core/Item';
import { ListDetail } from '@liulidesign/core/ListDetail';
import { MetadataList } from '@liulidesign/core/MetadataList';
import { SearchField } from '@liulidesign/core/SearchField';
import type { View } from './$types';

type Request = View['data']['requests'][number];

const tones = { submitted: 'accent', review: 'warning', approved: 'success' } as const;

export function render({ data, actions }: View) {
  const { env } = useView();
  const query = useLocal('');
  const open = useLocal<string | null>(null);
  const isWide = env.sizeClass === 'regular';
  const statusLabel = (request: Request) => request.status === 'submitted'
    ? t('__KEY__.statusSubmitted')
    : request.status === 'review' ? t('__KEY__.statusReview') : t('__KEY__.statusApproved');
  const money = (amount: number) => t('__KEY__.money', { amount: format.number(amount) });

  const typed = query.value.trim().toLowerCase();
  const shown = data.requests.filter(request => `${request.subject} ${request.from}`.toLowerCase().includes(typed));
  // Side by side something is always open; on a phone the list is the first screen.
  const current = data.requests.find(request => request.id === open.value) ?? (isWide ? shown[0] ?? null : null);

  return (
    <page title={t('__KEY__.title')}>
      <ListDetail value={current?.id ?? null} onChange={open.set} listLabel={t('__KEY__.title')} paneWidth={340} contentWidth="prose" data-testid="__PAGE__-split">
        <ListDetail.List>
          <view className="gap-3">
            <SearchField
              label={t('__KEY__.search')}
              isLabelHidden
              bind={query}
              placeholder={t('__KEY__.search')}
              resultsLabel={t('__KEY__.results', { shown: shown.length, total: data.requests.length })}
              isResultsLabelHidden
              data-testid="__PAGE__-search"
            />
            {shown.length > 0 ? (
              <ItemList label={t('__KEY__.title')} isFlush={isWide}>
                {shown.map(request => (
                  <Item
                    key={request.id}
                    label={request.subject}
                    description={request.from}
                    startContent={<Avatar name={request.from} size="sm" isDecorative />}
                    endContent={<Badge label={statusLabel(request)} tone={tones[request.status]} size="sm" />}
                    isSelected={isWide ? request.id === current?.id : undefined}
                    onClick={() => open.set(request.id)}
                    data-testid={`__PAGE__-row-${request.id}`}
                  />
                ))}
              </ItemList>
            ) : (
              <EmptyState title={t('__KEY__.noMatch')} description={t('__KEY__.noMatchHelp')} size="sm" data-testid="__PAGE__-empty" />
            )}
          </view>
        </ListDetail.List>
        <ListDetail.Detail
          title={current?.subject}
          placeholder={<EmptyState title={t('__KEY__.noneOpen')} description={t('__KEY__.noneOpenHelp')} />}
          actions={current ? (
            <>
              <Button label={t('__KEY__.approve')} variant="primary" isDisabled={current.status === 'approved'} clickAction={() => actions.decide({ id: current.id, status: 'approved' })} data-testid="__PAGE__-approve" />
              <Button label={t('__KEY__.askQuestion')} isDisabled={current.status !== 'submitted'} clickAction={() => actions.decide({ id: current.id, status: 'review' })} data-testid="__PAGE__-ask" />
            </>
          ) : undefined}
        >
          {current ? (
            <view key={current.id} className="gap-5" data-testid="__PAGE__-detail">
              <view className="gap-3">
                <Badge label={statusLabel(current)} tone={tones[current.status]} data-testid="__PAGE__-status" />
                <text role="heading" aria-level={2} className="text-title font-semibold tracking-tight text-text">{current.subject}</text>
                <view className="flex-row items-center gap-3">
                  <Avatar name={current.from} isDecorative />
                  <text className="text-body font-medium text-text">{current.from}</text>
                </view>
              </view>
              <text className="text-body text-text">{current.body}</text>
              <MetadataList
                label={t('__KEY__.details')}
                items={[
                  { id: 'reference', label: t('__KEY__.reference'), value: current.id.toUpperCase() },
                  { id: 'received', label: t('__KEY__.received'), value: format.date(current.received, 'monthDayTime') },
                  { id: 'amount', label: t('__KEY__.amount'), value: money(current.amount) },
                ]}
              />
            </view>
          ) : null}
        </ListDetail.Detail>
      </ListDetail>
    </page>
  );
}
