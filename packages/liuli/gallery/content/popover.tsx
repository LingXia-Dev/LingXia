// Generated from the doc file by scripts/generate.mjs; do not edit.
import { ViewOptions, Parts, Share, Beside, Rename, TextSize, Person, Term, InSentence } from '../../core/src/Popover/Popover.examples';
import { t } from '@lingxia/view';
import { Lead, PageSection, Stage } from '../components/Layout';
import { doc } from '../components/docText';

export function Content() {
  return (
    <>
      <Lead text={doc("Popover.lead", "Use a popover for a few controls or lines that belong to the button that opens them.")}>
        <ViewOptions />
      </Lead>
      <PageSection title={t('section.parts')}>
        <Stage caption={doc("Popover.examples.Parts", "The trigger, then the panel with its title")} bare>
          <Parts />
        </Stage>
      </PageSection>
      <PageSection title={t('section.variants')}>
        <Stage caption={doc("Popover.examples.Share", "Above, lined up with the trigger's end")}>
          <Share />
        </Stage>
        <Stage caption={doc("Popover.examples.Beside", "At the side of the trigger; it flips or drops below when there is no room")}>
          <Beside />
        </Stage>
        <Stage caption={doc("Popover.examples.Rename", "A short form: modal, with a close button")}>
          <Rename />
        </Stage>
        <Stage caption={doc("Popover.examples.TextSize", "Opening on its slider, past a reset button")}>
          <TextSize />
        </Stage>
        <Stage caption={doc("Popover.examples.Person", "Shown on interest: who a name is")}>
          <Person />
        </Stage>
        <Stage caption={doc("Popover.examples.Term", "Shown on interest, beside a term in small text")}>
          <Term />
        </Stage>
      </PageSection>
      <PageSection title={t('section.inContext')}>
        <Stage caption={doc("Popover.examples.InSentence", "On a link in a sentence")}>
          <InSentence />
        </Stage>
      </PageSection>
    </>
  );
}
