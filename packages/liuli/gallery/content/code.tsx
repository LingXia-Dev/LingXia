// Generated from the doc file by scripts/generate.mjs; do not edit.
import { Command, Plain, Capped, Folded, Wrapped, Numbered, Diff, DiffFolded, DiffSplit, InSentence } from '../../core/src/Code/Code.examples';
import { t } from '@lingxia/view';
import { Lead, PageSection, Stage } from '../components/Layout';
import { doc } from '../components/docText';

export function Content() {
  return (
    <>
      <Lead text={doc("Code.lead", "Use code for text that must be read or typed exactly.")}>
        <Command />
      </Lead>
      <PageSection title={t('section.variants')}>
        <Stage caption={doc("Code.examples.Plain", "No header; long lines scroll sideways")}>
          <Plain />
        </Stage>
        <Stage caption={doc("Code.examples.Capped", "A long file, capped at 160 points")}>
          <Capped />
        </Stage>
        <Stage caption={doc("Code.examples.Folded", "A long file folded to six lines, the rest a press away")}>
          <Folded />
        </Stage>
        <Stage caption={doc("Code.examples.Wrapped", "Long lines wrapped at the width")}>
          <Wrapped />
        </Stage>
        <Stage caption={doc("Code.examples.Numbered", "Line numbers from 41, two lines marked")}>
          <Numbered />
        </Stage>
        <Stage caption={doc("Code.examples.Diff", "A change, with signs and tints")}>
          <Diff />
        </Stage>
        <Stage caption={doc("Code.examples.DiffFolded", "A whole file: unchanged runs fold into a row that shows them")}>
          <DiffFolded />
        </Stage>
        <Stage caption={doc("Code.examples.DiffSplit", "Old beside new, on a wide screen")}>
          <DiffSplit />
        </Stage>
        <Stage caption={doc("Code.examples.InSentence", "Code, inside a sentence")}>
          <InSentence />
        </Stage>
      </PageSection>
    </>
  );
}
