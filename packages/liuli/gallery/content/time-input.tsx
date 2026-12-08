// Generated from the doc file by scripts/generate.mjs; do not edit.
import { Reminder, Clearable, Sizes, StateEmpty, StateFilled, StateInvalid, StateDisabled, QuietHours } from '../../core/src/TimeInput/TimeInput.examples';
import { t } from '@lingxia/view';
import { Lead, PageSection, Stage, StageGrid } from '../components/Layout';
import { doc } from '../components/docText';

export function Content() {
  return (
    <>
      <Lead text={doc("TimeInput.lead", "Use a time field to take a time of day, in the user's own clock.")}>
        <Reminder />
      </Lead>
      <PageSection title={t('section.variants')}>
        <Stage caption={doc("TimeInput.examples.Clearable", "Clearable: the clear button empties the time")}>
          <Clearable />
        </Stage>
      </PageSection>
      <PageSection title={t('section.sizes')}>
        <Stage caption={doc("TimeInput.examples.Sizes", "Small, medium and large")}>
          <Sizes />
        </Stage>
      </PageSection>
      <PageSection title={t('section.states')} note={t('section.statesNote')}>
        <StageGrid stack>
          <Stage caption={t('section.stateCaption', { title: doc("TimeInput.examples.StateEmpty", "Empty") })}>
            <StateEmpty />
          </Stage>
          <Stage caption={t('section.stateCaption', { title: doc("TimeInput.examples.StateFilled", "Filled") })}>
            <StateFilled />
          </Stage>
          <Stage caption={t('section.stateCaption', { title: doc("TimeInput.examples.StateInvalid", "Invalid") })}>
            <StateInvalid />
          </Stage>
          <Stage caption={t('section.stateCaption', { title: doc("TimeInput.examples.StateDisabled", "Disabled") })}>
            <StateDisabled />
          </Stage>
        </StageGrid>
      </PageSection>
      <PageSection title={t('section.inContext')}>
        <Stage caption={doc("TimeInput.examples.QuietHours", "Quiet hours")}>
          <QuietHours />
        </Stage>
      </PageSection>
    </>
  );
}
