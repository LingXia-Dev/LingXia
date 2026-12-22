// Generated from the doc file by scripts/generate.mjs; do not edit.
import { People, Group, Presence, Unread, Teams, Hues, Sizes, StatePicture, StateInitials, StateFailed, StateOverflow, WithName } from '../../core/src/Avatar/Avatar.examples';
import { t } from '@lingxia/view';
import { Lead, PageSection, Stage, StageGrid } from '../components/Layout';
import { doc } from '../components/docText';

export function Content() {
  return (
    <>
      <Lead text={doc("Avatar.lead", "Use an avatar to show who did something or who is here, next to their name or in a group.")}>
        <People />
      </Lead>
      <PageSection title={t('section.variants')}>
        <Stage caption={doc("Avatar.examples.Group", "Overlapping, with the rest as a count")}>
          <Group />
        </Stage>
        <Stage caption={doc("Avatar.examples.Presence", "A status dot: online, away, busy, and offline as a hollow dot")}>
          <Presence />
        </Stage>
        <Stage caption={doc("Avatar.examples.Unread", "A count on the top end edge")}>
          <Unread />
        </Stage>
        <Stage caption={doc("Avatar.examples.Teams", "A rounded square for a team or a workspace, a circle for a person")}>
          <Teams />
        </Stage>
        <Stage caption={doc("Avatar.examples.Hues", "A hue from the name, so people without a picture are told apart")}>
          <Hues />
        </Stage>
      </PageSection>
      <PageSection title={t('section.sizes')}>
        <Stage caption={doc("Avatar.examples.Sizes", "Extra small, small, medium and large")}>
          <Sizes />
        </Stage>
      </PageSection>
      <PageSection title={t('section.states')} note={t('section.statesNote')}>
        <StageGrid>
          <Stage caption={t('section.stateCaption', { title: doc("Avatar.examples.StatePicture", "A picture") })}>
            <StatePicture />
          </Stage>
          <Stage caption={t('section.stateCaption', { title: doc("Avatar.examples.StateInitials", "No picture") })}>
            <StateInitials />
          </Stage>
          <Stage caption={t('section.stateCaption', { title: doc("Avatar.examples.StateFailed", "A picture that failed") })}>
            <StateFailed />
          </Stage>
          <Stage caption={t('section.stateCaption', { title: doc("Avatar.examples.StateOverflow", "Past the group's max") })}>
            <StateOverflow />
          </Stage>
        </StageGrid>
      </PageSection>
      <PageSection title={t('section.inContext')}>
        <Stage caption={doc("Avatar.examples.WithName", "Beside the name it stands for")}>
          <WithName />
        </Stage>
      </PageSection>
    </>
  );
}
