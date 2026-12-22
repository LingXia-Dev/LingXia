// Generated from the doc file by scripts/generate.mjs; do not edit.
import { Single, Accordion, Independent, Sections, WithForm, StateClosed, StateOpen } from '../../core/src/Details/Details.examples';
import { t } from '@lingxia/view';
import { Lead, PageSection, Stage, StageGrid } from '../components/Layout';
import { doc } from '../components/docText';

export function Content() {
  return (
    <>
      <Lead text={doc("Details.lead", "Use details for content some people need and most do not: an answer, advanced settings, the fine print.")} bare>
        <Single />
      </Lead>
      <PageSection title={t('section.variants')}>
        <Stage caption={doc("Details.examples.Accordion", "An accordion: one row open at a time")} bare>
          <Accordion />
        </Stage>
        <Stage caption={doc("Details.examples.Independent", "A group whose rows open on their own")} bare>
          <Independent />
        </Stage>
        <Stage caption={doc("Details.examples.Sections", "An icon and a second line on each row; the app holds which is open; one row is disabled")} bare>
          <Sections />
        </Stage>
        <Stage caption={doc("Details.examples.WithForm", "A field inside: what is typed is kept while the row is closed")} bare>
          <WithForm />
        </Stage>
      </PageSection>
      <PageSection title={t('section.states')} note={t('section.statesNote')}>
        <StageGrid>
          <Stage caption={t('section.stateCaption', { title: doc("Details.examples.StateClosed", "Closed") })}>
            <StateClosed />
          </Stage>
          <Stage caption={t('section.stateCaption', { title: doc("Details.examples.StateOpen", "Open") })}>
            <StateOpen />
          </Stage>
        </StageGrid>
      </PageSection>
    </>
  );
}
