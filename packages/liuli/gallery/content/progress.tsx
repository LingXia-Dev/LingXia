// Generated from the doc file by scripts/generate.mjs; do not edit.
import { Determinate, Indeterminate, Transfer, Spinners, LoadingMessage, Tones, Goal, Ring, RingTones, SpinnerTones, Sizes, RingSizes, StateStarted, StateHalf, StateDone, StateUnknown, Compact, RingInRows } from '../../core/src/Progress/Progress.examples';
import { t } from '@lingxia/view';
import { Lead, PageSection, Stage, StageGrid } from '../components/Layout';
import { doc } from '../components/docText';

export function Content() {
  return (
    <>
      <Lead text={doc("Progress.lead", "Use a progress bar for a task that takes a while, a ring where a bar has no room, and a spinner for a short wait.")}>
        <Determinate />
      </Lead>
      <PageSection title={t('section.variants')}>
        <Stage caption={doc("Progress.examples.Indeterminate", "Amount unknown")}>
          <Indeterminate />
        </Stage>
        <Stage caption={doc("Progress.examples.Transfer", "A transfer's progress")}>
          <Transfer />
        </Stage>
        <Stage caption={doc("Progress.examples.Spinners", "Spinner, for a short wait")}>
          <Spinners />
        </Stage>
        <Stage caption={doc("Progress.examples.LoadingMessage", "With its label shown, for a panel or a page that is loading")}>
          <LoadingMessage />
        </Stage>
        <Stage caption={doc("Progress.examples.Tones", "A tone for a meter: reached, nearly full, over")}>
          <Tones />
        </Stage>
        <Stage caption={doc("Progress.examples.Goal", "A goal marked on a meter")}>
          <Goal />
        </Stage>
        <Stage caption={doc("Progress.examples.Ring", "A ring, where a bar has no room")}>
          <Ring />
        </Stage>
        <Stage caption={doc("Progress.examples.RingTones", "Rings in a tone")}>
          <RingTones />
        </Stage>
        <Stage caption={doc("Progress.examples.SpinnerTones", "Extra large over media; muted beside quiet text")}>
          <SpinnerTones />
        </Stage>
      </PageSection>
      <PageSection title={t('section.sizes')}>
        <Stage caption={doc("Progress.examples.Sizes", "Small and medium tracks")}>
          <Sizes />
        </Stage>
        <Stage caption={doc("Progress.examples.RingSizes", "Rings: small (24), medium (48) and large (80)")}>
          <RingSizes />
        </Stage>
      </PageSection>
      <PageSection title={t('section.states')} note={t('section.statesNote')}>
        <StageGrid>
          <Stage caption={t('section.stateCaption', { title: doc("Progress.examples.StateStarted", "Started") })}>
            <StateStarted />
          </Stage>
          <Stage caption={t('section.stateCaption', { title: doc("Progress.examples.StateHalf", "Halfway") })}>
            <StateHalf />
          </Stage>
          <Stage caption={t('section.stateCaption', { title: doc("Progress.examples.StateDone", "Done") })}>
            <StateDone />
          </Stage>
          <Stage caption={t('section.stateCaption', { title: doc("Progress.examples.StateUnknown", "Unknown") })}>
            <StateUnknown />
          </Stage>
        </StageGrid>
      </PageSection>
      <PageSection title={t('section.inContext')}>
        <Stage caption={doc("Progress.examples.Compact", "Thin, under its own heading")}>
          <Compact />
        </Stage>
        <Stage caption={doc("Progress.examples.RingInRows", "Uploads, each with its ring")}>
          <RingInRows />
        </Stage>
      </PageSection>
    </>
  );
}
