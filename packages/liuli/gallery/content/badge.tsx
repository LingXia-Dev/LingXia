// Generated from the doc file by scripts/generate.mjs; do not edit.
import { InARow, Tones, Solid, Hues, Sizes } from '../../core/src/Badge/Badge.examples';
import { t } from '@lingxia/view';
import { Lead, PageSection, Stage } from '../components/Layout';
import { doc } from '../components/docText';

export function Content() {
  return (
    <>
      <Lead text={doc("Badge.lead", "Use a badge to mark the status or kind of the thing beside it, in a word or two.")}>
        <InARow />
      </Lead>
      <PageSection title={t('section.variants')}>
        <Stage caption={doc("Badge.examples.Tones", "Soft, in six tones")}>
          <Tones />
        </Stage>
        <Stage caption={doc("Badge.examples.Solid", "Solid, for the one label that must stand out")}>
          <Solid />
        </Stage>
        <Stage caption={doc("Badge.examples.Hues", "A category takes one of eight hues: a dot in the hue on its soft fill")}>
          <Hues />
        </Stage>
      </PageSection>
      <PageSection title={t('section.sizes')}>
        <Stage caption={doc("Badge.examples.Sizes", "Small and medium, with an icon")}>
          <Sizes />
        </Stage>
      </PageSection>
    </>
  );
}
