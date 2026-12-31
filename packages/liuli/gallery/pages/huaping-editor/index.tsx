// Generated from the doc file by scripts/generate.mjs; do not edit.
import { Content } from '../../content/huaping-editor';
import { GalleryPage } from '../../components/Layout';
import type { PageConfig } from '@lingxia/view';

export const config = { title: 'HuapingEditor' } satisfies PageConfig;

export function render() {
  return (
    <GalleryPage>
      <Content />
    </GalleryPage>
  );
}
