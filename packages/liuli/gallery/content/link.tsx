// Generated from the doc file by scripts/generate.mjs; do not edit.
import { InSentence, InBody, ToWebsite, Disabled } from '../../core/src/Link/Link.examples';
import { t } from '@lingxia/view';
import { Lead, PageSection, Stage, StageGrid } from '../components/Layout';
import { doc } from '../components/docText';

export function Content() {
  return (
    <>
      <Lead text={doc("Link.lead", "Use a link for words in a sentence that lead to another page.")}>
        <InSentence />
      </Lead>
      <PageSection title={t('section.variants')}>
        <Stage caption={doc("Link.examples.InBody", "At the size of the text around it")}>
          <InBody />
        </Stage>
        <Stage caption={doc("Link.examples.ToWebsite", "To a website: an arrow after the words")}>
          <ToWebsite />
        </Stage>
      </PageSection>
      <PageSection title={t('section.states')} note={t('section.statesNote')}>
        <StageGrid stack>
          <Stage caption={t('section.stateCaption', { title: doc("Link.examples.Disabled", "Disabled") })}>
            <Disabled />
          </Stage>
        </StageGrid>
      </PageSection>
    </>
  );
}
