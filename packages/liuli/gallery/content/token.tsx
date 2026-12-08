// Generated from the doc file by scripts/generate.mjs; do not edit.
import { Recipients, Filters, Labels, Sizes, StateDisabled } from '../../core/src/Token/Token.examples';
import { t } from '@lingxia/view';
import { Lead, PageSection, Stage, StageGrid } from '../components/Layout';
import { doc } from '../components/docText';

export function Content() {
  return (
    <>
      <Lead text={doc("Token.lead", "Use a token for one thing someone chose: a recipient, a tag, a filter.")}>
        <Recipients />
      </Lead>
      <PageSection title={t('section.variants')}>
        <Stage caption={doc("Token.examples.Filters", "Pressable, as filters that toggle")}>
          <Filters />
        </Stage>
        <Stage caption={doc("Token.examples.Labels", "A hue for a category: the labels on an issue")}>
          <Labels />
        </Stage>
      </PageSection>
      <PageSection title={t('section.sizes')}>
        <Stage caption={doc("Token.examples.Sizes", "Small (24) and medium (32), plain and removable")}>
          <Sizes />
        </Stage>
      </PageSection>
      <PageSection title={t('section.states')} note={t('section.statesNote')}>
        <StageGrid>
          <Stage caption={t('section.stateCaption', { title: doc("Token.examples.StateDisabled", "Disabled") })}>
            <StateDisabled />
          </Stage>
        </StageGrid>
      </PageSection>
    </>
  );
}
