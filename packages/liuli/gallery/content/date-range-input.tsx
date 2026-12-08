// Generated from the doc file by scripts/generate.mjs; do not edit.
import { Stay, Clearable, Empty, StateInvalid, StateDisabled } from '../../core/src/DateRangeInput/DateRangeInput.examples';
import { t } from '@lingxia/view';
import { Lead, PageSection, Stage, StageGrid } from '../components/Layout';
import { doc } from '../components/docText';

export function Content() {
  return (
    <>
      <Lead text={doc("DateRangeInput.lead", "Use a date range input when a form needs a first and a last day.")}>
        <Stay />
      </Lead>
      <PageSection title={t('section.variants')}>
        <Stage caption={doc("DateRangeInput.examples.Clearable", "Clearable: the clear button empties the span")}>
          <Clearable />
        </Stage>
        <Stage caption={doc("DateRangeInput.examples.Empty", "Nothing chosen yet, with a placeholder")}>
          <Empty />
        </Stage>
      </PageSection>
      <PageSection title={t('section.states')} note={t('section.statesNote')}>
        <StageGrid stack>
          <Stage caption={t('section.stateCaption', { title: doc("DateRangeInput.examples.StateInvalid", "Invalid") })}>
            <StateInvalid />
          </Stage>
          <Stage caption={t('section.stateCaption', { title: doc("DateRangeInput.examples.StateDisabled", "Disabled") })}>
            <StateDisabled />
          </Stage>
        </StageGrid>
      </PageSection>
    </>
  );
}
