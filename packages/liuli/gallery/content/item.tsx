// Generated from the doc file by scripts/generate.mjs; do not edit.
import { Navigation, WithStatus, WithFacts, WithRemove, WithStop, RightToLeft, TitledLists, Links, Selection, Values, WithControl, Destructive, Swipe, Compact, Reorder, StatePressable, StateSelected, StateDisabled, Disabled } from '../../core/src/Item/Item.examples';
import { t } from '@lingxia/view';
import { Lead, PageSection, Stage, StageGrid } from '../components/Layout';
import { doc } from '../components/docText';

export function Content() {
  return (
    <>
      <Lead text={doc("Item.lead", "Use an item for one row of a list: a setting, a message, a file.")} bare>
        <Navigation />
      </Lead>
      <PageSection title={t('section.variants')}>
        <Stage caption={doc("Item.examples.WithStatus", "A status beside the name")} bare>
          <WithStatus />
        </Stage>
        <Stage caption={doc("Item.examples.WithFacts", "Several facts under a name, each wrapping within itself")} bare>
          <WithFacts />
        </Stage>
        <Stage caption={doc("Item.examples.WithRemove", "A row with a remove button of its own")} bare>
          <WithRemove />
        </Stage>
        <Stage caption={doc("Item.examples.WithStop", "An action that ends something at once, in danger")} bare>
          <WithStop />
        </Stage>
        <Stage caption={doc("Item.examples.RightToLeft", "Right to left: the row mirrors, the action ends it on the left")} bare>
          <RightToLeft />
        </Stage>
        <Stage caption={doc("Item.examples.TitledLists", "A list title on the card's edge, as a Section heading")} bare>
          <TitledLists />
        </Stage>
        <Stage caption={doc("Item.examples.Links", "Rows that go to a page, each one link")} bare>
          <Links />
        </Stage>
        <Stage caption={doc("Item.examples.Selection", "Choosing one, the chosen row selected")} bare>
          <Selection />
        </Stage>
        <Stage caption={doc("Item.examples.Values", "Read-only, with a value at the end")} bare>
          <Values />
        </Stage>
        <Stage caption={doc("Item.examples.WithControl", "Holding its own control")} bare>
          <WithControl />
        </Stage>
        <Stage caption={doc("Item.examples.Destructive", "Destructive, for a row that deletes")} bare>
          <Destructive />
        </Stage>
        <Stage caption={doc("Item.examples.Swipe", "Drag a row aside for its actions; the list has a heading and a line under it")} bare>
          <Swipe />
        </Stage>
        <Stage caption={doc("Item.examples.Compact", "Compact rows under a heading")} bare>
          <Compact />
        </Stage>
        <Stage caption={doc("Item.examples.Reorder", "Long press a row, or drag its grip, to put it in order")} bare>
          <Reorder />
        </Stage>
      </PageSection>
      <PageSection title={t('section.states')} note={t('section.statesNote')}>
        <StageGrid>
          <Stage caption={t('section.stateCaption', { title: doc("Item.examples.StatePressable", "Pressable") })}>
            <StatePressable />
          </Stage>
          <Stage caption={t('section.stateCaption', { title: doc("Item.examples.StateSelected", "Selected") })}>
            <StateSelected />
          </Stage>
          <Stage caption={t('section.stateCaption', { title: doc("Item.examples.StateDisabled", "Disabled") })}>
            <StateDisabled />
          </Stage>
        </StageGrid>
      </PageSection>
      <PageSection title={t('section.inContext')}>
        <Stage caption={doc("Item.examples.Disabled", "Disabled, with the reason")} bare>
          <Disabled />
        </Stage>
      </PageSection>
    </>
  );
}
