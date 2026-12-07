// Generated from the doc file by scripts/generate.mjs; do not edit.
import { ColourSpecimen, TypographySpecimen, ShapeAndSpacingSpecimen, ElevationSpecimen, MotionSpecimen, GesturesSpecimen, PlaygroundSpecimen } from '../components/Specimens';
import { t } from '@lingxia/view';
import { Category, Tile } from '../components/Layout';
import { doc } from '../components/docText';

export function Content({ onSelect }: { onSelect?: (page: string) => void }) {
  return (
    <>
      <text className="text-body text-muted">{t("category.foundations.lead")}</text>
      <Category title={t("count.guides", { count: 7 })}>
        <Tile
          name={t("guide.colour.title")}
          tagline={t("guide.colour.tagline")}
          page={"colour"}
          onSelect={onSelect}
          testId={"open-colour"}
        >
          <ColourSpecimen />
        </Tile>
        <Tile
          name={t("guide.typography.title")}
          tagline={t("guide.typography.tagline")}
          page={"typography"}
          onSelect={onSelect}
          testId={"open-typography"}
        >
          <TypographySpecimen />
        </Tile>
        <Tile
          name={t("guide.shapeAndSpacing.title")}
          tagline={t("guide.shapeAndSpacing.tagline")}
          page={"shape-and-spacing"}
          onSelect={onSelect}
          testId={"open-shape-and-spacing"}
        >
          <ShapeAndSpacingSpecimen />
        </Tile>
        <Tile
          name={t("guide.elevation.title")}
          tagline={t("guide.elevation.tagline")}
          page={"elevation"}
          onSelect={onSelect}
          testId={"open-elevation"}
        >
          <ElevationSpecimen />
        </Tile>
        <Tile
          name={t("guide.motion.title")}
          tagline={t("guide.motion.tagline")}
          page={"motion"}
          onSelect={onSelect}
          testId={"open-motion"}
        >
          <MotionSpecimen />
        </Tile>
        <Tile
          name={t("guide.gestures.title")}
          tagline={t("guide.gestures.tagline")}
          page={"gestures"}
          onSelect={onSelect}
          testId={"open-gestures"}
        >
          <GesturesSpecimen />
        </Tile>
        <Tile
          name={t("guide.playground.title")}
          tagline={t("guide.playground.tagline")}
          isWide
          page={"playground"}
          onSelect={onSelect}
          testId={"open-playground"}
        >
          <PlaygroundSpecimen />
        </Tile>
      </Category>
    </>
  );
}
