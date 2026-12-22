import { t, useBackHandler, useEnv, useLocal } from '@lingxia/view';
import { NavList, type NavListSection } from '@liulidesign/core/NavList';
import { ListDetail } from '@liulidesign/core/ListDetail';
import { Content as Overview } from '../content/home';
import { entries, galleryCategories, packageStatus, version } from './catalog.generated';
import { IconButton } from '@liulidesign/core/IconButton';
import { GalleryPage } from './Layout';
import { contents, filledPages } from './contents.generated';
import { categoryTitle, entryName, statusText } from './text';

// The gallery in a wide window: every page in one list, the chosen one beside it. It shows the
// same content the phone pages do, so a page reads the same in both.

const overview = 'home';
// In the page's language, so these are built while rendering.
const sectionsOf = (): NavListSection[] => [
  { id: 'start', items: [{ value: overview, label: t('workspace.overview') }] },
  ...galleryCategories.map(category => ({
    id: category.id,
    title: categoryTitle(category),
    items: entries.filter(entry => entry.category === category.id).map(entry => ({ value: entry.page, label: entryName(entry) })),
  })),
];
const pages = new Set<string>([...entries.map(entry => entry.page), ...galleryCategories.map(category => category.page)]);
const titleOf = (page: string) => {
  const entry = entries.find(each => each.page === page);
  if (entry) return entryName(entry);
  const category = galleryCategories.find(each => each.page === page);
  return category ? categoryTitle(category) : t('workspace.overview');
};

export interface WorkspaceProps {
  /** The page to show until one is chosen: Logic's record of the last choice, or a link's `page`. */
  page: string;
  /** Tells Logic what was chosen. */
  onSelect: (page: string) => void;
}

export function Workspace({ page, onSelect }: WorkspaceProps) {
  const chosen = useLocal<string | null>(null);
  const env = useEnv();
  const requested = chosen.value ?? page;
  const current = pages.has(requested) ? requested : overview;
  const select = (next: string) => {
    chosen.set(next);
    onSelect(next);
  };
  const Page = contents[current];
  const title = titleOf(current);
  return (
    <page className="bg-canvas">
      {/* Test probe: the workspace is the regular form; see GalleryPage. */}
      <view aria-hidden data-testid="form-regular" className="absolute start-0 top-0 size-px" />
      <view aria-hidden data-testid={`page-appearance-${env.appearance}`} className="absolute start-0 top-0 size-px" />
      <ListDetail value={current} onChange={next => next !== null && select(next)} listLabel={t('workspace.list')} contentWidth="prose" collapsible data-testid="gallery">
        <ListDetail.List>
          <view className="gap-0.5 px-3 pt-1">
            <view translate="no" className="flex-row items-baseline gap-2">
              <text className="text-title font-semibold tracking-tight text-text">Liuli</text>
              <text className="text-body text-muted">琉璃</text>
            </view>
            <text className="text-footnote text-muted">{`${version} · ${statusText(packageStatus)}`}</text>
          </view>
          <NavList label={t('workspace.nav')} sections={sectionsOf()} value={current} onChange={select} data-testid="gallery-nav" />
        </ListDetail.List>
        <ListDetail.Detail title={title}>
          <text role="heading" aria-level={1} className="-mb-4 text-title font-semibold tracking-tight text-text" data-testid="gallery-title">{title}</text>
          {Page === undefined ? <Overview onSelect={select} hasMasthead={false} /> : <Page onSelect={select} />}
        </ListDetail.Detail>
      </ListDetail>
    </page>
  );
}

// Keep the selected example on home across rotation. Pushing a new page here would
// tear down the workspace before the destination can present its first frame.
export function CompactEntry({ page, onBack }: { page: string; onBack: () => void }) {
  const Page = pages.has(page) ? contents[page] : undefined;
  useBackHandler(onBack, { enabled: Page !== undefined });
  if (!Page) return <GalleryPage><Overview /></GalleryPage>;
  const title = titleOf(page);
  return (
    <GalleryPage
      isFilled={filledPages.has(page)}
      header={
        <view className="flex-row items-center gap-2 px-2 py-1">
          <IconButton icon="chevron-start" label={t('workspace.list')} variant="ghost" onClick={onBack} data-testid="gallery-back" />
          <text role="heading" aria-level={1} className="shrink font-semibold text-text" data-testid="gallery-title">{title}</text>
        </view>
      }
    >
      <Page />
    </GalleryPage>
  );
}
