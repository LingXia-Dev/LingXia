// Generated from the doc file by scripts/generate.mjs; do not edit.
import { Photos, Welcome, Looping, Rail } from '../../core/src/Carousel/Carousel.examples';
import { t } from '@lingxia/view';
import { Lead, PageSection, Stage } from '../components/Layout';
import { doc } from '../components/docText';

export function Content() {
  return (
    <>
      <Lead text={doc("Carousel.lead", "Use a carousel for a few like things to swipe through.")}>
        <Photos />
      </Lead>
      <PageSection title={t('section.variants')}>
        <Stage caption={doc("Carousel.examples.Welcome", "Content pages, with the page shared with a button")}>
          <Welcome />
        </Stage>
        <Stage caption={doc("Carousel.examples.Looping", "Buttons over the edges; past the last photo comes the first")}>
          <Looping />
        </Stage>
        <Stage caption={doc("Carousel.examples.Rail", "A rail of 160-point cards that stops on each")}>
          <Rail />
        </Stage>
      </PageSection>
    </>
  );
}
