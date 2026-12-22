// Generated from the doc file by scripts/generate.mjs; do not edit.
import { Recent, Nested } from '../../core/src/Section/Section.examples';
import { t } from '@lingxia/view';
import { Lead, PageSection, Stage } from '../components/Layout';
import { doc } from '../components/docText';

export function Content() {
  return (
    <>
      <Lead text={doc("Section.lead", "Use a section to give a part of a page its heading.")} bare>
        <Recent />
      </Lead>
      <PageSection title={t('section.variants')}>
        <Stage caption={doc("Section.examples.Nested", "Sections inside a section, their headings a level down")} bare>
          <Nested />
        </Stage>
      </PageSection>
    </>
  );
}
