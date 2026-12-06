// Generated from the doc file by scripts/generate.mjs; do not edit.
import { Payment, Tones, Collapsible, StateTitleOnly, StateWithMessage, StateWithAction, StateDismissible, OverList, Failure } from '../../core/src/Banner/Banner.examples';
import { Lead, PageSection, Stage, StageGrid } from '../components/Layout';

export function Content() {
  return (
    <>
      <Lead text={"Use a banner to say something about the page or the account that people should act on or know."}>
        <Payment />
      </Lead>
      <PageSection title={"Variants"}>
        <Stage caption={"Neutral, info, success, warning and danger"}>
          <Tones />
        </Stage>
        <Stage caption={"Collapsible: the title stays, the rest opens on demand"}>
          <Collapsible />
        </Stage>
      </PageSection>
      <PageSection title={"States"} note={"Each state is set by its props so you can see it. Nothing here is waiting, missing or broken."}>
        <StageGrid stack>
          <Stage caption={"State: A title only"}>
            <StateTitleOnly />
          </Stage>
          <Stage caption={"State: With a message"}>
            <StateWithMessage />
          </Stage>
          <Stage caption={"State: With an action"}>
            <StateWithAction />
          </Stage>
          <Stage caption={"State: Dismissible"}>
            <StateDismissible />
          </Stage>
        </StageGrid>
      </PageSection>
      <PageSection title={"In context"}>
        <Stage caption={"Above the list it is about"}>
          <OverList />
        </Stage>
        <Stage caption={"A failure, worded by its code"}>
          <Failure />
        </Stage>
      </PageSection>
    </>
  );
}
