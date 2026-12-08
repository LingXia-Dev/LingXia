// Generated from the doc file by scripts/generate.mjs; do not edit.
import { Below, Parts, Labelled, OnWords, InSentence } from '../../core/src/Tooltip/Tooltip.examples';
import { t } from '@lingxia/view';
import { Lead, PageSection, Stage } from '../components/Layout';
import { doc } from '../components/docText';

export function Content() {
  return (
    <>
      <Lead text={doc("Tooltip.lead", "Use a tooltip to name a trigger in words; an icon button names itself. Rest a pointer on the trigger, or long-press it on a phone.")}>
        <Below />
      </Lead>
      <PageSection title={t('section.parts')}>
        <Stage caption={doc("Tooltip.examples.Parts", "The hint")} bare>
          <Parts />
        </Stage>
      </PageSection>
      <PageSection title={t('section.variants')}>
        <Stage caption={doc("Tooltip.examples.Labelled", "Off while the labels are drawn: isDisabled")}>
          <Labelled />
        </Stage>
      </PageSection>
      <PageSection title={t('section.inContext')}>
        <Stage caption={doc("Tooltip.examples.OnWords", "On words: wrapped in one plain button")}>
          <OnWords />
        </Stage>
        <Stage caption={doc("Tooltip.examples.InSentence", "On a link in a sentence")}>
          <InSentence />
        </Stage>
      </PageSection>
    </>
  );
}
