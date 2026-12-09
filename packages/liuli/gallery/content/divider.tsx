// Generated from the doc file by scripts/generate.mjs; do not edit.
import { Between, Labeled, Vertical } from '../../core/src/Divider/Divider.examples';
import { t } from '@lingxia/view';
import { Lead, PageSection, Stage } from '../components/Layout';
import { doc } from '../components/docText';

export function Content() {
  return (
    <>
      <Lead text={doc("Divider.lead", "Use a divider where two blocks would otherwise read as one.")}>
        <Between />
      </Lead>
      <PageSection title={t('section.variants')}>
        <Stage caption={doc("Divider.examples.Labeled", "A word on the line")}>
          <Labeled />
        </Stage>
        <Stage caption={doc("Divider.examples.Vertical", "Upright, between items in a row")}>
          <Vertical />
        </Stage>
      </PageSection>
    </>
  );
}
