// Generated from the doc file by scripts/generate.mjs; do not edit.
import { Actions, Attached, IconsAttached, Vertical, Overflow, LiquidGlass, Sizes, StateDisabled, Toolbar } from '../../core/src/ButtonGroup/ButtonGroup.examples';
import { t } from '@lingxia/view';
import { Lead, PageSection, Stage, StageGrid } from '../components/Layout';
import { doc } from '../components/docText';

export function Content() {
  return (
    <>
      <Lead text={doc("ButtonGroup.lead", "Use a button group for actions on the same thing, so they read and are reached as one set.")}>
        <Actions />
      </Lead>
      <PageSection title={t('section.variants')}>
        <Stage caption={doc("ButtonGroup.examples.Attached", "Attached: actions of one kind share edges")}>
          <Attached />
        </Stage>
        <Stage caption={doc("ButtonGroup.examples.IconsAttached", "Attached icon buttons")}>
          <IconsAttached />
        </Stage>
        <Stage caption={doc("ButtonGroup.examples.Vertical", "Stacked and attached: one shape, each button as wide as the widest")}>
          <Vertical />
        </Stage>
        <Stage caption={doc("ButtonGroup.examples.Overflow", "Kept to one line: what does not fit moves into a More menu")}>
          <Overflow />
        </Stage>
        <Stage caption={doc("ButtonGroup.examples.LiquidGlass", "Liquid Glass: floating buttons over rich content")}>
          <LiquidGlass />
        </Stage>
      </PageSection>
      <PageSection title={t('section.sizes')}>
        <Stage caption={doc("ButtonGroup.examples.Sizes", "The group sets the size of its buttons")}>
          <Sizes />
        </Stage>
      </PageSection>
      <PageSection title={t('section.states')} note={t('section.statesNote')}>
        <StageGrid>
          <Stage caption={t('section.stateCaption', { title: doc("ButtonGroup.examples.StateDisabled", "Disabled, all at once") })}>
            <StateDisabled />
          </Stage>
        </StageGrid>
      </PageSection>
      <PageSection title={t('section.inContext')}>
        <Stage caption={doc("ButtonGroup.examples.Toolbar", "A toolbar: clusters split by a hairline, the labeled action in the end lane")}>
          <Toolbar />
        </Stage>
      </PageSection>
    </>
  );
}
