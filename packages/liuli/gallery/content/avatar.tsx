// Generated from the doc file by scripts/generate.mjs; do not edit.
import { People, Group, Presence, Unread, Teams, Hues, Sizes, StatePicture, StateInitials, StateFailed, StateOverflow, WithName } from '../../core/src/Avatar/Avatar.examples';
import { Lead, PageSection, Stage, StageGrid } from '../components/Layout';

export function Content() {
  return (
    <>
      <Lead text={"Use an avatar to show who did something or who is here, next to their name or in a group."}>
        <People />
      </Lead>
      <PageSection title={"Variants"}>
        <Stage caption={"Overlapping, with the rest as a count"}>
          <Group />
        </Stage>
        <Stage caption={"A status dot: online, away, busy, and offline as a hollow dot"}>
          <Presence />
        </Stage>
        <Stage caption={"A count on the top end edge"}>
          <Unread />
        </Stage>
        <Stage caption={"A rounded square for a team or a workspace, a circle for a person"}>
          <Teams />
        </Stage>
        <Stage caption={"A hue from the name, so people without a picture are told apart"}>
          <Hues />
        </Stage>
      </PageSection>
      <PageSection title={"Sizes"}>
        <Stage caption={"Extra small, small, medium and large"}>
          <Sizes />
        </Stage>
      </PageSection>
      <PageSection title={"States"} note={"Each state is set by its props so you can see it. Nothing here is waiting, missing or broken."}>
        <StageGrid>
          <Stage caption={"State: A picture"}>
            <StatePicture />
          </Stage>
          <Stage caption={"State: No picture"}>
            <StateInitials />
          </Stage>
          <Stage caption={"State: A picture that failed"}>
            <StateFailed />
          </Stage>
          <Stage caption={"State: Past the group's max"}>
            <StateOverflow />
          </Stage>
        </StageGrid>
      </PageSection>
      <PageSection title={"In context"}>
        <Stage caption={"Beside the name it stands for"}>
          <WithName />
        </Stage>
      </PageSection>
    </>
  );
}
