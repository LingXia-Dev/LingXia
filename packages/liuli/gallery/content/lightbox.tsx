// Generated from the doc file by scripts/generate.mjs; do not edit.
import { FromGrid, WithVideo, Single } from '../../core/src/Lightbox/Lightbox.examples';
import { t } from '@lingxia/view';
import { Lead, PageSection, Stage } from '../components/Layout';
import { doc } from '../components/docText';

export function Content() {
  return (
    <>
      <Lead text={doc("Lightbox.lead", "Use a lightbox to look at pictures whole.")}>
        <FromGrid />
      </Lead>
      <PageSection title={t('section.variants')}>
        <Stage caption={doc("Lightbox.examples.WithVideo", "Pictures and a video: it pauses when a swipe moves on")}>
          <WithVideo />
        </Stage>
        <Stage caption={doc("Lightbox.examples.Single", "One picture: no count and no dots")}>
          <Single />
        </Stage>
      </PageSection>
    </>
  );
}
