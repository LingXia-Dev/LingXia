// Generated from the doc file by scripts/generate.mjs; do not edit.
import { Checkout, Across, NeedsAttention, Setup, Narrow } from '../../core/src/Stepper/Stepper.examples';
import { t } from '@lingxia/view';
import { Lead, PageSection, Stage } from '../components/Layout';
import { doc } from '../components/docText';

export function Content() {
  return (
    <>
      <Lead text={doc("Stepper.lead", "Use a stepper for a task with a known number of steps done in order.")}>
        <Checkout />
      </Lead>
      <PageSection title={t('section.variants')}>
        <Stage caption={doc("Stepper.examples.Across", "Horizontal, for up to four short labels")}>
          <Across />
        </Stage>
        <Stage caption={doc("Stepper.examples.NeedsAttention", "A step to fix, and a finished step that cannot be gone back to")}>
          <NeedsAttention />
        </Stage>
        <Stage caption={doc("Stepper.examples.Setup", "An optional step, and how long each takes")}>
          <Setup />
        </Stage>
        <Stage caption={doc("Stepper.examples.Narrow", "Four steps on a phone: the step in progress and how far along")}>
          <Narrow />
        </Stage>
      </PageSection>
    </>
  );
}
