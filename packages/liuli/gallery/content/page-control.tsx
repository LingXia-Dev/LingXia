// Generated from the doc file by scripts/generate.mjs; do not edit.
import { Welcome, OnMedia } from '../../core/src/PageControl/PageControl.examples';
import { t } from '@lingxia/view';
import { Lead, PageSection, Stage } from '../components/Layout';
import { doc } from '../components/docText';

export function Content() {
  return (
    <>
      <Lead text={doc("PageControl.lead", "Use a page control to show which of a few pages is in view.")}>
        <Welcome />
      </Lead>
      <PageSection title={t('section.variants')}>
        <Stage caption={doc("PageControl.examples.OnMedia", "Over a picture, in the on-media tone")}>
          <OnMedia />
        </Stage>
      </PageSection>
    </>
  );
}
