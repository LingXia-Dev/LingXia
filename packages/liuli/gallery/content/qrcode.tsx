// Generated from the doc file by scripts/generate.mjs; do not edit.
import { Join, Link, WithLogo, Sizes } from '../../core/src/QRCode/QRCode.examples';
import { t } from '@lingxia/view';
import { Lead, PageSection, Stage } from '../components/Layout';
import { doc } from '../components/docText';

export function Content() {
  return (
    <>
      <Lead text={doc("QRCode.lead", "Use a QR code to hand a link or a code to a phone held up to the screen.")}>
        <Join />
      </Lead>
      <PageSection title={t('section.variants')}>
        <Stage caption={doc("QRCode.examples.Link", "A link, with the address under it")}>
          <Link />
        </Stage>
        <Stage caption={doc("QRCode.examples.WithLogo", "With a center logo")}>
          <WithLogo />
        </Stage>
        <Stage caption={doc("QRCode.examples.Sizes", "Small, medium and large")}>
          <Sizes />
        </Stage>
      </PageSection>
    </>
  );
}
