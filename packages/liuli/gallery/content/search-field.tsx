// Generated from the doc file by scripts/generate.mjs; do not edit.
import { Notes, Loading, Labelled, Orders, FiltersEmpty, Sizes, StateEmpty, StateFilled, StateNothing, StateDisabled } from '../../core/src/SearchField/SearchField.examples';
import { t } from '@lingxia/view';
import { Lead, PageSection, Stage, StageGrid } from '../components/Layout';
import { doc } from '../components/docText';

export function Content() {
  return (
    <>
      <Lead text={doc("SearchField.lead", "Use a search field above a list or a catalogue, so people can narrow it by typing.")}>
        <Notes />
      </Lead>
      <PageSection title={t('section.variants')}>
        <Stage caption={doc("SearchField.examples.Loading", "A spinner in the magnifier's place while a search runs elsewhere")}>
          <Loading />
        </Stage>
        <Stage caption={doc("SearchField.examples.Labelled", "With its label shown, among other fields")}>
          <Labelled />
        </Stage>
        <Stage caption={doc("SearchField.examples.Orders", "With filters: type a status, or tap the filter button")}>
          <Orders />
        </Stage>
        <Stage caption={doc("SearchField.examples.FiltersEmpty", "With filters, none yet")}>
          <FiltersEmpty />
        </Stage>
      </PageSection>
      <PageSection title={t('section.sizes')}>
        <Stage caption={doc("SearchField.examples.Sizes", "Small, medium and large")}>
          <Sizes />
        </Stage>
      </PageSection>
      <PageSection title={t('section.states')} note={t('section.statesNote')}>
        <StageGrid stack>
          <Stage caption={t('section.stateCaption', { title: doc("SearchField.examples.StateEmpty", "Empty") })}>
            <StateEmpty />
          </Stage>
          <Stage caption={t('section.stateCaption', { title: doc("SearchField.examples.StateFilled", "With text and a result") })}>
            <StateFilled />
          </Stage>
          <Stage caption={t('section.stateCaption', { title: doc("SearchField.examples.StateNothing", "Nothing found") })}>
            <StateNothing />
          </Stage>
          <Stage caption={t('section.stateCaption', { title: doc("SearchField.examples.StateDisabled", "Disabled") })}>
            <StateDisabled />
          </Stage>
        </StageGrid>
      </PageSection>
    </>
  );
}
