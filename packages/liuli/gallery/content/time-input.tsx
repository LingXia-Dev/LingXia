// Generated from the doc file by scripts/generate.mjs; do not edit.
import { Reminder, Clearable, Sizes, StateEmpty, StateFilled, StateInvalid, StateDisabled, QuietHours } from '../../core/src/TimeInput/TimeInput.examples';
import { Lead, PageSection, Stage, StageGrid } from '../components/Layout';

export function Content() {
  return (
    <>
      <Lead text={"Use a time field to take a time of day, in the user's own clock."}>
        <Reminder />
      </Lead>
      <PageSection title={"Variants"}>
        <Stage caption={"Clearable: the clear button empties the time"}>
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
        <Stage caption={"Quiet hours"}>
          <QuietHours />
        </Stage>
      </PageSection>
    </>
  );
}
