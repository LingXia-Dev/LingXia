// Generated from the doc file by scripts/generate.mjs; do not edit.
import { Specimen as DialogSpecimen } from '../../core/src/Dialog/Dialog.examples';
import { Specimen as MenuSpecimen } from '../../core/src/Menu/Menu.examples';
import { Specimen as TooltipSpecimen } from '../../core/src/Tooltip/Tooltip.examples';
import { Specimen as InfoTipSpecimen } from '../../core/src/InfoTip/InfoTip.examples';
import { Specimen as ActionSheetSpecimen } from '../../core/src/ActionSheet/ActionSheet.examples';
import { Specimen as PopoverSpecimen } from '../../core/src/Popover/Popover.examples';
import { Specimen as CommandPaletteSpecimen } from '../../core/src/CommandPalette/CommandPalette.examples';
import { Specimen as TourSpecimen } from '../../core/src/Tour/Tour.examples';
import { t } from '@lingxia/view';
import { Category, Tile } from '../components/Layout';
import { doc } from '../components/docText';

export function Content({ onSelect }: { onSelect?: (page: string) => void }) {
  return (
    <>
      <text className="text-body text-muted">{t("category.overlays.lead")}</text>
      <Category title={t("count.components", { count: 8 })}>
        <Tile
          name={"Dialog"}
          tagline={doc("Dialog.tagline", "A decision, on top")}
          page={"dialog"}
          onSelect={onSelect}
          testId={"open-dialog"}
        >
          <DialogSpecimen />
        </Tile>
        <Tile
          name={"Menu"}
          tagline={doc("Menu.tagline", "A menu of actions")}
          page={"menu"}
          onSelect={onSelect}
          testId={"open-menu"}
        >
          <MenuSpecimen />
        </Tile>
        <Tile
          name={"Tooltip"}
          tagline={doc("Tooltip.tagline", "A hint on hover")}
          page={"tooltip"}
          onSelect={onSelect}
          testId={"open-tooltip"}
        >
          <TooltipSpecimen />
        </Tile>
        <Tile
          name={"InfoTip"}
          tagline={doc("InfoTip.tagline", "A note on demand")}
          page={"info-tip"}
          onSelect={onSelect}
          testId={"open-info-tip"}
        >
          <InfoTipSpecimen />
        </Tile>
        <Tile
          name={"ActionSheet"}
          tagline={doc("ActionSheet.tagline", "Pick what to do")}
          page={"action-sheet"}
          onSelect={onSelect}
          testId={"open-action-sheet"}
        >
          <ActionSheetSpecimen />
        </Tile>
        <Tile
          name={"Popover"}
          tagline={doc("Popover.tagline", "A panel beside it")}
          page={"popover"}
          onSelect={onSelect}
          testId={"open-popover"}
        >
          <PopoverSpecimen />
        </Tile>
        <Tile
          name={"CommandPalette"}
          tagline={doc("CommandPalette.tagline", "Find and run")}
          page={"command-palette"}
          onSelect={onSelect}
          testId={"open-command-palette"}
        >
          <CommandPaletteSpecimen />
        </Tile>
        <Tile
          name={"Tour"}
          tagline={doc("Tour.tagline", "Point things out")}
          page={"tour"}
          onSelect={onSelect}
          testId={"open-tour"}
        >
          <TourSpecimen />
        </Tile>
      </Category>
    </>
  );
}
