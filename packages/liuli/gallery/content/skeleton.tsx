// Generated from the doc file by scripts/generate.mjs; do not edit.
import { ListLoading, Shapes, CardLoading } from '../../core/src/Skeleton/Skeleton.examples';
import { t } from '@lingxia/view';
import { Lead, PageSection, Stage } from '../components/Layout';
import { doc } from '../components/docText';

export function Content() {
  return (
    <>
      <Lead text={doc("Skeleton.lead", "Use skeletons where content is about to appear, shaped like it, so the page keeps its layout while it loads.")}>
        <ListLoading />
      </Lead>
      <PageSection title={t('section.variants')}>
        <Stage caption={doc("Skeleton.examples.Shapes", "Lines, a circle and a block")}>
          <Shapes />
        </Stage>
      </PageSection>
      <PageSection title={t('section.inContext')}>
        <Stage caption={doc("Skeleton.examples.CardLoading", "A card loading")}>
          <CardLoading />
        </Stage>
      </PageSection>
    </>
  );
}
