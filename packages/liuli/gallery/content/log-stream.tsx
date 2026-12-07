// Generated from the doc file by scripts/generate.mjs; do not edit.
import { Live, Plain, Empty } from '../../core/src/LogStream/LogStream.examples';
import { t } from '@lingxia/view';
import { Lead, PageSection, Stage } from '../components/Layout';
import { doc } from '../components/docText';

export function Content() {
  return (
    <>
      <Lead text={doc("LogStream.lead", "Use a log stream to show what a program writes while it runs.")}>
        <Live />
      </Lead>
      <PageSection title={t('section.variants')}>
        <Stage caption={doc("LogStream.examples.Plain", "Without the toolbar or times")}>
          <Plain />
        </Stage>
        <Stage caption={doc("LogStream.examples.Empty", "Nothing logged yet")}>
          <Empty />
        </Stage>
      </PageSection>
    </>
  );
}
