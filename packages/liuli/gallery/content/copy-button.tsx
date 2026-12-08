// Generated from the doc file by scripts/generate.mjs; do not edit.
import { InviteLink, Inline } from '../../core/src/CopyButton/CopyButton.examples';
import { t } from '@lingxia/view';
import { Lead, PageSection, Stage } from '../components/Layout';
import { doc } from '../components/docText';

export function Content() {
  return (
    <>
      <Lead text={doc("CopyButton.lead", "Use a copy button beside text people will paste somewhere else: a link, a code, an address.")}>
        <InviteLink />
      </Lead>
      <PageSection title={t('section.variants')}>
        <Stage caption={doc("CopyButton.examples.Inline", "An icon button beside a value")}>
          <Inline />
        </Stage>
      </PageSection>
    </>
  );
}
