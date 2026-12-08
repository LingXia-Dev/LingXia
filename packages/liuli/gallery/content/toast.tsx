// Generated from the doc file by scripts/generate.mjs; do not edit.
import { Archive, Tones, Progress, Faces } from '../../core/src/Toast/Toast.examples';
import { t } from '@lingxia/view';
import { Lead, PageSection, Stage } from '../components/Layout';
import { doc } from '../components/docText';

export function Content() {
  return (
    <>
      <Lead text={doc("Toast.lead", "Use a toast to confirm an action that worked, or to offer to undo it.")}>
        <Archive />
      </Lead>
      <PageSection title={t('section.variants')}>
        <Stage caption={doc("Toast.examples.Tones", "Info, success, warning and danger, one at a time")}>
          <Tones />
        </Stage>
        <Stage caption={doc("Toast.examples.Progress", "A count updated in place, busy until done")}>
          <Progress />
        </Stage>
        <Stage caption={doc("Toast.examples.Faces", "A message, success, busy, with Undo, and danger with Retry")}>
          <Faces />
        </Stage>
      </PageSection>
    </>
  );
}
