import { t, useLocal, useView, type MessageKey } from '@lingxia/view';
import { Avatar } from '@liulidesign/core/Avatar';
import { hueFor } from '@liulidesign/core/hue';
import { Badge } from '@liulidesign/core/Badge';
import { Button } from '@liulidesign/core/Button';
import { ButtonGroup } from '@liulidesign/core/ButtonGroup';
import { Divider } from '@liulidesign/core/Divider';
import { EmptyState } from '@liulidesign/core/EmptyState';
import { Said } from '@liulidesign/core/internal/example';
import { IconButton } from '@liulidesign/core/IconButton';
import { Item, ItemList } from '@liulidesign/core/Item';
import { ListDetail } from '@liulidesign/core/ListDetail';
import { Markdown } from '@liulidesign/core/Markdown';
import { MetadataList } from '@liulidesign/core/MetadataList';
import { SearchField } from '@liulidesign/core/SearchField';
import { Section } from '@liulidesign/core/Section';

interface Request {
  id: string;
  from: string;
  team: string;
  subject: string;
  when: string;
  status: 'Submitted' | 'In review' | 'Approved';
  amount: string;
  neededBy: string;
  body: string;
}

// Built while rendering, so every word follows the page's language; names and figures read the same in each.
const requests = (): Request[] => [
  {
    id: 'r-218', from: 'Ana Lima', team: t('content.listAndDetail.design'), subject: t('content.listAndDetail.r218Subject'), when: '09:42', status: 'Submitted',
    amount: t('content.listAndDetail.r218Amount'), neededBy: t('content.listAndDetail.dayOfNovember', { day: 28 }), body: t('content.listAndDetail.r218Body'),
  },
  {
    id: 'r-217', from: 'Kai Chen', team: t('content.listAndDetail.engineering'), subject: t('content.listAndDetail.r217Subject'), when: t('content.conversation.yesterday'), status: 'In review',
    amount: '€1,180', neededBy: t('content.listAndDetail.dayOfDecember', { day: 15 }), body: t('content.listAndDetail.r217Body'),
  },
  {
    id: 'r-214', from: 'Mira Patel', team: t('content.listAndDetail.support'), subject: t('content.listAndDetail.r214Subject'), when: t('content.listAndDetail.monday'), status: 'Approved',
    amount: '€89', neededBy: t('content.listAndDetail.dayOfNovember', { day: 20 }), body: t('content.listAndDetail.r214Body'),
  },
  {
    id: 'r-209', from: 'Sam Ortiz', team: t('content.listAndDetail.sales'), subject: t('content.listAndDetail.r209Subject'), when: t('content.dashboard.novemberDay', { day: 8 }), status: 'Approved',
    amount: '€420', neededBy: t('content.listAndDetail.dayOfDecember', { day: 4 }), body: t('content.listAndDetail.r209Body'),
  },
  {
    id: 'r-204', from: 'Tomás Reis', team: t('content.listAndDetail.engineering'), subject: t('content.listAndDetail.r204Subject'), when: t('content.dashboard.novemberDay', { day: 5 }), status: 'In review',
    amount: '€310', neededBy: t('content.listAndDetail.dayOfNovember', { day: 30 }), body: t('content.listAndDetail.r204Body'),
  },
];

const tone = { Submitted: 'accent', 'In review': 'warning', Approved: 'success' } as const;
const statusText: Record<Request['status'], MessageKey> = {
  Submitted: 'content.listAndDetail.submitted', 'In review': 'content.listAndDetail.inReview', Approved: 'content.listAndDetail.approved',
};

/** One request, as a row of the list. */
function Row({ request, isUnread, isSelected, onOpen }: { request: Request; isUnread: boolean; isSelected?: boolean; onOpen: () => void }) {
  return (
    <Item
      label={request.subject}
      // An unread request says so in words, for a screen reader, and carries a dot, for the eye.
      description={t('content.listAndDetail.rowDescription', { unread: String(isUnread), from: request.from, team: request.team })}
      startContent={<Avatar name={request.from} hue={hueFor(request.from)} size="sm" isDecorative />}
      endContent={(
        <view className="items-end gap-1.5">
          <text className="text-footnote text-muted tabular-nums">{request.when}</text>
          <view className={isUnread ? 'size-2 rounded-full bg-accent' : 'size-2'} />
        </view>
      )}
      isSelected={isSelected}
      onClick={onOpen}
      data-testid={`request-${request.id}`}
    />
  );
}

/** The record: who asked, what for, and what can be done about it. */
function Detail({ request }: { request: Request }) {
  return (
    // Keyed by the request, so one record's line does not stay under the next.
    <Said key={request.id}>
      {say => (
        <view className="gap-5">
          <view className="gap-3">
            <view className="flex-row items-center gap-2">
              <Badge label={t(statusText[request.status])} tone={tone[request.status]} />
              <view className="grow" />
              <ButtonGroup label={t('content.listAndDetail.moreActions')}>
                <IconButton label={t('content.listAndDetail.share')} icon="share" size="sm" onClick={() => say(t('content.listAndDetail.shared', { subject: request.subject }))} />
                <IconButton label={t('content.listAndDetail.print')} icon="print" size="sm" onClick={() => say(t('content.listAndDetail.printed', { subject: request.subject }))} />
              </ButtonGroup>
            </view>
            <text role="heading" aria-level={2} className="text-title font-semibold tracking-tight text-text">{request.subject}</text>
            <view className="flex-row items-center gap-3">
              <Avatar name={request.from} hue={hueFor(request.from)} isDecorative />
              <view className="gap-0.5">
                <text className="text-body font-medium text-text">{request.from}</text>
                <text className="text-footnote text-muted">{request.team}</text>
              </view>
            </view>
          </view>
          <Markdown source={request.body} topHeadingLevel={3} />
          <Divider />
          <Section title={t('content.listAndDetail.details')} headingLevel={3}>
            <MetadataList
              label={t('content.listAndDetail.requestDetails')}
              items={[
                { id: 'reference', label: t('content.listAndDetail.reference'), value: request.id.toUpperCase() },
                { id: 'received', label: t('content.listAndDetail.received'), value: request.when },
                { id: 'amount', label: t('content.listAndDetail.amount'), value: request.amount },
                { id: 'needed', label: t('content.listAndDetail.neededBy'), value: request.neededBy },
              ]}
              data-testid="details"
            />
          </Section>
        </view>
      )}
    </Said>
  );
}

export function Content() {
  const { env } = useView();
  const query = useLocal('');
  const open = useLocal<string | null>(null);
  const decided = useLocal<Record<string, Request['status']>>({});
  // What has been opened; a new request is unread until then.
  const read = useLocal<readonly string[]>([]);
  const isUnread = (request: Request) => request.status === 'Submitted' && !read.value.includes(request.id);
  const show = (id: string) => { open.set(id); if (!read.value.includes(id)) read.set([...read.value, id]); };
  const all = requests().map(request => ({ ...request, status: decided.value[request.id] ?? request.status }));
  const typed = query.value.trim().toLowerCase();
  const shown = all.filter(request => `${request.subject} ${request.from} ${request.team}`.toLowerCase().includes(typed));
  const isWide = env.sizeClass === 'regular';
  // Side by side something is always open; on a phone the list is the first screen.
  const current = all.find(request => request.id === open.value) ?? (isWide ? shown[0] ?? null : null);
  // The record on show has been read, whether it was pressed or is the first one shown beside the list.
  const isNew = (request: Request) => isUnread(request) && request.id !== current?.id;
  const unread = all.filter(isNew).length;
  const decide = (status: Request['status']) => { if (current) decided.set({ ...decided.value, [current.id]: status }); };

  const list = (selected?: string) => (
    <view className="gap-3">
      <SearchField label={t('content.listAndDetail.searchRequests')} isLabelHidden value={query.value} onChange={query.set} placeholder={t('content.listAndDetail.search')} clearLabel={t('content.listAndDetail.clear')} resultsLabel={t('content.listAndDetail.results', { shown: shown.length, total: all.length })} isResultsLabelHidden data-testid="search" />
      {shown.length > 0
        ? <ItemList label={t('content.listAndDetail.requests')} isFlush={isWide}>{shown.map(request => <Row key={request.id} request={request} isUnread={isNew(request)} isSelected={selected === undefined ? undefined : request.id === selected} onOpen={() => show(request.id)} />)}</ItemList>
        : <EmptyState title={t('content.listAndDetail.noMatches')} description={t('content.listAndDetail.noMatchesHint')} size="sm" />}
    </view>
  );

  const split = (
    // ListDetail decides the form: both panes on a wide screen, one at a time on a phone.
    <ListDetail
      value={current?.id ?? null}
      onChange={open.set}
      listLabel={t('content.listAndDetail.requests')}
      paneWidth={340}
      contentWidth="prose"
      // On a phone the panes bring the page gutter themselves.
      className={isWide ? undefined : '-mx-4'}
      data-testid="requests"
    >
      <ListDetail.List>{list(isWide ? current?.id : undefined)}</ListDetail.List>
      <ListDetail.Detail
        title={current?.subject}
        placeholder={<EmptyState title={t('content.listAndDetail.noneSelected')} description={t('content.listAndDetail.noneSelectedHint')} />}
        // The decision stays in view under a record of any length.
        actions={current ? (
          <>
            <Button label={t('content.listAndDetail.approve')} variant="primary" isDisabled={current.status === 'Approved'} onClick={() => decide('Approved')} data-testid="approve" />
            <Button label={t('content.listAndDetail.ask')} onClick={() => decide('In review')} data-testid="ask" />
          </>
        ) : undefined}
      >
        {current && <Detail request={current} />}
      </ListDetail.Detail>
    </ListDetail>
  );

  return (
    <view className={isWide ? 'gap-4' : 'grow min-h-0 gap-2'}>
      {/* On a phone an open record's back button is the header: the place is named once. */}
      {(isWide || !current) && (
        <view className="flex-row items-center justify-between gap-3">
          <text role="heading" aria-level={1} className="text-title font-semibold tracking-tight text-text">{t('content.listAndDetail.requests')}</text>
          {unread > 0 && <Badge label={t('content.listAndDetail.unread', { count: unread })} tone="accent" />}
        </view>
      )}
      {isWide ? <view className="h-[560px] overflow-hidden rounded-container border border-line">{split}</view> : split}
    </view>
  );
}
