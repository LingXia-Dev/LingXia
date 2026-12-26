import { format, t, useEnv, useLocal, useRead } from '@lingxia/view';
import { Badge } from '@liulidesign/core/Badge';
import { Pagination } from '@liulidesign/core/Pagination';
import { SearchField } from '@liulidesign/core/SearchField';
import { Select } from '@liulidesign/core/Select';
import { Table, type TableRow, type TableSortDirection } from '@liulidesign/core/Table';
import type { View } from './$types';

type Status = 'active' | 'trial' | 'paused';
type SortField = 'name' | 'plan' | 'seats' | 'renews';

const PAGE_SIZE = 10;

export function render({ actions }: View) {
  const env = useEnv();
  const draft = useLocal('');
  // What was searched: the field settles on it after a pause in typing.
  const search = useLocal('');
  const status = useLocal<string | null>(null);
  const sort = useLocal<{ field: SortField; direction: TableSortDirection } | null>({ field: 'name', direction: 'ascending' });
  const page = useLocal(1);
  // The query is the request's params: any change loads again; a reload keeps the rows on screen.
  const result = useRead(actions.query, {
    params: {
      search: search.value,
      status: status.value as Status | null,
      sort: sort.value,
      page: page.value,
      pageSize: PAGE_SIZE,
    },
  });
  const total = result.value?.total ?? 0;
  const pageCount = Math.max(1, Math.ceil(total / PAGE_SIZE));
  const isWide = env.sizeClass === 'regular';
  const statusBadge = (row: TableRow) => row.status === 'active'
    ? <Badge label={t('__KEY__.statusActive')} tone="success" size="sm" />
    : row.status === 'trial'
      ? <Badge label={t('__KEY__.statusTrial')} tone="accent" size="sm" />
      : <Badge label={t('__KEY__.statusPaused')} tone="neutral" size="sm" />;
  // A new filter or order starts again from the first page.
  const refine = (change: () => void) => { change(); page.set(1); };

  return (
    <page title={t('__KEY__.title')}>
      <scroll className="grow">
        <view className="gap-4 p-4">
          <text role="heading" aria-level={1} className="text-title font-semibold tracking-tight text-text">{t('__KEY__.title')}</text>
          <view className={isWide ? 'flex-row items-end gap-3' : 'gap-3'}>
            <SearchField
              label={t('__KEY__.search')}
              labelHidden
              bind={draft}
              onSearch={value => refine(() => search.set(value))}
              placeholder={t('__KEY__.search')}
              resultsLabel={t('__KEY__.results', { count: total })}
              loading={result.status === 'pending'}
              className={isWide ? 'grow basis-0' : undefined}
              data-testid="__PAGE__-search"
            />
            <Select
              label={t('__KEY__.status')}
              labelHidden
              placeholder={t('__KEY__.anyStatus')}
              hasClear
              items={[
                { value: 'active', label: t('__KEY__.statusActive') },
                { value: 'trial', label: t('__KEY__.statusTrial') },
                { value: 'paused', label: t('__KEY__.statusPaused') },
              ]}
              value={status.value}
              onChange={value => refine(() => status.set(value))}
              className={isWide ? 'w-56' : undefined}
              data-testid="__PAGE__-status"
            />
          </view>
          <Table
            label={t('__KEY__.title')}
            keyField="id"
            columns={[
              { field: 'name', header: t('__KEY__.name'), width: '2fr', sortable: true },
              { field: 'plan', header: t('__KEY__.plan'), sortable: true },
              { field: 'status', header: t('__KEY__.status'), renderCell: statusBadge },
              { field: 'seats', header: t('__KEY__.seats'), align: 'end', width: 72, sortable: true, format: seats => format.number(Number(seats)) },
              { field: 'renews', header: t('__KEY__.renews'), align: 'end', width: 112, sortable: true, format: renews => format.date(Number(renews), 'monthDayYear', { timeZone: 'UTC' }) },
            ]}
            rows={result.value?.rows ?? []}
            loading={result.value === undefined || result.value === null}
            error={result.status === 'failed' ? t('__KEY__.failed') : undefined}
            onRetry={() => { void result.reload(); }}
            sort={sort.value}
            presorted
            onSortChange={next => refine(() => sort.set(next && { field: next.field as SortField, direction: next.direction }))}
            emptyLabel={t('__KEY__.empty')}
            emptyHint={t('__KEY__.emptyHint')}
            data-testid="__PAGE__-table"
          />
          {pageCount > 1 ? (
            <Pagination
              label={t('__KEY__.pages')}
              bind={page}
              pageCount={pageCount}
              pageLabel={at => t('__KEY__.page', { page: at })}
              positionLabel={(at, of) => t('__KEY__.position', { page: at, count: of ?? pageCount })}
              previousLabel={t('__KEY__.previous')}
              nextLabel={t('__KEY__.next')}
              className="self-center"
              data-testid="__PAGE__-pages"
            />
          ) : null}
        </view>
      </scroll>
    </page>
  );
}
