// Generated from the doc file by scripts/generate.mjs; do not edit.
import { DueDate, Clearable, Sizes, StateEmpty, StateFilled, StateInvalid, StateDisabled, Trip, Meeting } from '../../core/src/DateInput/DateInput.examples';
import { Lead, PageSection, Stage, StageGrid } from '../components/Layout';

export function Content() {
  return (
    <>
      <Lead text={"Use a date field to take one day, picked from a month."}>
        <DueDate />
      </Lead>
      <PageSection title={"Variants"}>
        <Stage caption={"Clearable: the clear button empties the day"}>
          <Clearable />
        </Stage>
      </PageSection>
      <PageSection title={"Sizes"}>
        <Stage caption={"Small, medium and large"}>
          <Sizes />
        </Stage>
      </PageSection>
      <PageSection title={"States"} note={"Each state is set by its props so you can see it. Nothing here is waiting, missing or broken."}>
        <StageGrid stack>
          <Stage caption={"State: Empty"}>
            <StateEmpty />
          </Stage>
          <Stage caption={"State: Filled"}>
            <StateFilled />
          </Stage>
          <Stage caption={"State: Invalid"}>
            <StateInvalid />
          </Stage>
          <Stage caption={"State: Disabled"}>
            <StateDisabled />
          </Stage>
        </StageGrid>
      </PageSection>
      <PageSection title={"In context"}>
        <Stage caption={"A trip: leave, then return"}>
          <Trip />
        </Stage>
        <Stage caption={"A day and a time side by side in a narrow row; each keeps room for its whole value"}>
          <Meeting />
        </Stage>
      </PageSection>
    </>
  );
}
