// Generated from the doc file by scripts/generate.mjs; do not edit.
import { Documents, Empty, StateDisabled } from '../../core/src/FileInput/FileInput.examples';
import { t } from '@lingxia/view';
import { Lead, PageSection, Stage } from '../components/Layout';
import { doc } from '../components/docText';

export function Content() {
  return (
    <>
      <Lead text={doc("FileInput.lead", "Use a file input to collect files with a form.")}>
        <Documents />
      </Lead>
      <PageSection title={t('section.variants')}>
        <Stage caption={doc("FileInput.examples.Empty", "Empty and required, with an error")}>
          <Empty />
        </Stage>
        <Stage caption={doc("FileInput.examples.StateDisabled", "Disabled, with the reason")}>
          <StateDisabled />
        </Stage>
      </PageSection>
    </>
  );
}
