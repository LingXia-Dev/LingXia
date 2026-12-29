// Generated from the doc file by scripts/generate.mjs; do not edit.
import { Hero, VariantsEveryday, VariantTonal, VariantDestructive, VariantLink, LiquidGlass, ToPage, WithIcons, Sizes, WrappedLabel, StateDefault, StateBusy, StateDisabled, StateSecondaryDisabled, DisabledWithReason, AsyncAction, Floating, LinkedGlass } from '../../core/src/Button/Button.examples';
import { t } from '@lingxia/view';
import { Lead, PageSection, Stage, StageGrid } from '../components/Layout';
import { doc } from '../components/docText';

export function Content() {
  return (
    <>
      <Lead text={doc("Button.lead", "Use a button to start an action: save, send, delete or open a dialog. Keep one primary button per view.")}>
        <Hero />
      </Lead>
      <PageSection title={t('section.variants')}>
        <Stage caption={doc("Button.examples.VariantsEveryday", "Primary for the main action, secondary and ghost for the rest")}>
          <VariantsEveryday />
        </Stage>
        <Stage caption={doc("Button.examples.VariantTonal", "A quiet filled button for a card's own action")}>
          <VariantTonal />
        </Stage>
        <Stage caption={doc("Button.examples.VariantDestructive", "Destructive, for loss")}>
          <VariantDestructive />
        </Stage>
        <Stage caption={doc("Button.examples.VariantLink", "Link, a quiet way out beside a form")}>
          <VariantLink />
        </Stage>
        <Stage caption={doc("Button.examples.LiquidGlass", "Liquid Glass, floating over rich or scrolling content")}>
          <LiquidGlass />
        </Stage>
        <Stage caption={doc("Button.examples.ToPage", "Going to a page with `to`: a link drawn as a button")}>
          <ToPage />
        </Stage>
        <Stage caption={doc("Button.examples.WithIcons", "An icon before the label for the kind of action, after it for where it leads")}>
          <WithIcons />
        </Stage>
      </PageSection>
      <PageSection title={t('section.sizes')}>
        <Stage caption={doc("Button.examples.Sizes", "Small, medium and large")}>
          <Sizes />
        </Stage>
        <Stage caption={doc("Button.examples.WrappedLabel", "A label longer than its button wraps, each line centered")}>
          <WrappedLabel />
        </Stage>
      </PageSection>
      <PageSection title={t('section.states')} note={t('section.statesNote')}>
        <StageGrid>
          <Stage caption={t('section.stateCaption', { title: doc("Button.examples.StateDefault", "Default") })}>
            <StateDefault />
          </Stage>
          <Stage caption={t('section.stateCaption', { title: doc("Button.examples.StateBusy", "While busy") })}>
            <StateBusy />
          </Stage>
          <Stage caption={t('section.stateCaption', { title: doc("Button.examples.StateDisabled", "Disabled") })}>
            <StateDisabled />
          </Stage>
          <Stage caption={t('section.stateCaption', { title: doc("Button.examples.StateSecondaryDisabled", "Disabled, secondary") })}>
            <StateSecondaryDisabled />
          </Stage>
        </StageGrid>
      </PageSection>
      <PageSection title={t('section.inContext')}>
        <Stage caption={doc("Button.examples.DisabledWithReason", "A form footer that waits for consent")}>
          <DisabledWithReason />
        </Stage>
        <Stage caption={doc("Button.examples.AsyncAction", "Waiting on a Logic action")}>
          <AsyncAction />
        </Stage>
        <Stage caption={doc("Button.examples.Floating", "Floating: one main action over content that scrolls")}>
          <Floating />
        </Stage>
        <Stage caption={doc("Button.examples.LinkedGlass", "A play icon expands into a pause button")}>
          <LinkedGlass />
        </Stage>
      </PageSection>
    </>
  );
}
