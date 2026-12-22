// Generated from the doc file by scripts/generate.mjs; do not edit.
import { SignInSpecimen, SettingsSpecimen, UploadsSpecimen, ListAndDetailSpecimen, DashboardSpecimen, ConversationSpecimen } from '../components/Specimens';
import { t } from '@lingxia/view';
import { Category, Tile } from '../components/Layout';
import { doc } from '../components/docText';

export function Content({ onSelect }: { onSelect?: (page: string) => void }) {
  return (
    <>
      <text className="text-body text-muted">{t("category.patterns.lead")}</text>
      <Category title={t("count.patterns", { count: 6 })}>
        <Tile
          name={t("guide.signIn.title")}
          tagline={t("guide.signIn.tagline")}
          page={"sign-in"}
          onSelect={onSelect}
          testId={"open-sign-in"}
        >
          <SignInSpecimen />
        </Tile>
        <Tile
          name={t("guide.settings.title")}
          tagline={t("guide.settings.tagline")}
          page={"settings"}
          onSelect={onSelect}
          testId={"open-settings"}
        >
          <SettingsSpecimen />
        </Tile>
        <Tile
          name={t("guide.uploads.title")}
          tagline={t("guide.uploads.tagline")}
          page={"uploads"}
          onSelect={onSelect}
          testId={"open-uploads"}
        >
          <UploadsSpecimen />
        </Tile>
        <Tile
          name={t("guide.listAndDetail.title")}
          tagline={t("guide.listAndDetail.tagline")}
          page={"list-and-detail"}
          onSelect={onSelect}
          testId={"open-list-and-detail"}
        >
          <ListAndDetailSpecimen />
        </Tile>
        <Tile
          name={t("guide.dashboard.title")}
          tagline={t("guide.dashboard.tagline")}
          page={"dashboard"}
          onSelect={onSelect}
          testId={"open-dashboard"}
        >
          <DashboardSpecimen />
        </Tile>
        <Tile
          name={t("guide.conversation.title")}
          tagline={t("guide.conversation.tagline")}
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
