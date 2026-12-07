// Generated from the doc file by scripts/generate.mjs; do not edit.
import { OnThisPage, Progress } from '../../core/src/Outline/Outline.examples';
import { t } from '@lingxia/view';
import { Lead, PageSection, Stage } from '../components/Layout';
import { doc } from '../components/docText';

export function Content() {
  return (
    <>
      <Lead text={doc("Outline.lead", "Use an outline to let people see a long page's sections and move between them.")} bare>
        <OnThisPage />
      </Lead>
      <PageSection title={t('section.variants')}>
        <Stage caption={doc("Outline.examples.Progress", "Each section done, in progress or locked")} bare>
          <Progress />
        </Stage>
      </PageSection>
    </>
  );
}
