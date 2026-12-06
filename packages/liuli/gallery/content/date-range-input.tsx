// Generated from the doc file by scripts/generate.mjs; do not edit.
import { Stay, Clearable, Empty, StateInvalid, StateDisabled } from '../../core/src/DateRangeInput/DateRangeInput.examples';
import { Lead, PageSection, Stage, StageGrid } from '../components/Layout';

export function Content() {
  return (
    <>
      <Lead text={"Use a date range input when a form needs a first and a last day."}>
        <Stay />
      </Lead>
      <PageSection title={"Variants"}>
        <Stage caption={"Clearable: the clear button empties the span"}>
          <Clearable />
        </Stage>
        <Stage caption={"Nothing chosen yet, with a placeholder"}>
          <Empty />
        </Stage>
      </PageSection>
      <PageSection title={"States"} note={"Each state is set by its props so you can see it. Nothing here is waiting, missing or broken."}>
        <StageGrid stack>
          <Stage caption={"State: Invalid"}>
            <StateInvalid />
          </Stage>
          <Stage caption={"State: Disabled"}>
            <StateDisabled />
          </Stage>
        </StageGrid>
      </PageSection>
    </>
  );
}
