// Generated from the doc file by scripts/generate.mjs; do not edit.
import { Lesson, Course, Attachments, Resume, Loading, Unavailable } from '../../jinshu/src/JinshuView/JinshuView.examples';
import { t } from '@lingxia/view';
import { Lead, PageSection, Stage, StageGrid } from '../components/Layout';
import { doc } from '../components/docText';

export function Content() {
  return (
    <>
      <Lead text={doc("JinshuView.lead", "Use JinshuView to show a structured document for reading: a lesson, an article, a handbook.")} bare>
        <Lesson />
      </Lead>
      <PageSection title={t('section.variants')}>
        <Stage caption={doc("JinshuView.examples.Course", "Video and audio held to a policy")} bare>
          <Course />
        </Stage>
        <Stage caption={doc("JinshuView.examples.Attachments", "Files, inline or attached")} bare>
          <Attachments />
        </Stage>
      </PageSection>
      <PageSection title={t('section.states')} note={t('section.statesNote')}>
        <StageGrid stack>
          <Stage caption={t('section.stateCaption', { title: doc("JinshuView.examples.Resume", "Continue where the reader stopped") })}>
            <Resume />
          </Stage>
          <Stage caption={t('section.stateCaption', { title: doc("JinshuView.examples.Loading", "Loading") })}>
            <Loading />
          </Stage>
          <Stage caption={t('section.stateCaption', { title: doc("JinshuView.examples.Unavailable", "Unavailable") })}>
            <Unavailable />
          </Stage>
        </StageGrid>
      </PageSection>
    </>
  );
}
