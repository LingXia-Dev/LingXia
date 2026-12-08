// Generated from the doc file by scripts/generate.mjs; do not edit.
import { Delivery, Plans, Divided, Plain, Inline, Sizes, StateDefault, StateInvalid, StateDisabledOption, StateDisabled, Required } from '../../core/src/RadioGroup/RadioGroup.examples';
import { t } from '@lingxia/view';
import { Lead, PageSection, Stage, StageGrid } from '../components/Layout';
import { doc } from '../components/docText';

export function Content() {
  return (
    <>
      <Lead text={doc("RadioGroup.lead", "Use radios to pick one option from a short list when seeing every option helps the choice.")}>
        <Delivery />
      </Lead>
      <PageSection title={t('section.variants')}>
        <Stage caption={doc("RadioGroup.examples.Plans", "Cards: the whole card chooses")}>
          <Plans />
        </Stage>
        <Stage caption={doc("RadioGroup.examples.Divided", "Divided rows, each led by an icon")}>
          <Divided />
        </Stage>
        <Stage caption={doc("RadioGroup.examples.Plain", "A plain list with help text")}>
          <Plain />
        </Stage>
        <Stage caption={doc("RadioGroup.examples.Inline", "Horizontal, for two or three short options")}>
          <Inline />
        </Stage>
      </PageSection>
      <PageSection title={t('section.sizes')}>
        <Stage caption={doc("RadioGroup.examples.Sizes", "Small, medium and large")}>
          <Sizes />
        </Stage>
      </PageSection>
      <PageSection title={t('section.states')} note={t('section.statesNote')}>
        <StageGrid>
          <Stage caption={t('section.stateCaption', { title: doc("RadioGroup.examples.StateDefault", "Default") })}>
            <StateDefault />
          </Stage>
          <Stage caption={t('section.stateCaption', { title: doc("RadioGroup.examples.StateInvalid", "Invalid") })}>
            <StateInvalid />
          </Stage>
          <Stage caption={t('section.stateCaption', { title: doc("RadioGroup.examples.StateDisabledOption", "A disabled option") })}>
            <StateDisabledOption />
          </Stage>
          <Stage caption={t('section.stateCaption', { title: doc("RadioGroup.examples.StateDisabled", "Disabled") })}>
            <StateDisabled />
          </Stage>
        </StageGrid>
      </PageSection>
      <PageSection title={t('section.inContext')}>
        <Stage caption={doc("RadioGroup.examples.Required", "A required question, after a failed send")}>
          <Required />
        </Stage>
      </PageSection>
    </>
  );
}
