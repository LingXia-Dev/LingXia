// Generated from the doc file by scripts/generate.mjs; do not edit.
import { Specimen as DialogSpecimen } from '../../core/src/Dialog/Dialog.examples';
import { Specimen as DropdownMenuSpecimen } from '../../core/src/DropdownMenu/DropdownMenu.examples';
import { Specimen as TooltipSpecimen } from '../../core/src/Tooltip/Tooltip.examples';
import { Specimen as InfoTipSpecimen } from '../../core/src/InfoTip/InfoTip.examples';
import { Specimen as BottomSheetSpecimen } from '../../core/src/BottomSheet/BottomSheet.examples';
import { Specimen as ActionSheetSpecimen } from '../../core/src/ActionSheet/ActionSheet.examples';
import { Specimen as PopoverSpecimen } from '../../core/src/Popover/Popover.examples';
import { Specimen as DrawerSpecimen } from '../../core/src/Drawer/Drawer.examples';
import { Specimen as HoverCardSpecimen } from '../../core/src/HoverCard/HoverCard.examples';
import { Specimen as ContextMenuSpecimen } from '../../core/src/ContextMenu/ContextMenu.examples';
import { Specimen as CommandPaletteSpecimen } from '../../core/src/CommandPalette/CommandPalette.examples';
import { Specimen as TourSpecimen } from '../../core/src/Tour/Tour.examples';
import { Category, Tile } from '../components/Layout';

export function Content({ onSelect }: { onSelect?: (page: string) => void }) {
  return (
    <>
      <text className="text-body text-muted">{"Surfaces that float over the page: dialogs, sheets, menus and popovers."}</text>
      <Category title={"12 components"}>
        <Tile
          name={"Dialog"}
          tagline={"A decision, on top"}
          page={"dialog"}
          onSelect={onSelect}
          testId={"open-dialog"}
        >
          <DialogSpecimen />
        </Tile>
        <Tile
          name={"DropdownMenu"}
          tagline={"A menu of actions"}
          page={"dropdown-menu"}
          onSelect={onSelect}
          testId={"open-dropdown-menu"}
        >
          <DropdownMenuSpecimen />
        </Tile>
        <Tile
          name={"Tooltip"}
          tagline={"A hint on hover"}
          page={"tooltip"}
          onSelect={onSelect}
          testId={"open-tooltip"}
        >
          <TooltipSpecimen />
        </Tile>
        <Tile
          name={"InfoTip"}
          tagline={"A note on demand"}
          page={"info-tip"}
          onSelect={onSelect}
          testId={"open-info-tip"}
        >
          <InfoTipSpecimen />
        </Tile>
        <Tile
          name={"BottomSheet"}
          tagline={"In reach of a thumb"}
          page={"bottom-sheet"}
          onSelect={onSelect}
          testId={"open-bottom-sheet"}
        >
          <BottomSheetSpecimen />
        </Tile>
        <Tile
          name={"ActionSheet"}
          tagline={"Pick what to do"}
          page={"action-sheet"}
          onSelect={onSelect}
          testId={"open-action-sheet"}
        >
          <ActionSheetSpecimen />
        </Tile>
        <Tile
          name={"Popover"}
          tagline={"A panel beside it"}
          page={"popover"}
          onSelect={onSelect}
          testId={"open-popover"}
        >
          <PopoverSpecimen />
        </Tile>
        <Tile
          name={"Drawer"}
          tagline={"A side panel"}
          page={"drawer"}
          onSelect={onSelect}
          testId={"open-drawer"}
        >
          <DrawerSpecimen />
        </Tile>
        <Tile
          name={"HoverCard"}
          tagline={"More, on rest"}
          page={"hover-card"}
          onSelect={onSelect}
          testId={"open-hover-card"}
        >
          <HoverCardSpecimen />
        </Tile>
        <Tile
          name={"ContextMenu"}
          tagline={"Hold for actions"}
          page={"context-menu"}
          onSelect={onSelect}
          testId={"open-context-menu"}
        >
          <ContextMenuSpecimen />
        </Tile>
        <Tile
          name={"CommandPalette"}
          tagline={"Find and run"}
          page={"command-palette"}
          onSelect={onSelect}
          testId={"open-command-palette"}
        >
          <CommandPaletteSpecimen />
        </Tile>
        <Tile
          name={"Tour"}
          tagline={"Point things out"}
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
