// Generated from the doc file by scripts/generate.mjs; do not edit.
import { Standard, UnderThePicture, Captions, Unreachable } from '../../core/src/VideoPlayer/VideoPlayer.examples';
import { t } from '@lingxia/view';
import { Lead, PageSection, Stage } from '../components/Layout';
import { doc } from '../components/docText';

export function Content() {
  return (
    <>
      <Lead text={doc("VideoPlayer.lead", "Use VideoPlayer to show a video with standard controls.")} bare>
        <Standard />
      </Lead>
      <PageSection title={t('section.variants')}>
        <Stage caption={doc("VideoPlayer.examples.UnderThePicture", "Controls under the picture")} bare>
          <UnderThePicture />
        </Stage>
        <Stage caption={doc("VideoPlayer.examples.Captions", "Captions over the picture")} bare>
          <Captions />
        </Stage>
        <Stage caption={doc("VideoPlayer.examples.Unreachable", "A source that cannot be reached, with Retry")} bare>
          <Unreachable />
        </Stage>
      </PageSection>
    </>
  );
}
