import { t, type MessageKey } from '@lingxia/view';
import type { GalleryCategory, GalleryEntry } from './catalog.generated';

// The generated index keeps English for search; what is shown comes from the catalogue. A component's
// name is its import name and its line is its doc's, so both stay as written.

// A message key's segment is camelCase; a page name is kebab-case.
const camel = (page: string) => page.replace(/-([a-z])/g, (_, letter: string) => letter.toUpperCase());
const isGuide = (entry: GalleryEntry) => entry.category === 'foundations' || entry.category === 'patterns';

export const categoryTitle = (category: Pick<GalleryCategory, 'id'>) => t(`category.${category.id}.title` as MessageKey);
export const categoryDescription = (category: Pick<GalleryCategory, 'id'>) => t(`category.${category.id}.description` as MessageKey);
export const entryName = (entry: GalleryEntry) => isGuide(entry) ? t(`guide.${camel(entry.page)}.title` as MessageKey) : entry.name;
export const entrySummary = (entry: GalleryEntry) => isGuide(entry) ? t(`guide.${camel(entry.page)}.summary` as MessageKey) : entry.summary;
export const statusText = (status: 'preview' | 'stable') => t(`status.${status}` as MessageKey);
