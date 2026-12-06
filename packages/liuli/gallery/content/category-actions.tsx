// Generated from the doc file by scripts/generate.mjs; do not edit.
import { Specimen as ButtonSpecimen } from '../../core/src/Button/Button.examples';
import { Specimen as ToggleButtonSpecimen } from '../../core/src/ToggleButton/ToggleButton.examples';
import { Specimen as IconButtonSpecimen } from '../../core/src/IconButton/IconButton.examples';
import { Specimen as ButtonGroupSpecimen } from '../../core/src/ButtonGroup/ButtonGroup.examples';
import { Specimen as ToggleButtonGroupSpecimen } from '../../core/src/ToggleButtonGroup/ToggleButtonGroup.examples';
import { Category, Tile } from '../components/Layout';

export function Content({ onSelect }: { onSelect?: (page: string) => void }) {
  return (
    <>
      <text className="text-body text-muted">{"Buttons that start something, or turn a setting on and off."}</text>
      <Category title={"5 components"}>
        <Tile
          name={"Button"}
          tagline={"Starts an action"}
          page={"button"}
          onSelect={onSelect}
          testId={"open-button"}
        >
          <ButtonSpecimen />
        </Tile>
        <Tile
          name={"ToggleButton"}
          tagline={"Stays down while on"}
          page={"toggle-button"}
          onSelect={onSelect}
          testId={"open-toggle-button"}
        >
          <ToggleButtonSpecimen />
        </Tile>
        <Tile
          name={"IconButton"}
          tagline={"An icon that acts"}
          page={"icon-button"}
          onSelect={onSelect}
          testId={"open-icon-button"}
        >
          <IconButtonSpecimen />
        </Tile>
        <Tile
          name={"ButtonGroup"}
          tagline={"Buttons together"}
          page={"button-group"}
          onSelect={onSelect}
          testId={"open-button-group"}
        >
          <ButtonGroupSpecimen />
        </Tile>
        <Tile
          name={"ToggleButtonGroup"}
          tagline={"Toggles together"}
          isWide
          page={"toggle-button-group"}
          onSelect={onSelect}
          testId={"open-toggle-button-group"}
        >
          <ToggleButtonGroupSpecimen />
        </Tile>
      </Category>
    </>
  );
}
