// Generated from the doc file by scripts/generate.mjs; do not edit.
import { Thread, Resolved, Pins } from '../../core/src/CommentThread/CommentThread.examples';
import { t } from '@lingxia/view';
import { Lead, PageSection, Stage } from '../components/Layout';
import { doc } from '../components/docText';

export function Content() {
  return (
    <>
      <Lead text={doc("CommentThread.lead", "Use a comment thread for a discussion on one thing that is settled and put away.")}>
        <Thread />
      </Lead>
      <PageSection title={t('section.variants')}>
        <Stage caption={doc("CommentThread.examples.Resolved", "Resolved: folded, with a way to reopen")}>
          <Resolved />
        </Stage>
        <Stage caption={doc("CommentThread.examples.Pins", "Pins on a picture, each opening its thread")}>
          <Pins />
        </Stage>
      </PageSection>
    </>
  );
}
