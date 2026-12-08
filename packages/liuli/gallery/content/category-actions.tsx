// Generated from the doc file by scripts/generate.mjs; do not edit.
import { Specimen as ButtonSpecimen } from '../../core/src/Button/Button.examples';
import { Specimen as ToggleButtonSpecimen } from '../../core/src/ToggleButton/ToggleButton.examples';
import { Specimen as IconButtonSpecimen } from '../../core/src/IconButton/IconButton.examples';
import { Specimen as ButtonGroupSpecimen } from '../../core/src/ButtonGroup/ButtonGroup.examples';
import { Specimen as CopyButtonSpecimen } from '../../core/src/CopyButton/CopyButton.examples';
import { t } from '@lingxia/view';
import { Category, Tile } from '../components/Layout';
import { doc } from '../components/docText';

export function Content({ onSelect }: { onSelect?: (page: string) => void }) {
  return (
    <>
      <text className="text-body text-muted">{t("category.actions.lead")}</text>
      <Category title={t("count.components", { count: 5 })}>
        <Tile
          name={"Button"}
          tagline={doc("Button.tagline", "Starts an action")}
          page={"button"}
          onSelect={onSelect}
          testId={"open-button"}
        >
          <ButtonSpecimen />
        </Tile>
        <Tile
          name={"ToggleButton"}
          tagline={doc("ToggleButton.tagline", "Stays down while on")}
          page={"toggle-button"}
          onSelect={onSelect}
          testId={"open-toggle-button"}
        >
          <ToggleButtonSpecimen />
        </Tile>
        <Tile
          name={"IconButton"}
          tagline={doc("IconButton.tagline", "An icon that acts")}
          page={"icon-button"}
          onSelect={onSelect}
          testId={"open-icon-button"}
        >
          <IconButtonSpecimen />
        </Tile>
        <Tile
          name={"ButtonGroup"}
          tagline={doc("ButtonGroup.tagline", "Buttons together")}
          page={"button-group"}
          onSelect={onSelect}
          testId={"open-button-group"}
        >
          <ButtonGroupSpecimen />
        </Tile>
        <Tile
          name={"CopyButton"}
          tagline={doc("CopyButton.tagline", "Copy to paste")}
          isWide
          page={"copy-button"}
          onSelect={onSelect}
          testId={"open-copy-button"}
        >
          <CopyButtonSpecimen />
        </Tile>
      </Category>
    </>
  );
}
