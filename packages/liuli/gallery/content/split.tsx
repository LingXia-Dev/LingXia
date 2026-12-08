// Generated from the doc file by scripts/generate.mjs; do not edit.
import { LiveStreamSplit, DocumentSheetSplit } from '../../core/src/Split/Split.examples';
import { t } from '@lingxia/view';
import { Lead, PageSection, Stage } from '../components/Layout';
import { doc } from '../components/docText';

export function Content() {
  return (
    <>
      <Lead text={doc("Split.lead", "Use Split for the main content and a companion beside it: side by side on a wide screen, one above the other on a half-open fold, stacked or in a sheet on a phone.")} bare>
        <LiveStreamSplit />
      </Lead>
      <PageSection title={t('section.variants')}>
        <Stage caption={doc("Split.examples.DocumentSheetSplit", "Comments in a sheet on a phone")} bare>
          <DocumentSheetSplit />
        </Stage>
      </PageSection>
    </>
  );
}
