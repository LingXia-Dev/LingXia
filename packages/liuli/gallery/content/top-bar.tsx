// Generated from the doc file by scripts/generate.mjs; do not edit.
import { Standard, Floating, WithSearch } from '../../core/src/TopBar/TopBar.examples';
import { t } from '@lingxia/view';
import { Lead, PageSection, Stage } from '../components/Layout';
import { doc } from '../components/docText';

export function Content() {
  return (
    <>
      <Lead text={doc("TopBar.lead", "Use TopBar on a page that draws its own header: a way back, its title, a search field or a filter at the middle, its actions at the end.")} bare>
        <Standard />
      </Lead>
      <PageSection title={t('section.variants')}>
        <Stage caption={doc("TopBar.examples.Floating", "Floating glass controls")} bare>
          <Floating />
        </Stage>
        <Stage caption={doc("TopBar.examples.WithSearch", "A search field at the middle")} bare>
          <WithSearch />
        </Stage>
      </PageSection>
    </>
  );
}
