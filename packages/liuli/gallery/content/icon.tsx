// Generated from the doc file by scripts/generate.mjs; do not edit.
import { Common, Filled, Colours, Labelled, Mirrored, Custom, Sizes, Inline, Everything } from '../../core/src/Icon/Icon.examples';
import { t } from '@lingxia/view';
import { Lead, PageSection, Stage } from '../components/Layout';
import { doc } from '../components/docText';

export function Content() {
  return (
    <>
      <Lead text={doc("Icon.lead", "Use an icon to make an action or a kind of thing quick to spot, beside the word that names it.")}>
        <Common />
      </Lead>
      <PageSection title={t('section.variants')}>
        <Stage caption={doc("Icon.examples.Filled", "Closed shapes, filled")}>
          <Filled />
        </Stage>
        <Stage caption={doc("Icon.examples.Colours", "An icon takes the colour of the text around it")}>
          <Colours />
        </Stage>
        <Stage caption={doc("Icon.examples.Labelled", "Alone, it needs a label; beside text that says the same, it stays silent")}>
          <Labelled />
        </Stage>
        <Stage caption={doc("Icon.examples.Mirrored", "Left to right above, right to left below: the first three turn round, the search glass does not")}>
          <Mirrored />
        </Stage>
        <Stage caption={doc("Icon.examples.Custom", "An icon of your own, the default close, then a set that redraws close and keeps the rest")}>
          <Custom />
        </Stage>
      </PageSection>
      <PageSection title={t('section.sizes')}>
        <Stage caption={doc("Icon.examples.Sizes", "16, 20 and 24")}>
          <Sizes />
        </Stage>
        <Stage caption={doc("Icon.examples.Inline", "Inline: the size of the text around it, in a title and in a footnote")}>
          <Inline />
        </Stage>
      </PageSection>
      <PageSection title={t('section.inContext')}>
        <Stage caption={doc("Icon.examples.Everything", "The whole set, by name")}>
          <Everything />
        </Stage>
      </PageSection>
    </>
  );
}
