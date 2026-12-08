// Generated from the doc file by scripts/generate.mjs; do not edit.
import { Content } from '../../content/video-player';
import { GalleryPage } from '../../components/Layout';
import type { PageConfig } from '@lingxia/logic';

export const config = { title: 'VideoPlayer' } satisfies PageConfig;

export function render() {
  return (
    <GalleryPage>
      <Content />
    </GalleryPage>
  );
}
