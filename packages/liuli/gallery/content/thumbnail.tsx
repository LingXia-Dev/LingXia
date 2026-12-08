// Generated from the doc file by scripts/generate.mjs; do not edit.
import { Grid, Strip, Attachments, Sizes, InRows } from '../../core/src/Thumbnail/Thumbnail.examples';
import { t } from '@lingxia/view';
import { Lead, PageSection, Stage } from '../components/Layout';
import { doc } from '../components/docText';

export function Content() {
  return (
    <>
      <Lead text={doc("Thumbnail.lead", "Use a thumbnail to stand for a picture, a file or an album.")}>
        <Grid />
      </Lead>
      <PageSection title={t('section.variants')}>
        <Stage caption={doc("Thumbnail.examples.Strip", "A strip, with the one in view ringed")}>
          <Strip />
        </Stage>
        <Stage caption={doc("Thumbnail.examples.Attachments", "Attachments: one still uploading, each with a remove button")}>
          <Attachments />
        </Stage>
      </PageSection>
      <PageSection title={t('section.sizes')}>
        <Stage caption={doc("Thumbnail.examples.Sizes", "Small (48), medium (72), large (96), and large at 4:3")}>
          <Sizes />
        </Stage>
      </PageSection>
      <PageSection title={t('section.inContext')}>
        <Stage caption={doc("Thumbnail.examples.InRows", "At the start of a row")}>
          <InRows />
        </Stage>
      </PageSection>
    </>
  );
}
