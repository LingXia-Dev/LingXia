// Generated from the doc file by scripts/generate.mjs; do not edit.
import { Payment, Tones, Collapsible, StateTitleOnly, StateWithMessage, StateWithAction, StateDismissible, OverList, Failure } from '../../core/src/Banner/Banner.examples';
import { t } from '@lingxia/view';
import { Lead, PageSection, Stage, StageGrid } from '../components/Layout';
import { doc } from '../components/docText';

export function Content() {
  return (
    <>
      <Lead text={doc("Banner.lead", "Use a banner to say something about the page or the account that people should act on or know.")}>
        <Payment />
      </Lead>
      <PageSection title={t('section.variants')}>
        <Stage caption={doc("Banner.examples.Tones", "Neutral, info, success, warning and danger")}>
          <Tones />
        </Stage>
        <Stage caption={doc("Banner.examples.Collapsible", "Collapsible: the title stays, the rest opens on demand")}>
          <Collapsible />
        </Stage>
      </PageSection>
      <PageSection title={t('section.states')} note={t('section.statesNote')}>
        <StageGrid stack>
          <Stage caption={t('section.stateCaption', { title: doc("Banner.examples.StateTitleOnly", "A title only") })}>
            <StateTitleOnly />
          </Stage>
          <Stage caption={t('section.stateCaption', { title: doc("Banner.examples.StateWithMessage", "With a message") })}>
            <StateWithMessage />
          </Stage>
          <Stage caption={t('section.stateCaption', { title: doc("Banner.examples.StateWithAction", "With an action") })}>
            <StateWithAction />
          </Stage>
          <Stage caption={t('section.stateCaption', { title: doc("Banner.examples.StateDismissible", "Dismissible") })}>
            <StateDismissible />
          </Stage>
        </StageGrid>
      </PageSection>
      <PageSection title={t('section.inContext')}>
        <Stage caption={doc("Banner.examples.OverList", "Above the list it is about")}>
          <OverList />
        </Stage>
        <Stage caption={doc("Banner.examples.Failure", "A failure, worded by its code")}>
          <Failure />
        </Stage>
      </PageSection>
    </>
  );
}
