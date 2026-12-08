// Generated from the doc file by scripts/generate.mjs; do not edit.
import { Draft, AskAgent, ReadOnly } from '../../jinshu/src/JinshuEditor/JinshuEditor.examples';
import { t } from '@lingxia/view';
import { Lead, PageSection, Stage } from '../components/Layout';
import { doc } from '../components/docText';

export function Content() {
  return (
    <>
      <Lead text={doc("JinshuEditor.lead", "Use JinshuEditor to let people, and the app's agent, edit a structured document in place.")} bare>
        <Draft />
      </Lead>
      <PageSection title={t('section.variants')}>
        <Stage caption={doc("JinshuEditor.examples.AskAgent", "Handing blocks to the app's agent")} bare>
          <AskAgent />
        </Stage>
        <Stage caption={doc("JinshuEditor.examples.ReadOnly", "Read-only")} bare>
          <ReadOnly />
        </Stage>
      </PageSection>
    </>
  );
}
