// Generated from the doc file by scripts/generate.mjs; do not edit.
import { Content } from '../../content/list-and-detail';
import { GalleryPage } from '../../components/Layout';
import type { PageConfig } from '@lingxia/logic';

export const config = { title: { message: 'guide.listAndDetail.title' } } satisfies PageConfig;

export function render() {
  return (
    <GalleryPage isFilled>
      <Content />
    </GalleryPage>
  );
}
