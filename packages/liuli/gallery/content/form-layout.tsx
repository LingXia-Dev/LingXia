// Generated from the doc file by scripts/generate.mjs; do not edit.
import { Address, Profile, Settings } from '../../core/src/FormLayout/FormLayout.examples';
import { t } from '@lingxia/view';
import { Lead, PageSection, Stage } from '../components/Layout';
import { doc } from '../components/docText';

export function Content() {
  return (
    <>
      <Lead text={doc("FormLayout.lead", "Use a form layout to set a form's fields at one rhythm and put its buttons after them.")}>
        <Address />
      </Lead>
      <PageSection title={t('section.variants')}>
        <Stage caption={doc("FormLayout.examples.Profile", "Where most fields are optional, the required one is starred")}>
          <Profile />
        </Stage>
        <Stage caption={doc("FormLayout.examples.Settings", "Labels beside their controls, where there is room")}>
          <Settings />
        </Stage>
      </PageSection>
    </>
  );
}
