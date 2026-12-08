// Generated from the doc file by scripts/generate.mjs; do not edit.
import { Specimen as JinshuViewSpecimen } from '../../jinshu/src/JinshuView/JinshuView.examples';
import { Specimen as JinshuEditorSpecimen } from '../../jinshu/src/JinshuEditor/JinshuEditor.examples';
import { Specimen as JinshuDiffSpecimen } from '../../jinshu/src/JinshuDiff/JinshuDiff.examples';
import { t } from '@lingxia/view';
import { Category, Tile } from '../components/Layout';
import { doc } from '../components/docText';

export function Content({ onSelect }: { onSelect?: (page: string) => void }) {
  return (
    <>
      <text className="text-body text-muted">{t("category.documents.lead")}</text>
      <Category title={t("count.components", { count: 3 })}>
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
          isWide
          page={"jinshu-diff"}
          onSelect={onSelect}
          testId={"open-jinshu-diff"}
        >
          <JinshuDiffSpecimen />
        </Tile>
      </Category>
    </>
  );
}
