// Generated from the doc file by scripts/generate.mjs; do not edit.
import { Basic, Shortcuts, ShortcutsRtl, More, Value, Checkable, Grouped, Submenu, Repeatable, EveryRow, Controlled, Context, ContextSubmenu, Sizes, StateEnabled, StateDisabled, StateMixed, InList, InSentence } from '../../core/src/Menu/Menu.examples';
import { t } from '@lingxia/view';
import { Lead, PageSection, Stage, StageGrid } from '../components/Layout';
import { doc } from '../components/docText';

export function Content() {
  return (
    <>
      <Lead text={doc("Menu.lead", "Use a menu for a short list of actions that do not need to stay on screen, or as a shortcut to the actions for one thing.")}>
        <Basic />
      </Lead>
      <PageSection title={t('section.variants')}>
        <Stage caption={doc("Menu.examples.Shortcuts", "Shortcuts at the trailing edge, muted")}>
          <Shortcuts />
        </Stage>
        <Stage caption={doc("Menu.examples.ShortcutsRtl", "Right to left: the shortcuts mirror to the left edge")}>
          <ShortcutsRtl />
        </Stage>
        <Stage caption={doc("Menu.examples.More", "Icon only, at the end of a row")}>
          <More />
        </Stage>
        <Stage caption={doc("Menu.examples.Value", "Showing the current choice")}>
          <Value />
        </Stage>
        <Stage caption={doc("Menu.examples.Checkable", "Checkbox and radio rows")}>
          <Checkable />
        </Stage>
        <Stage caption={doc("Menu.examples.Grouped", "Named groups, for a menu with more than one kind of row")}>
          <Grouped />
        </Stage>
        <Stage caption={doc("Menu.examples.Submenu", "A submenu at the side of its row, with one of its own")}>
          <Submenu />
        </Stage>
        <Stage caption={doc("Menu.examples.Repeatable", "Rows that keep the menu open while a value beside it changes")}>
          <Repeatable />
        </Stage>
        <Stage caption={doc("Menu.examples.EveryRow", "A link row, a submenu, a group and dividers")}>
          <EveryRow />
        </Stage>
        <Stage caption={doc("Menu.examples.Controlled", "Opened from code, under its trigger")}>
          <Controlled />
        </Stage>
        <Stage caption={doc("Menu.examples.Context", "Hold a row, or click it with the secondary button")}>
          <Context />
        </Stage>
        <Stage caption={doc("Menu.examples.ContextSubmenu", "A submenu that takes the docked sheet")}>
          <ContextSubmenu />
        </Stage>
      </PageSection>
      <PageSection title={t('section.sizes')}>
        <Stage caption={doc("Menu.examples.Sizes", "Small, medium and large triggers")}>
          <Sizes />
        </Stage>
      </PageSection>
      <PageSection title={t('section.states')} note={t('section.statesNote')}>
        <StageGrid>
          <Stage caption={t('section.stateCaption', { title: doc("Menu.examples.StateEnabled", "Default") })}>
            <StateEnabled />
          </Stage>
          <Stage caption={t('section.stateCaption', { title: doc("Menu.examples.StateDisabled", "Disabled") })}>
            <StateDisabled />
          </Stage>
          <Stage caption={t('section.stateCaption', { title: doc("Menu.examples.StateMixed", "Mixed: a row for a set, partly on") })}>
            <StateMixed />
          </Stage>
        </StageGrid>
      </PageSection>
      <PageSection title={t('section.inContext')}>
        <Stage caption={doc("Menu.examples.InList", "A menu on every row")}>
          <InList />
        </Stage>
        <Stage caption={doc("Menu.examples.InSentence", "On a link in a sentence")}>
          <InSentence />
        </Stage>
      </PageSection>
    </>
  );
}
