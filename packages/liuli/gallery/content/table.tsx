// Generated from the doc file by scripts/generate.mjs; do not edit.
import { Invoices, Pressable, Totals, Sortable, SortControlled, SortStacked, Selectable, RowMenu, SelectableStacked, Loading, LoadingStacked, Scrolling, LoadMore, Members, Reorder, MembersColumns, Wide, Expandable, Tree, LazyTree, Grouped, ColumnVisibility, BulkActions, Resizable, StateEmpty, StateFailed } from '../../core/src/Table/Table.examples';
import { t } from '@lingxia/view';
import { Lead, PageSection, Stage, StageGrid } from '../components/Layout';
import { doc } from '../components/docText';

export function Content() {
  return (
    <>
      <Lead text={doc("Table.lead", "Use a table for records that share the same fields, when people compare them across rows.")} bare>
        <Invoices />
      </Lead>
      <PageSection title={t('section.variants')}>
        <Stage caption={doc("Table.examples.Pressable", "Rows that open a record, the open one selected; a cell drawn as a badge")} bare>
          <Pressable />
        </Stage>
        <Stage caption={doc("Table.examples.Totals", "Column summaries under the headings: a count and a total")} bare>
          <Totals />
        </Stage>
        <Stage caption={doc("Table.examples.Sortable", "Headings that sort the rows, a second press the other way")} bare>
          <Sortable />
        </Stage>
        <Stage caption={doc("Table.examples.SortControlled", "The order held by the page")} bare>
          <SortControlled />
        </Stage>
        <Stage caption={doc("Table.examples.SortStacked", "Stacked records, sorted from one menu")} bare>
          <SortStacked />
        </Stage>
        <Stage caption={doc("Table.examples.Selectable", "A checkbox on each row and one for all, for a bulk action")} bare>
          <Selectable />
        </Stage>
        <Stage caption={doc("Table.examples.RowMenu", "Each row's actions: a button at each row's end; a long press or secondary click opens the same menu")} bare>
          <RowMenu />
        </Stage>
        <Stage caption={doc("Table.examples.SelectableStacked", "Stacked records, each with its checkbox at the start")} bare>
          <SelectableStacked />
        </Stage>
        <Stage caption={doc("Table.examples.Loading", "Placeholder rows while the rows load")} bare>
          <Loading />
        </Stage>
        <Stage caption={doc("Table.examples.LoadingStacked", "Stacked placeholders, checkboxes in place")} bare>
          <LoadingStacked />
        </Stage>
        <Stage caption={doc("Table.examples.Scrolling", "Compact rows that scroll under the headings")} bare>
          <Scrolling />
        </Stage>
        <Stage caption={doc("Table.examples.LoadMore", "A log without a known end: more rows load as the reader reaches the last")} bare>
          <LoadMore />
        </Stage>
        <Stage caption={doc("Table.examples.Members", "Four columns: stacked where they do not fit, in columns where they do")} bare>
          <Members />
        </Stage>
        <Stage caption={doc("Table.examples.Reorder", "Rows put in order by the grip at each row's end")} bare>
          <Reorder />
        </Stage>
        <Stage caption={doc("Table.examples.MembersColumns", "The same table held in columns; on a phone its text columns are too narrow")} bare>
          <MembersColumns />
        </Stage>
        <Stage caption={doc("Table.examples.Wide", "Seven columns that scroll sideways, the checkbox and plan held at the start")} bare>
          <Wide />
        </Stage>
        <Stage caption={doc("Table.examples.Expandable", "A disclosure at each row's start shows its lines under it")} bare>
          <Expandable />
        </Stage>
        <Stage caption={doc("Table.examples.Tree", "Departments and their teams, each level set in and sorted on its own")} bare>
          <Tree />
        </Stage>
        <Stage caption={doc("Table.examples.LazyTree", "Each department fetches its teams as it opens, with a loading line until they arrive")} bare>
          <LazyTree />
        </Stage>
        <Stage caption={doc("Table.examples.Grouped", "Invoices under a heading for each status")} bare>
          <Grouped />
        </Stage>
        <Stage caption={doc("Table.examples.ColumnVisibility", "A Columns menu over the headings shows or hides the columns that can go")} bare>
          <ColumnVisibility />
        </Stage>
        <Stage caption={doc("Table.examples.BulkActions", "Check rows, then act on them from the bar that counts them")} bare>
          <BulkActions />
        </Stage>
        <Stage caption={doc("Table.examples.Resizable", "Drag a heading's end edge, or step it with the arrow keys, to widen its column")} bare>
          <Resizable />
        </Stage>
      </PageSection>
      <PageSection title={t('section.states')} note={t('section.statesNote')}>
        <StageGrid>
          <Stage caption={t('section.stateCaption', { title: doc("Table.examples.StateEmpty", "With no rows") })}>
            <StateEmpty />
          </Stage>
          <Stage caption={t('section.stateCaption', { title: doc("Table.examples.StateFailed", "Rows that could not load") })}>
            <StateFailed />
          </Stage>
        </StageGrid>
      </PageSection>
    </>
  );
}
