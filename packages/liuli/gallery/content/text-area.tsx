// Generated from the doc file by scripts/generate.mjs; do not edit.
import { Bound, Reply, Counted, CheckedOnLeave, Sizes, StateEmpty, StateFilled, StateInvalid, StateDisabled, ReadOnly, Invalid } from '../../core/src/TextArea/TextArea.examples';
import { t } from '@lingxia/view';
import { Lead, PageSection, Stage, StageGrid } from '../components/Layout';
import { doc } from '../components/docText';

export function Content() {
  return (
    <>
      <Lead text={doc("TextArea.lead", "Use a text area when the answer may run to several lines: a note, a comment, a reply.")}>
        <Bound />
      </Lead>
      <PageSection title={t('section.variants')}>
        <Stage caption={doc("TextArea.examples.Reply", "A reply box that sends on Return")}>
          <Reply />
        </Stage>
        <Stage caption={doc("TextArea.examples.Counted", "A character count against the limit")}>
          <Counted />
        </Stage>
        <Stage caption={doc("TextArea.examples.CheckedOnLeave", "Checked when the writer leaves it")}>
          <CheckedOnLeave />
        </Stage>
      </PageSection>
      <PageSection title={t('section.sizes')}>
        <Stage caption={doc("TextArea.examples.Sizes", "Small, medium and large")}>
          <Sizes />
        </Stage>
      </PageSection>
      <PageSection title={t('section.states')} note={t('section.statesNote')}>
        <StageGrid>
          <Stage caption={t('section.stateCaption', { title: doc("TextArea.examples.StateEmpty", "Empty") })}>
            <StateEmpty />
          </Stage>
          <Stage caption={t('section.stateCaption', { title: doc("TextArea.examples.StateFilled", "Filled") })}>
            <StateFilled />
          </Stage>
          <Stage caption={t('section.stateCaption', { title: doc("TextArea.examples.StateInvalid", "Invalid") })}>
            <StateInvalid />
          </Stage>
          <Stage caption={t('section.stateCaption', { title: doc("TextArea.examples.StateDisabled", "Disabled") })}>
            <StateDisabled />
          </Stage>
          <Stage caption={t('section.stateCaption', { title: doc("TextArea.examples.ReadOnly", "Read-only") })}>
            <ReadOnly />
          </Stage>
        </StageGrid>
      </PageSection>
      <PageSection title={t('section.inContext')}>
        <Stage caption={doc("TextArea.examples.Invalid", "Required, with an error")}>
          <Invalid />
        </Stage>
      </PageSection>
    </>
  );
}
