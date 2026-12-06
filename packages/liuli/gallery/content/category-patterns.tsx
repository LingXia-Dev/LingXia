// Generated from the doc file by scripts/generate.mjs; do not edit.
import { SignInSpecimen, SettingsSpecimen, UploadsSpecimen, ListAndDetailSpecimen, DashboardSpecimen, ConversationSpecimen } from '../components/Specimens';
import { Category, Tile } from '../components/Layout';

export function Content({ onSelect }: { onSelect?: (page: string) => void }) {
  return (
    <>
      <text className="text-body text-muted">{"Whole screens built from the components: forms, settings, lists with their records, and dashboards."}</text>
      <Category title={"6 patterns"}>
        <Tile
          name={"Sign in"}
          tagline={"A form that checks"}
          page={"sign-in"}
          onSelect={onSelect}
          testId={"open-sign-in"}
        >
          <SignInSpecimen />
        </Tile>
        <Tile
          name={"Settings"}
          tagline={"Rows and a confirm"}
          page={"settings"}
          onSelect={onSelect}
          testId={"open-settings"}
        >
          <SettingsSpecimen />
        </Tile>
        <Tile
          name={"Uploads"}
          tagline={"Long-running work"}
          page={"uploads"}
          onSelect={onSelect}
          testId={"open-uploads"}
        >
          <UploadsSpecimen />
        </Tile>
        <Tile
          name={"List & detail"}
          tagline={"A list and a record"}
          page={"list-and-detail"}
          onSelect={onSelect}
          testId={"open-list-and-detail"}
        >
          <ListAndDetailSpecimen />
        </Tile>
        <Tile
          name={"Dashboard"}
          tagline={"Figures and charts"}
          page={"dashboard"}
          onSelect={onSelect}
          testId={"open-dashboard"}
        >
          <DashboardSpecimen />
        </Tile>
        <Tile
          name={"Conversation"}
          tagline={"Messages, a reply"}
          page={"conversation"}
          onSelect={onSelect}
          testId={"open-conversation"}
        >
          <ConversationSpecimen />
        </Tile>
      </Category>
    </>
  );
}
