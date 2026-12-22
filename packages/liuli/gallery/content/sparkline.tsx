// Generated from the doc file by scripts/generate.mjs; do not edit.
import { Trend, Variants, Smooth, Tones, Sizes, StateMarked, StateFlat, StateSingle, StateEmpty, Gaps, InRows } from '../../charts/src/Sparkline/Sparkline.examples';
import { t } from '@lingxia/view';
import { Lead, PageSection, Stage, StageGrid } from '../components/Layout';
import { doc } from '../components/docText';

export function Content() {
  return (
    <>
      <Lead text={doc("Sparkline.lead", "Use a sparkline beside a figure to show which way it has been going.")}>
        <Trend />
      </Lead>
      <PageSection title={t('section.variants')}>
        <Stage caption={doc("Sparkline.examples.Variants", "Line, area and bars")}>
          <Variants />
        </Stage>
        <Stage caption={doc("Sparkline.examples.Smooth", "Smooth: rounded, never past its data")}>
          <Smooth />
        </Stage>
        <Stage caption={doc("Sparkline.examples.Tones", "Tones; positive and negative are claims about the data")}>
          <Tones />
        </Stage>
      </PageSection>
      <PageSection title={t('section.sizes')}>
        <Stage caption={doc("Sparkline.examples.Sizes", "Small for rows, medium by default, large on its own")}>
          <Sizes />
        </Stage>
      </PageSection>
      <PageSection title={t('section.states')} note={t('section.statesNote')}>
        <StageGrid>
          <Stage caption={t('section.stateCaption', { title: doc("Sparkline.examples.StateMarked", "Latest value marked") })}>
            <StateMarked />
          </Stage>
          <Stage caption={t('section.stateCaption', { title: doc("Sparkline.examples.StateFlat", "No change") })}>
            <StateFlat />
          </Stage>
          <Stage caption={t('section.stateCaption', { title: doc("Sparkline.examples.StateSingle", "One value") })}>
            <StateSingle />
          </Stage>
          <Stage caption={t('section.stateCaption', { title: doc("Sparkline.examples.StateEmpty", "No values") })}>
            <StateEmpty />
          </Stage>
        </StageGrid>
      </PageSection>
      <PageSection title={t('section.inContext')}>
        <Stage caption={doc("Sparkline.examples.Gaps", "Missing readings stay gaps")}>
          <Gaps />
        </Stage>
        <Stage caption={doc("Sparkline.examples.InRows", "In list rows, between the name and the figure")}>
          <InRows />
        </Stage>
      </PageSection>
    </>
  );
}
