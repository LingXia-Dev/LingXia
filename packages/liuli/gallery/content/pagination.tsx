// Generated from the doc file by scripts/generate.mjs; do not edit.
import { Results, Pages, Compact, Jump, Narrow, Cursor, PageSize } from '../../core/src/Pagination/Pagination.examples';
import { t } from '@lingxia/view';
import { Lead, PageSection, Stage } from '../components/Layout';
import { doc } from '../components/docText';

export function Content() {
  return (
    <>
      <Lead text={doc("Pagination.lead", "Use pagination under a table or list that is shown a page at a time.")}>
        <Results />
      </Lead>
      <PageSection title={t('section.variants')}>
        <Stage caption={doc("Pagination.examples.Pages", "Page numbers: first, last, the current page and its neighbours")}>
          <Pages />
        </Stage>
        <Stage caption={doc("Pagination.examples.Compact", "The arrows and the position")}>
          <Compact />
        </Stage>
        <Stage caption={doc("Pagination.examples.Jump", "A page to type: go straight to it")}>
          <Jump />
        </Stage>
        <Stage caption={doc("Pagination.examples.Narrow", "Page numbers at 280 and 232 points: fewer neighbours, then the position")}>
          <Narrow />
        </Stage>
        <Stage caption={doc("Pagination.examples.Cursor", "A cursor: no count, Next stops where nothing follows")}>
          <Cursor />
        </Stage>
        <Stage caption={doc("Pagination.examples.PageSize", "Rows per page, keeping the first row in view")}>
          <PageSize />
        </Stage>
      </PageSection>
    </>
  );
}
