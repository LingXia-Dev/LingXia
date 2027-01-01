// Generated from the doc file by scripts/generate.mjs; do not edit.
import { Specimen as JinshuViewSpecimen } from '../../jinshu/src/JinshuView/JinshuView.examples';
import { Specimen as JinshuEditorSpecimen } from '../../jinshu/src/JinshuEditor/JinshuEditor.examples';
import { Specimen as JinshuDiffSpecimen } from '../../jinshu/src/JinshuDiff/JinshuDiff.examples';
import { Specimen as HuapingViewSpecimen } from '../../huaping/src/HuapingView/HuapingView.examples';
import { Specimen as HuapingEditorSpecimen } from '../../huaping/src/HuapingEditor/HuapingEditor.examples';
import { t } from '@lingxia/view';
import { Category, Tile } from '../components/Layout';
import { doc } from '../components/docText';

export function Content({ onSelect }: { onSelect?: (page: string) => void }) {
  return (
    <>
      <text className="text-body text-muted">{t("category.documents.lead")}</text>
      <Category title={t("count.components", { count: 5 })}>
        <Tile
          name={"JinshuView"}
          tagline={doc("JinshuView.tagline", "A document, read")}
          page={"jinshu-view"}
          onSelect={onSelect}
          testId={"open-jinshu-view"}
        >
          <JinshuViewSpecimen />
        </Tile>
        <Tile
          name={"JinshuEditor"}
          tagline={doc("JinshuEditor.tagline", "A document, edited")}
          page={"jinshu-editor"}
          onSelect={onSelect}
          testId={"open-jinshu-editor"}
        >
          <JinshuEditorSpecimen />
        </Tile>
        <Tile
          name={"JinshuDiff"}
          tagline={doc("JinshuDiff.tagline", "What changed")}
          page={"jinshu-diff"}
          onSelect={onSelect}
          testId={"open-jinshu-diff"}
        >
          <JinshuDiffSpecimen />
        </Tile>
        <Tile
          name={"HuapingView"}
          tagline={doc("HuapingView.tagline", "A drawing, read")}
          page={"huaping-view"}
          onSelect={onSelect}
          testId={"open-huaping-view"}
        >
          <HuapingViewSpecimen />
        </Tile>
        <Tile
          name={"HuapingEditor"}
          tagline={doc("HuapingEditor.tagline", "A whiteboard")}
          isWide
          page={"huaping-editor"}
          onSelect={onSelect}
          testId={"open-huaping-editor"}
        >
          <HuapingEditorSpecimen />
        </Tile>
      </Category>
    </>
  );
}
