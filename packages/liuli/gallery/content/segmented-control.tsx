// Generated from the doc file by scripts/generate.mjs; do not edit.
import { Units, Icons, Sizes, StateTwo, StateFive, StateDisabled, Appearance } from '../../core/src/SegmentedControl/SegmentedControl.examples';
import { Lead, PageSection, Stage, StageGrid } from '../components/Layout';

export function Content() {
  return (
    <>
      <Lead text={"Use a segmented control to set one value from a few short choices, applied at once."}>
        <Units />
      </Lead>
      <PageSection title={"Variants"}>
        <Stage caption={"A view switcher of icons alone, and icons beside labels"}>
          <Icons />
        </Stage>
      </PageSection>
      <PageSection title={"Sizes"}>
        <Stage caption={"Small and medium"}>
          <Sizes />
        </Stage>
      </PageSection>
      <PageSection title={"States"} note={"Each state is set by its props so you can see it. Nothing here is waiting, missing or broken."}>
        <StageGrid>
          <Stage caption={"State: Two choices"}>
            <StateTwo />
          </Stage>
          <Stage caption={"State: Five choices"}>
            <StateFive />
          </Stage>
          <Stage caption={"State: A disabled segment"}>
            <StateDisabled />
          </Stage>
        </StageGrid>
      </PageSection>
      <PageSection title={"In context"}>
        <Stage caption={"At the end of a setting row"}>
          <Appearance />
        </Stage>
      </PageSection>
    </>
  );
}
