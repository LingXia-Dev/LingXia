// Generated from the doc file by scripts/generate.mjs; do not edit.
import { Content } from '../../content/category-patterns';
import { GalleryPage } from '../../components/Layout';
import type { PageConfig } from '@lingxia/logic';

export const config = { title: { message: 'category.patterns.title' } } satisfies PageConfig;

export function render() {
  return (
    <GalleryPage>
      <Content />
    </GalleryPage>
  );
}
