// Generated from the doc file by scripts/generate.mjs; do not edit.
import { Basic, Parts, WithMessage, Untitled } from '../../core/src/ActionSheet/ActionSheet.examples';
import { t } from '@lingxia/view';
import { Lead, PageSection, Stage } from '../components/Layout';
import { doc } from '../components/docText';

export function Content() {
  return (
    <>
      <Lead text={doc("ActionSheet.lead", "Use an action sheet to ask what to do with one thing; Cancel is always there.")}>
        <Basic />
      </Lead>
      <PageSection title={t('section.parts')}>
        <Stage caption={doc("ActionSheet.examples.Parts", "The title, the actions, then Cancel apart")} bare>
          <Parts />
        </Stage>
      </PageSection>
      <PageSection title={t('section.variants')}>
        <Stage caption={doc("ActionSheet.examples.WithMessage", "A question with its consequence spelled out")}>
          <WithMessage />
        </Stage>
        <Stage caption={doc("ActionSheet.examples.Untitled", "No drawn title")}>
          <Untitled />
        </Stage>
      </PageSection>
    </>
  );
}
