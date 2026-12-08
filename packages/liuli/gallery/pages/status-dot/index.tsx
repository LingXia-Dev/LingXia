// Generated from the doc file by scripts/generate.mjs; do not edit.
import { Content } from '../../content/status-dot';
import { GalleryPage } from '../../components/Layout';
import type { PageConfig } from '@lingxia/logic';

export const config = { title: 'StatusDot' } satisfies PageConfig;

export function render() {
  return (
    <GalleryPage>
      <Content />
    </GalleryPage>
  );
}
