// Generated from the doc file by scripts/generate.mjs; do not edit.
import { Path, Deep, Pages, Narrow, Siblings } from '../../core/src/Breadcrumb/Breadcrumb.examples';
import { t } from '@lingxia/view';
import { Lead, PageSection, Stage } from '../components/Layout';
import { doc } from '../components/docText';

export function Content() {
  return (
    <>
      <Lead text={doc("Breadcrumb.lead", "Use a breadcrumb to show where a page sits in a hierarchy and to go back up it.")}>
        <Path />
      </Lead>
      <PageSection title={t('section.variants')}>
        <Stage caption={doc("Breadcrumb.examples.Deep", "Six levels: the middle three fold into a menu")}>
          <Deep />
        </Stage>
        <Stage caption={doc("Breadcrumb.examples.Pages", "Levels that are pages of the app, as links")}>
          <Pages />
        </Stage>
        <Stage caption={doc("Breadcrumb.examples.Narrow", "Too wide for its column: the middle levels fold, and open out given the room")}>
          <Narrow />
        </Stage>
        <Stage caption={doc("Breadcrumb.examples.Siblings", "A workspace and a branch, each switched from a menu after its name, the current one checked")}>
          <Siblings />
        </Stage>
      </PageSection>
    </>
  );
}
