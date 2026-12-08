// Generated from the doc file by scripts/generate.mjs; do not edit.
import { Content } from '../../content/command-palette';
import { GalleryPage } from '../../components/Layout';
import type { PageConfig } from '@lingxia/logic';

export const config = { title: 'CommandPalette' } satisfies PageConfig;

export function render() {
  return (
    <GalleryPage>
      <Content />
    </GalleryPage>
  );
}
