// Generated from the doc file by scripts/generate.mjs; do not edit.
import { Specimen as CheckboxInputSpecimen } from '../../core/src/CheckboxInput/CheckboxInput.examples';
import { Specimen as RadioGroupSpecimen } from '../../core/src/RadioGroup/RadioGroup.examples';
import { Specimen as SwitchSpecimen } from '../../core/src/Switch/Switch.examples';
import { Specimen as SelectSpecimen } from '../../core/src/Select/Select.examples';
import { Specimen as SegmentedControlSpecimen } from '../../core/src/SegmentedControl/SegmentedControl.examples';
import { Specimen as ComboboxSpecimen } from '../../core/src/Combobox/Combobox.examples';
import { Specimen as CheckboxListSpecimen } from '../../core/src/CheckboxList/CheckboxList.examples';
import { Specimen as TokenSpecimen } from '../../core/src/Token/Token.examples';
import { Specimen as MultiSelectSpecimen } from '../../core/src/MultiSelect/MultiSelect.examples';
import { Category, Tile } from '../components/Layout';

export function Content({ onSelect }: { onSelect?: (page: string) => void }) {
  return (
    <>
      <text className="text-body text-muted">{"Controls for choosing among options: one, several, or on and off."}</text>
      <Category title={"9 components"}>
        <Tile
          name={"CheckboxInput"}
          tagline={"One on/off choice"}
          page={"checkbox-input"}
          onSelect={onSelect}
          testId={"open-checkbox-input"}
        >
          <CheckboxInputSpecimen />
        </Tile>
        <Tile
          name={"RadioGroup"}
          tagline={"One of a few"}
          page={"radio-group"}
          onSelect={onSelect}
          testId={"open-radio-group"}
        >
          <RadioGroupSpecimen />
        </Tile>
        <Tile
          name={"Switch"}
          tagline={"On or off, at once"}
          page={"switch"}
          onSelect={onSelect}
          testId={"open-switch"}
        >
          <SwitchSpecimen />
        </Tile>
        <Tile
          name={"Select"}
          tagline={"One of many"}
          page={"select"}
          onSelect={onSelect}
          testId={"open-select"}
        >
          <SelectSpecimen />
        </Tile>
        <Tile
          name={"SegmentedControl"}
          tagline={"One of a few"}
          page={"segmented-control"}
          onSelect={onSelect}
          testId={"open-segmented-control"}
        >
          <SegmentedControlSpecimen />
        </Tile>
        <Tile
          name={"Combobox"}
          tagline={"Search, then choose"}
          page={"combobox"}
          onSelect={onSelect}
          testId={"open-combobox"}
        >
          <ComboboxSpecimen />
        </Tile>
        <Tile
          name={"CheckboxList"}
          tagline={"Choose any number"}
          page={"checkbox-list"}
          onSelect={onSelect}
          testId={"open-checkbox-list"}
        >
          <CheckboxListSpecimen />
        </Tile>
        <Tile
          name={"Token"}
          tagline={"A chosen thing"}
          page={"token"}
          onSelect={onSelect}
          testId={"open-token"}
        >
          <TokenSpecimen />
        </Tile>
        <Tile
          name={"MultiSelect"}
          tagline={"Several of many"}
          isWide
          page={"multi-select"}
          onSelect={onSelect}
          testId={"open-multi-select"}
        >
          <MultiSelectSpecimen />
        </Tile>
      </Category>
    </>
  );
}
