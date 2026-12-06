// Generated from the doc file by scripts/generate.mjs; do not edit.
import { ColourSpecimen, TypographySpecimen, ShapeAndSpacingSpecimen, ElevationSpecimen, MotionSpecimen, GesturesSpecimen, PlaygroundSpecimen } from '../components/Specimens';
import { Category, Tile } from '../components/Layout';

export function Content({ onSelect }: { onSelect?: (page: string) => void }) {
  return (
    <>
      <text className="text-body text-muted">{"The colour roles, type, shape, elevation and motion every component draws from."}</text>
      <Category title={"7 guides"}>
        <Tile
          name={"Colour"}
          tagline={"Theme colour roles"}
          page={"colour"}
          onSelect={onSelect}
          testId={"open-colour"}
        >
          <ColourSpecimen />
        </Tile>
        <Tile
          name={"Typography"}
          tagline={"Sizes and weights"}
          page={"typography"}
          onSelect={onSelect}
          testId={"open-typography"}
        >
          <TypographySpecimen />
        </Tile>
        <Tile
          name={"Shape & spacing"}
          tagline={"Corners and heights"}
          page={"shape-and-spacing"}
          onSelect={onSelect}
          testId={"open-shape-and-spacing"}
        >
          <ShapeAndSpacingSpecimen />
        </Tile>
        <Tile
          name={"Elevation"}
          tagline={"Raised and modal"}
          page={"elevation"}
          onSelect={onSelect}
          testId={"open-elevation"}
        >
          <ElevationSpecimen />
        </Tile>
        <Tile
          name={"Motion"}
          tagline={"Enter, move, react"}
          page={"motion"}
          onSelect={onSelect}
          testId={"open-motion"}
        >
          <MotionSpecimen />
        </Tile>
        <Tile
          name={"Gestures"}
          tagline={"Tap, hold, swipe"}
          page={"gestures"}
          onSelect={onSelect}
          testId={"open-gestures"}
        >
          <GesturesSpecimen />
        </Tile>
        <Tile
          name={"Playground"}
          tagline={"Change the props"}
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
