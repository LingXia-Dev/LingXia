// Generated from the doc file by scripts/generate.mjs; do not edit.
import { ExpandableSheet, FullScreenWithActions } from '../../core/src/WebView/WebView.examples';
import { t } from '@lingxia/view';
import { Lead, PageSection, Stage } from '../components/Layout';
import { doc } from '../components/docText';

export function Content() {
  return (
    <>
      <Lead text={doc("WebView.lead", "Use WebView to embed a web page or map inline and expand it into a sheet or full screen without reloading.")} bare>
        <ExpandableSheet />
      </Lead>
      <PageSection title={t('section.variants')}>
        <Stage caption={doc("WebView.examples.FullScreenWithActions", "Full-screen expansion with a footer action")} bare>
          <FullScreenWithActions />
        </Stage>
      </PageSection>
    </>
  );
}
