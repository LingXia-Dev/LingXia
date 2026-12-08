// Generated from the doc file by scripts/generate.mjs; do not edit.
import { Content } from '../../content/avatar';
import { GalleryPage } from '../../components/Layout';
import type { PageConfig } from '@lingxia/logic';

export const config = { title: 'Avatar' } satisfies PageConfig;

export function render() {
  return (
    <GalleryPage>
      <Content />
    </GalleryPage>
  );
}
