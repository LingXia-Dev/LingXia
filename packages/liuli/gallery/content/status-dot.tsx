// Generated from the doc file by scripts/generate.mjs; do not edit.
import { Services, Tones, Hues, DotOnly, Live } from '../../core/src/StatusDot/StatusDot.examples';
import { t } from '@lingxia/view';
import { Lead, PageSection, Stage } from '../components/Layout';
import { doc } from '../components/docText';

export function Content() {
  return (
    <>
      <Lead text={doc("StatusDot.lead", "Use a status dot to say how something stands, in a row or a column of like things.")}>
        <Services />
      </Lead>
      <PageSection title={t('section.variants')}>
        <Stage caption={doc("StatusDot.examples.Tones", "Success, warning, danger, info, the accent, and neutral as a ring")}>
          <Tones />
        </Stage>
        <Stage caption={doc("StatusDot.examples.Hues", "A hue for a category: which calendar an event is on")}>
          <Hues />
        </Stage>
        <Stage caption={doc("StatusDot.examples.DotOnly", "The dot alone, named by its word")}>
          <DotOnly />
        </Stage>
        <Stage caption={doc("StatusDot.examples.Live", "A halo for a state that is live right now")}>
          <Live />
        </Stage>
      </PageSection>
    </>
  );
}
