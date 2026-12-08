// Generated from the doc file by scripts/generate.mjs; do not edit.
import { Specimen as CheckboxSpecimen } from '../../core/src/Checkbox/Checkbox.examples';
import { Specimen as RadioGroupSpecimen } from '../../core/src/RadioGroup/RadioGroup.examples';
import { Specimen as SwitchSpecimen } from '../../core/src/Switch/Switch.examples';
import { Specimen as SelectSpecimen } from '../../core/src/Select/Select.examples';
import { Specimen as SegmentedControlSpecimen } from '../../core/src/SegmentedControl/SegmentedControl.examples';
import { Specimen as ComboboxSpecimen } from '../../core/src/Combobox/Combobox.examples';
import { Specimen as CheckboxListSpecimen } from '../../core/src/CheckboxList/CheckboxList.examples';
import { Specimen as TokenSpecimen } from '../../core/src/Token/Token.examples';
import { Specimen as MultiSelectSpecimen } from '../../core/src/MultiSelect/MultiSelect.examples';
import { Specimen as TransferListSpecimen } from '../../core/src/TransferList/TransferList.examples';
import { t } from '@lingxia/view';
import { Category, Tile } from '../components/Layout';
import { doc } from '../components/docText';

export function Content({ onSelect }: { onSelect?: (page: string) => void }) {
  return (
    <>
      <text className="text-body text-muted">{t("category.selection.lead")}</text>
      <Category title={t("count.components", { count: 10 })}>
        <Tile
          name={"Checkbox"}
          tagline={doc("Checkbox.tagline", "One on/off choice")}
          page={"checkbox"}
          onSelect={onSelect}
          testId={"open-checkbox"}
        >
          <CheckboxSpecimen />
        </Tile>
        <Tile
          name={"RadioGroup"}
          tagline={doc("RadioGroup.tagline", "One of a few")}
          page={"radio-group"}
          onSelect={onSelect}
          testId={"open-radio-group"}
        >
          <RadioGroupSpecimen />
        </Tile>
        <Tile
          name={"Switch"}
          tagline={doc("Switch.tagline", "On or off, at once")}
          page={"switch"}
          onSelect={onSelect}
          testId={"open-switch"}
        >
          <SwitchSpecimen />
        </Tile>
        <Tile
          name={"Select"}
          tagline={doc("Select.tagline", "One of many")}
          page={"select"}
          onSelect={onSelect}
          testId={"open-select"}
        >
          <SelectSpecimen />
        </Tile>
        <Tile
          name={"SegmentedControl"}
          tagline={doc("SegmentedControl.tagline", "One of a few")}
          page={"segmented-control"}
          onSelect={onSelect}
          testId={"open-segmented-control"}
        >
          <SegmentedControlSpecimen />
        </Tile>
        <Tile
          name={"Combobox"}
          tagline={doc("Combobox.tagline", "Search, then choose")}
          page={"combobox"}
          onSelect={onSelect}
          testId={"open-combobox"}
        >
          <ComboboxSpecimen />
        </Tile>
        <Tile
          name={"CheckboxList"}
          tagline={doc("CheckboxList.tagline", "Choose any number")}
          page={"checkbox-list"}
          onSelect={onSelect}
          testId={"open-checkbox-list"}
        >
          <CheckboxListSpecimen />
        </Tile>
        <Tile
          name={"Token"}
          tagline={doc("Token.tagline", "A chosen thing")}
          page={"token"}
          onSelect={onSelect}
          testId={"open-token"}
        >
          <TokenSpecimen />
        </Tile>
        <Tile
          name={"MultiSelect"}
          tagline={doc("MultiSelect.tagline", "Several of many")}
          page={"multi-select"}
          onSelect={onSelect}
          testId={"open-multi-select"}
        >
          <MultiSelectSpecimen />
        </Tile>
        <Tile
          name={"TransferList"}
          tagline={doc("TransferList.tagline", "Move between lists")}
          page={"transfer-list"}
          onSelect={onSelect}
          testId={"open-transfer-list"}
        >
          <TransferListSpecimen />
        </Tile>
      </Category>
    </>
  );
}
