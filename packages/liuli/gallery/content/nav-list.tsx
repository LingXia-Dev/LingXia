// Generated from the doc file by scripts/generate.mjs; do not edit.
import { Sidebar, Icons, Closed, Rail } from '../../core/src/NavList/NavList.examples';
import { t } from '@lingxia/view';
import { Lead, PageSection, Stage } from '../components/Layout';
import { doc } from '../components/docText';

export function Content() {
  return (
    <>
      <Lead text={doc("NavList.lead", "Use a nav list for the column of places beside a workspace.")}>
        <Sidebar />
      </Lead>
      <PageSection title={t('section.variants')}>
        <Stage caption={doc("NavList.examples.Icons", "Rows that lead with an icon")}>
          <Icons />
        </Stage>
        <Stage caption={doc("NavList.examples.Closed", "A section that starts closed")}>
          <Closed />
        </Stage>
        <Stage caption={doc("NavList.examples.Rail", "A sidebar that folds to a rail of icons; its header and footer stay put")}>
          <Rail />
        </Stage>
      </PageSection>
    </>
  );
}
