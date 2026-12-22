// Generated from the doc file by scripts/generate.mjs; do not edit.
import { Bound, Plain, Search, Adornments, SignIn, ShareLink, Rename, Sizes, StateEmpty, StateFilled, StateInvalid, StateDisabled, Checking, ReadOnly, Disabled } from '../../core/src/TextInput/TextInput.examples';
import { t } from '@lingxia/view';
import { Lead, PageSection, Stage, StageGrid } from '../components/Layout';
import { doc } from '../components/docText';

export function Content() {
  return (
    <>
      <Lead text={doc("TextInput.lead", "Use a text input for one line the person types: a name, an email, a code or a search.")}>
        <Bound />
      </Lead>
      <PageSection title={t('section.variants')}>
        <Stage caption={doc("TextInput.examples.Plain", "Label and placeholder")}>
          <Plain />
        </Stage>
        <Stage caption={doc("TextInput.examples.Search", "Controlled, with an icon and a clear button")}>
          <Search />
        </Stage>
        <Stage caption={doc("TextInput.examples.Adornments", "A currency sign, a web address start and a unit; the last field is marked optional")}>
          <Adornments />
        </Stage>
        <Stage caption={doc("TextInput.examples.SignIn", "Signing in: the password field shows its text on request")}>
          <SignIn />
        </Stage>
        <Stage caption={doc("TextInput.examples.ShareLink", "A copy button inside the box")}>
          <ShareLink />
        </Stage>
        <Stage caption={doc("TextInput.examples.Rename", "Renaming in place: Escape keeps the old name")}>
          <Rename />
        </Stage>
      </PageSection>
      <PageSection title={t('section.sizes')}>
        <Stage caption={doc("TextInput.examples.Sizes", "Small, medium and large")}>
          <Sizes />
        </Stage>
      </PageSection>
      <PageSection title={t('section.states')} note={t('section.statesNote')}>
        <StageGrid>
          <Stage caption={t('section.stateCaption', { title: doc("TextInput.examples.StateEmpty", "Empty") })}>
            <StateEmpty />
          </Stage>
          <Stage caption={t('section.stateCaption', { title: doc("TextInput.examples.StateFilled", "Filled") })}>
            <StateFilled />
          </Stage>
          <Stage caption={t('section.stateCaption', { title: doc("TextInput.examples.StateInvalid", "Invalid") })}>
            <StateInvalid />
          </Stage>
          <Stage caption={t('section.stateCaption', { title: doc("TextInput.examples.StateDisabled", "Disabled") })}>
            <StateDisabled />
          </Stage>
          <Stage caption={t('section.stateCaption', { title: doc("TextInput.examples.Checking", "While checking") })}>
            <Checking />
          </Stage>
          <Stage caption={t('section.stateCaption', { title: doc("TextInput.examples.ReadOnly", "Read-only") })}>
            <ReadOnly />
          </Stage>
        </StageGrid>
      </PageSection>
      <PageSection title={t('section.inContext')}>
        <Stage caption={doc("TextInput.examples.Disabled", "A fixed value, with the reason")}>
          <Disabled />
        </Stage>
      </PageSection>
    </>
  );
}
