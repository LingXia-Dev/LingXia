// Generated from the doc file by scripts/generate.mjs; do not edit.
import { Countdown, Inline, SelfCounting } from '../../core/src/Timer/Timer.examples';
import { t } from '@lingxia/view';
import { Lead, PageSection, Stage } from '../components/Layout';
import { doc } from '../components/docText';

export function Content() {
  return (
    <>
      <Lead text={doc("Timer.lead", "Use a timer to show a length of time that changes: a countdown, a recording.")}>
        <Countdown />
      </Lead>
      <PageSection title={t('section.variants')}>
        <Stage caption={doc("Timer.examples.Inline", "Small and medium, in a line of text; hours appear from an hour on")}>
          <Inline />
        </Stage>
        <Stage caption={doc("Timer.examples.SelfCounting", "Counting by itself, up from a start or down to a deadline")}>
          <SelfCounting />
        </Stage>
      </PageSection>
    </>
  );
}
