// Generated from the doc file by scripts/generate.mjs; do not edit.
import { Specimen as TextInputSpecimen } from '../../core/src/TextInput/TextInput.examples';
import { Specimen as TextAreaSpecimen } from '../../core/src/TextArea/TextArea.examples';
import { Specimen as DateInputSpecimen } from '../../core/src/DateInput/DateInput.examples';
import { Specimen as TimeInputSpecimen } from '../../core/src/TimeInput/TimeInput.examples';
import { Specimen as SliderSpecimen } from '../../core/src/Slider/Slider.examples';
import { Specimen as FieldSpecimen } from '../../core/src/Field/Field.examples';
import { Specimen as SearchFieldSpecimen } from '../../core/src/SearchField/SearchField.examples';
import { Specimen as NumberInputSpecimen } from '../../core/src/NumberInput/NumberInput.examples';
import { Specimen as CalendarSpecimen } from '../../core/src/Calendar/Calendar.examples';
import { Specimen as DateRangeInputSpecimen } from '../../core/src/DateRangeInput/DateRangeInput.examples';
import { Specimen as FormLayoutSpecimen } from '../../core/src/FormLayout/FormLayout.examples';
import { Specimen as FileInputSpecimen } from '../../core/src/FileInput/FileInput.examples';
import { Specimen as ComposerSpecimen } from '../../core/src/Composer/Composer.examples';
import { Specimen as ListInputSpecimen } from '../../core/src/ListInput/ListInput.examples';
import { Specimen as InputGroupSpecimen } from '../../core/src/InputGroup/InputGroup.examples';
import { Specimen as TokenizerSpecimen } from '../../core/src/Tokenizer/Tokenizer.examples';
import { t } from '@lingxia/view';
import { Category, Tile } from '../components/Layout';
import { doc } from '../components/docText';

export function Content({ onSelect }: { onSelect?: (page: string) => void }) {
  return (
    <>
      <text className="text-body text-muted">{t("category.inputs.lead")}</text>
      <Category title={t("count.components", { count: 16 })}>
        <Tile
          name={"TextInput"}
          tagline={doc("TextInput.tagline", "One line of text")}
          page={"text-input"}
          onSelect={onSelect}
          testId={"open-text-input"}
        >
          <TextInputSpecimen />
        </Tile>
        <Tile
          name={"TextArea"}
          tagline={doc("TextArea.tagline", "Several lines")}
          page={"text-area"}
          onSelect={onSelect}
          testId={"open-text-area"}
        >
          <TextAreaSpecimen />
        </Tile>
        <Tile
          name={"DateInput"}
          tagline={doc("DateInput.tagline", "One day")}
          page={"date-input"}
          onSelect={onSelect}
          testId={"open-date-input"}
        >
          <DateInputSpecimen />
        </Tile>
        <Tile
          name={"TimeInput"}
          tagline={doc("TimeInput.tagline", "A time of day")}
          page={"time-input"}
          onSelect={onSelect}
          testId={"open-time-input"}
        >
          <TimeInputSpecimen />
        </Tile>
        <Tile
          name={"Slider"}
          tagline={doc("Slider.tagline", "A value on a track")}
          page={"slider"}
          onSelect={onSelect}
          testId={"open-slider"}
        >
          <SliderSpecimen />
        </Tile>
        <Tile
          name={"Field"}
          tagline={doc("Field.tagline", "Label, help, status")}
          page={"field"}
          onSelect={onSelect}
          testId={"open-field"}
        >
          <FieldSpecimen />
        </Tile>
        <Tile
          name={"SearchField"}
          tagline={doc("SearchField.tagline", "Find in a list")}
          page={"search-field"}
          onSelect={onSelect}
          testId={"open-search-field"}
        >
          <SearchFieldSpecimen />
        </Tile>
        <Tile
          name={"NumberInput"}
          tagline={doc("NumberInput.tagline", "A number, by steps")}
          page={"number-input"}
          onSelect={onSelect}
          testId={"open-number-input"}
        >
          <NumberInputSpecimen />
        </Tile>
        <Tile
          name={"Calendar"}
          tagline={doc("Calendar.tagline", "A month of days")}
          page={"calendar"}
          onSelect={onSelect}
          testId={"open-calendar"}
        >
          <CalendarSpecimen />
        </Tile>
        <Tile
          name={"DateRangeInput"}
          tagline={doc("DateRangeInput.tagline", "From a day to a day")}
          page={"date-range-input"}
          onSelect={onSelect}
          testId={"open-date-range-input"}
        >
          <DateRangeInputSpecimen />
        </Tile>
        <Tile
          name={"FormLayout"}
          tagline={doc("FormLayout.tagline", "Fields in a rhythm")}
          page={"form-layout"}
          onSelect={onSelect}
          testId={"open-form-layout"}
        >
          <FormLayoutSpecimen />
        </Tile>
        <Tile
          name={"FileInput"}
          tagline={doc("FileInput.tagline", "Choose files")}
          page={"file-input"}
          onSelect={onSelect}
          testId={"open-file-input"}
        >
          <FileInputSpecimen />
        </Tile>
        <Tile
          name={"Composer"}
          tagline={doc("Composer.tagline", "Write and send")}
          page={"composer"}
          onSelect={onSelect}
          testId={"open-composer"}
        >
          <ComposerSpecimen />
        </Tile>
        <Tile
          name={"ListInput"}
          tagline={doc("ListInput.tagline", "Rows to add")}
          page={"list-input"}
          onSelect={onSelect}
          testId={"open-list-input"}
        >
          <ListInputSpecimen />
        </Tile>
        <Tile
          name={"InputGroup"}
          tagline={doc("InputGroup.tagline", "Joined fields")}
          page={"input-group"}
          onSelect={onSelect}
          testId={"open-input-group"}
        >
          <InputGroupSpecimen />
        </Tile>
        <Tile
          name={"Tokenizer"}
          tagline={doc("Tokenizer.tagline", "Words into tokens")}
          page={"tokenizer"}
          onSelect={onSelect}
          testId={"open-tokenizer"}
        >
          <TokenizerSpecimen />
        </Tile>
      </Category>
    </>
  );
}
