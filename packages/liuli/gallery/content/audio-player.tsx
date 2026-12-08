// Generated from the doc file by scripts/generate.mjs; do not edit.
import { Playing, Podcast, VoiceMessage, Failed } from '../../core/src/AudioPlayer/AudioPlayer.examples';
import { t } from '@lingxia/view';
import { Lead, PageSection, Stage } from '../components/Layout';
import { doc } from '../components/docText';

export function Content() {
  return (
    <>
      <Lead text={doc("AudioPlayer.lead", "Use AudioPlayer to draw an lx.audio player: Logic plays, the page shows where it is and calls back.")}>
        <Playing />
      </Lead>
      <PageSection title={t('section.variants')}>
        <Stage caption={doc("AudioPlayer.examples.Podcast", "A podcast with chapters")}>
          <Podcast />
        </Stage>
        <Stage caption={doc("AudioPlayer.examples.VoiceMessage", "One line")}>
          <VoiceMessage />
        </Stage>
        <Stage caption={doc("AudioPlayer.examples.Failed", "Failed")}>
          <Failed />
        </Stage>
      </PageSection>
    </>
  );
}
