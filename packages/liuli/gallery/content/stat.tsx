// Generated from the doc file by scripts/generate.mjs; do not edit.
import { Revenue, Plain, Tones, Sizes, StateUp, StateDown, StateFlat, StateLoading, Dashboard } from '../../charts/src/Stat/Stat.examples';
import { t } from '@lingxia/view';
import { Lead, PageSection, Stage, StageGrid } from '../components/Layout';
import { doc } from '../components/docText';

export function Content() {
  return (
    <>
      <Lead text={doc("Stat.lead", "Use a stat for a number people come back to check, with how it changed since last time.")}>
        <Revenue />
      </Lead>
      <PageSection title={t('section.variants')}>
        <Stage caption={doc("Stat.examples.Plain", "A figure alone")}>
          <Plain />
        </Stage>
        <Stage caption={doc("Stat.examples.Tones", "Down can be good news and up bad: the tone is set apart from the direction")}>
          <Tones />
        </Stage>
      </PageSection>
      <PageSection title={t('section.sizes')}>
        <Stage caption={doc("Stat.examples.Sizes", "Small for cards two to a row, medium by default")}>
          <Sizes />
        </Stage>
      </PageSection>
      <PageSection title={t('section.states')} note={t('section.statesNote')}>
        <StageGrid>
          <Stage caption={t('section.stateCaption', { title: doc("Stat.examples.StateUp", "Up") })}>
            <StateUp />
          </Stage>
          <Stage caption={t('section.stateCaption', { title: doc("Stat.examples.StateDown", "Down") })}>
            <StateDown />
          </Stage>
          <Stage caption={t('section.stateCaption', { title: doc("Stat.examples.StateFlat", "No change") })}>
            <StateFlat />
          </Stage>
          <Stage caption={t('section.stateCaption', { title: doc("Stat.examples.StateLoading", "While loading") })}>
            <StateLoading />
          </Stage>
        </StageGrid>
      </PageSection>
      <PageSection title={t('section.inContext')}>
        <Stage caption={doc("Stat.examples.Dashboard", "Four figures on a phone, two to a row")}>
          <Dashboard />
        </Stage>
      </PageSection>
    </>
  );
}
