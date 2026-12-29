// Generated from the doc file by scripts/generate.mjs; do not edit.
import { Content } from '../../content/liquid-glass';
import { GalleryPage } from '../../components/Layout';
import type { PageConfig } from '@lingxia/view';

export const config = { title: { message: 'guide.liquidGlass.title' } } satisfies PageConfig;

export function render() {
  return (
    <GalleryPage>
      <Content />
    </GalleryPage>
  );
}
