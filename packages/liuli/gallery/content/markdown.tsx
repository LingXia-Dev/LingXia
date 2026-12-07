// Generated from the doc file by scripts/generate.mjs; do not edit.
import { Note, Reference, Comment, Article, Picture } from '../../core/src/Markdown/Markdown.examples';
import { t } from '@lingxia/view';
import { Lead, PageSection, Stage } from '../components/Layout';
import { doc } from '../components/docText';

export function Content() {
  return (
    <>
      <Lead text={doc("Markdown.lead", "Use Markdown to show text someone wrote: a message, a note, a help page.")} bare>
        <Note />
      </Lead>
      <PageSection title={t('section.variants')}>
        <Stage caption={doc("Markdown.examples.Reference", "Inline code, a code block, a table and a quote")} bare>
          <Reference />
        </Stage>
        <Stage caption={doc("Markdown.examples.Comment", "Small, for a comment or a card")} bare>
          <Comment />
        </Stage>
        <Stage caption={doc("Markdown.examples.Article", "Footnotes, listed at the end as they are cited")} bare>
          <Article />
        </Stage>
        <Stage caption={doc("Markdown.examples.Picture", "Pictures between paragraphs; one that cannot load reads as its description")} bare>
          <Picture />
        </Stage>
      </PageSection>
    </>
  );
}
