// Generated from the doc file by scripts/generate.mjs; do not edit.
import { Volume, Stepped, Range, InList, Marks, Vertical, VerticalRange, SaveOnRelease, Sizes, StateDefault, StateDisabled, DisabledWithReason, Position } from '../../core/src/Slider/Slider.examples';
import { t } from '@lingxia/view';
import { Lead, PageSection, Stage, StageGrid } from '../components/Layout';
import { doc } from '../components/docText';

export function Content() {
  return (
    <>
      <Lead text={doc("Slider.lead", "Use a slider when the value is easier to feel than to type: a volume, a size, a place in a recording.")}>
        <Volume />
      </Lead>
      <PageSection title={t('section.variants')}>
        <Stage caption={doc("Slider.examples.Stepped", "Whole steps, named in words")}>
          <Stepped />
        </Stage>
        <Stage caption={doc("Slider.examples.Range", "A range: two thumbs that stop at each other, each with its own name")}>
          <Range />
        </Stage>
        <Stage caption={doc("Slider.examples.InList", "As a row in a list, beside Item rows")}>
          <InList />
        </Stage>
        <Stage caption={doc("Slider.examples.Marks", "Marks: ticks under the track, labelled where it helps")}>
          <Marks />
        </Stage>
        <Stage caption={doc("Slider.examples.Vertical", "Vertical: faders that run up from their minimum")}>
          <Vertical />
        </Stage>
        <Stage caption={doc("Slider.examples.VerticalRange", "A vertical range: the bottom thumb is the lower end")}>
          <VerticalRange />
        </Stage>
        <Stage caption={doc("Slider.examples.SaveOnRelease", "Saving once, when the drag ends")}>
          <SaveOnRelease />
        </Stage>
      </PageSection>
      <PageSection title={t('section.sizes')}>
        <Stage caption={doc("Slider.examples.Sizes", "Small for dense rows and media, medium by default")}>
          <Sizes />
        </Stage>
      </PageSection>
      <PageSection title={t('section.states')} note={t('section.statesNote')}>
        <StageGrid>
          <Stage caption={t('section.stateCaption', { title: doc("Slider.examples.StateDefault", "Default") })}>
            <StateDefault />
          </Stage>
          <Stage caption={t('section.stateCaption', { title: doc("Slider.examples.StateDisabled", "Disabled") })}>
            <StateDisabled />
          </Stage>
          <Stage caption={t('section.stateCaption', { title: doc("Slider.examples.DisabledWithReason", "Disabled, with the reason in place of the help text") })}>
            <DisabledWithReason />
          </Stage>
        </StageGrid>
      </PageSection>
      <PageSection title={t('section.inContext')}>
        <Stage caption={doc("Slider.examples.Position", "A position in a recording, with what has loaded")}>
          <Position />
        </Stage>
      </PageSection>
    </>
  );
}
