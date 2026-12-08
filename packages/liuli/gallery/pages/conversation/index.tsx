// Generated from the doc file by scripts/generate.mjs; do not edit.
import { Content } from '../../content/conversation';
import { GalleryPage } from '../../components/Layout';
import type { PageConfig } from '@lingxia/logic';

export const config = { title: { message: 'guide.conversation.title' } } satisfies PageConfig;

export function render() {
  return (
    <GalleryPage isFilled>
      <Content />
    </GalleryPage>
  );
}
