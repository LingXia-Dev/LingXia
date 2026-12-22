// Generated from the doc file by scripts/generate.mjs; do not edit.
import { Shortcuts, Hint } from '../../core/src/Kbd/Kbd.examples';
import { t } from '@lingxia/view';
import { Lead, PageSection, Stage } from '../components/Layout';
import { doc } from '../components/docText';

export function Content() {
  return (
    <>
      <Lead text={doc("Kbd.lead", "Use Kbd to show the keys of a shortcut beside the action it runs.")}>
        <Shortcuts />
      </Lead>
      <PageSection title={t('section.variants')}>
        <Stage caption={doc("Kbd.examples.Hint", "In a line of help, one size up")}>
          <Hint />
        </Stage>
      </PageSection>
    </>
  );
}
