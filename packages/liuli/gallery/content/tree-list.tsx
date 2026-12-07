// Generated from the doc file by scripts/generate.mjs; do not edit.
import { Folders, Outline, Guides, Described, People } from '../../core/src/TreeList/TreeList.examples';
import { t } from '@lingxia/view';
import { Lead, PageSection, Stage } from '../components/Layout';
import { doc } from '../components/docText';

export function Content() {
  return (
    <>
      <Lead text={doc("TreeList.lead", "Use a tree for things inside things: folders, an outline.")}>
        <Folders />
      </Lead>
      <PageSection title={t('section.variants')}>
        <Stage caption={doc("TreeList.examples.Outline", "Without icons, three levels deep")}>
          <Outline />
        </Stage>
        <Stage caption={doc("TreeList.examples.Guides", "A hairline down each open branch")}>
          <Guides />
        </Stage>
        <Stage caption={doc("TreeList.examples.Described", "A second line, a status and a button at the end")}>
          <Described />
        </Stage>
        <Stage caption={doc("TreeList.examples.People", "Compact, an avatar before each name")}>
          <People />
        </Stage>
      </PageSection>
    </>
  );
}
