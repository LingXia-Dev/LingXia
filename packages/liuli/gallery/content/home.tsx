import type { ConfiguredPageName } from '@lingxia/logic';
import { t, useLocal } from '@lingxia/view';
import { EmptyState } from '@liulidesign/core/EmptyState';
import { Item, ItemList } from '@liulidesign/core/Item';
import { SearchField } from '@liulidesign/core/SearchField';
import { entries, galleryCategories, packageStatus, version, type GalleryCategory, type GalleryEntry } from '../components/catalog.generated';
import { Masthead } from '../components/Layout';
import { categoryDescription, categoryTitle, entryName, entrySummary } from '../components/text';

// A table of contents: search, then the system in three groups, one row a category. Everything it
// lists comes from components/catalog.generated.ts, so a new component needs no edit here.

const byId = new Map(galleryCategories.map(category => [category.id, category]));
const guides = new Set(['foundations', 'patterns']);
const groups: { id: 'foundations' | 'components' | 'patterns'; rows: GalleryCategory[] }[] = [
  { id: 'foundations' as const, rows: galleryCategories.filter(category => category.id === 'foundations') },
  { id: 'components' as const, rows: galleryCategories.filter(category => !guides.has(category.id)) },
  { id: 'patterns' as const, rows: galleryCategories.filter(category => category.id === 'patterns') },
].filter(group => group.rows.length > 0);
const groupTitle = (id: 'foundations' | 'components' | 'patterns') =>
  id === 'foundations' ? t('home.group.foundations') : id === 'components' ? t('home.group.components') : t('home.group.patterns');
// A group of one is named by its heading, so its row says what the group holds.
const rowLabel = (category: GalleryCategory) =>
  category.id === 'foundations' ? t('home.row.guides') : category.id === 'patterns' ? t('home.row.screens') : categoryTitle(category);

/** Whole words of the query, each found in the name, the summary, a keyword or the category, in English or as shown. */
function matches(query: string): GalleryEntry[] {
  const words = query.toLowerCase().split(/\s+/).filter(Boolean);
  return entries.filter(entry => {
    const category = byId.get(entry.category);
    const shown = [entryName(entry), entrySummary(entry), category ? categoryTitle(category) : ''];
    const haystack = [entry.name, entry.summary, ...entry.keywords, category?.title ?? '', ...shown].join(' ').toLowerCase();
    return words.every(word => haystack.includes(word));
  });
}

/**
 * The index: search and the contents. Each row links to its page; in the workspace, `onSelect`
 * shows it beside the list instead. The workspace names Liuli in its sidebar, so it leaves out the
 * masthead.
 */
export function Content({ onSelect, hasMasthead = true }: { onSelect?: (page: string) => void; hasMasthead?: boolean }) {
  const query = useLocal('');
  const found = query.value.trim() ? matches(query.value) : null;
  const open = (page: ConfiguredPageName) => onSelect === undefined ? { to: { page } } : { onClick: () => onSelect(page) };
  return (
    // A column a line of text can be read across, however wide the window.
    <view className="w-full max-w-[640px] gap-6">
      <view className="gap-4">
        {hasMasthead && <Masthead version={version} status={packageStatus} />}
        <SearchField
          bind={query}
          label={t('home.search')}
          isLabelHidden
          placeholder={t('home.search')}
          data-testid="home-search"
        />
      </view>
      {found === null ? groups.map(group => (
        <ItemList key={group.id} title={groupTitle(group.id)}>
          {group.rows.map(category => (
            <Item
              key={category.id}
              label={rowLabel(category)}
              description={categoryDescription(category)}
              startIcon={category.icon}
              endContent={<text className="text-footnote text-muted tabular-nums">{String(category.count)}</text>}
              hasChevron
              {...open(category.page)}
              data-testid={`open-${category.page}`}
            />
          ))}
        </ItemList>
      )) : found.length ? (
        <ItemList title={t('home.results', { count: found.length })}>
          {found.map(entry => (
            <Item
              key={entry.page}
              label={entryName(entry)}
              description={entrySummary(entry)}
              startIcon={byId.get(entry.category)?.icon}
              hasChevron
              {...open(entry.page)}
              data-testid={`result-${entry.page}`}
            />
          ))}
        </ItemList>
      ) : (
        <EmptyState title={t('home.noMatches')} description={t('home.noMatchesDetail', { query: query.value.trim() })} data-testid="home-no-results" />
      )}
    </view>
  );
}
