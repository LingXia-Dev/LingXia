// Generated from the doc file by scripts/generate.mjs; do not edit.
import { Recipients, Tags, Topics, Empty, StateDisabled } from '../../core/src/Tokenizer/Tokenizer.examples';
import { t } from '@lingxia/view';
import { Lead, PageSection, Stage } from '../components/Layout';
import { doc } from '../components/docText';

export function Content() {
  return (
    <>
      <Lead text={doc("Tokenizer.lead", "Use a tokenizer to enter several words of the user's own.")}>
        <Recipients />
      </Lead>
      <PageSection title={t('section.variants')}>
        <Stage caption={doc("Tokenizer.examples.Tags", "Free tags, in the small size")}>
          <Tags />
        </Stage>
        <Stage caption={doc("Tokenizer.examples.Topics", "Suggestions while typing, five at most, cleared at once")}>
          <Topics />
        </Stage>
        <Stage caption={doc("Tokenizer.examples.Empty", "Empty and required, with an error")}>
          <Empty />
        </Stage>
        <Stage caption={doc("Tokenizer.examples.StateDisabled", "Disabled, with the reason")}>
          <StateDisabled />
        </Stage>
      </PageSection>
    </>
  );
}
