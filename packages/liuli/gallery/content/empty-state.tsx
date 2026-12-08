// Generated from the doc file by scripts/generate.mjs; do not edit.
import { FirstRun, NoResults, Sizes, StateTitleOnly, StateWithPicture, StateWithAction, InCard } from '../../core/src/EmptyState/EmptyState.examples';
import { t } from '@lingxia/view';
import { Lead, PageSection, Stage, StageGrid } from '../components/Layout';
import { doc } from '../components/docText';

export function Content() {
  return (
    <>
      <Lead text={doc("EmptyState.lead", "Use an empty state when a list or page has nothing to show yet, to say why and offer the way forward.")}>
        <FirstRun />
      </Lead>
      <PageSection title={t('section.variants')}>
        <Stage caption={doc("EmptyState.examples.NoResults", "No results, with a way back")}>
          <NoResults />
        </Stage>
      </PageSection>
      <PageSection title={t('section.sizes')}>
        <Stage caption={doc("EmptyState.examples.Sizes", "Small for a card or list, medium for a page")}>
          <Sizes />
        </Stage>
      </PageSection>
      <PageSection title={t('section.states')} note={t('section.statesNote')}>
        <StageGrid>
          <Stage caption={t('section.stateCaption', { title: doc("EmptyState.examples.StateTitleOnly", "A title only") })}>
            <StateTitleOnly />
          </Stage>
          <Stage caption={t('section.stateCaption', { title: doc("EmptyState.examples.StateWithPicture", "With a picture") })}>
            <StateWithPicture />
          </Stage>
          <Stage caption={t('section.stateCaption', { title: doc("EmptyState.examples.StateWithAction", "With an action") })}>
            <StateWithAction />
          </Stage>
        </StageGrid>
      </PageSection>
      <PageSection title={t('section.inContext')}>
        <Stage caption={doc("EmptyState.examples.InCard", "Inside a card")}>
          <InCard />
        </Stage>
      </PageSection>
    </>
  );
}
