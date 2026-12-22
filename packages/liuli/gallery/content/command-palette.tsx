// Generated from the doc file by scripts/generate.mjs; do not edit.
import { Commands, Inline } from '../../core/src/CommandPalette/CommandPalette.examples';
import { t } from '@lingxia/view';
import { Lead, PageSection, Stage } from '../components/Layout';
import { doc } from '../components/docText';

export function Content() {
  return (
    <>
      <Lead text={doc("CommandPalette.lead", "Use a command palette to reach any command or place by typing.")}>
        <Commands />
      </Lead>
      <PageSection title={t('section.variants')}>
        <Stage caption={doc("CommandPalette.examples.Inline", "In the page: faces, a status, words before anything is typed")}>
          <Inline />
        </Stage>
      </PageSection>
    </>
  );
}
