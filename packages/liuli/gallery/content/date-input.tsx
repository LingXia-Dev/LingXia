// Generated from the doc file by scripts/generate.mjs; do not edit.
import { DueDate, Clearable, Reminder, ClearableWithTime, Required, Narrow, Sizes, StateEmpty, StateFilled, StateInvalid, StateDisabled, StateDisabledWithTime, Trip, Meeting } from '../../core/src/DateInput/DateInput.examples';
import { t } from '@lingxia/view';
import { Lead, PageSection, Stage, StageGrid } from '../components/Layout';
import { doc } from '../components/docText';

export function Content() {
  return (
    <>
      <Lead text={doc("DateInput.lead", "Use a date field to take one day, picked from a month.")}>
        <DueDate />
      </Lead>
      <PageSection title={t('section.variants')}>
        <Stage caption={doc("DateInput.examples.Clearable", "Clearable: the clear button empties the day")}>
          <Clearable />
        </Stage>
        <Stage caption={doc("DateInput.examples.Reminder", "With a time: one value, two parts")}>
          <Reminder />
        </Stage>
        <Stage caption={doc("DateInput.examples.ClearableWithTime", "With a time, clearable: one clear button for both parts")}>
          <ClearableWithTime />
        </Stage>
        <Stage caption={doc("DateInput.examples.Required", "With a time, empty and required, with an error")}>
          <Required />
        </Stage>
        <Stage caption={doc("DateInput.examples.Narrow", "With a time in a narrow place, the time goes under the date")}>
          <Narrow />
        </Stage>
      </PageSection>
      <PageSection title={t('section.sizes')}>
        <Stage caption={doc("DateInput.examples.Sizes", "Small, medium and large")}>
          <Sizes />
        </Stage>
      </PageSection>
      <PageSection title={t('section.states')} note={t('section.statesNote')}>
        <StageGrid stack>
          <Stage caption={t('section.stateCaption', { title: doc("DateInput.examples.StateEmpty", "Empty") })}>
            <StateEmpty />
          </Stage>
          <Stage caption={t('section.stateCaption', { title: doc("DateInput.examples.StateFilled", "Filled") })}>
            <StateFilled />
          </Stage>
          <Stage caption={t('section.stateCaption', { title: doc("DateInput.examples.StateInvalid", "Invalid") })}>
            <StateInvalid />
          </Stage>
          <Stage caption={t('section.stateCaption', { title: doc("DateInput.examples.StateDisabled", "Disabled") })}>
            <StateDisabled />
          </Stage>
          <Stage caption={t('section.stateCaption', { title: doc("DateInput.examples.StateDisabledWithTime", "Disabled with a time, with the reason") })}>
            <StateDisabledWithTime />
          </Stage>
        </StageGrid>
      </PageSection>
      <PageSection title={t('section.inContext')}>
        <Stage caption={doc("DateInput.examples.Trip", "A trip: leave, then return")}>
          <Trip />
        </Stage>
        <Stage caption={doc("DateInput.examples.Meeting", "A day and a time side by side in a narrow row; each keeps room for its whole value")}>
          <Meeting />
        </Stage>
      </PageSection>
    </>
  );
}
