import { type Local, useRef } from '@lingxia/view';
import type { Look } from '../draw/marks';
import type { Pictures } from '../draw/paint';
import type { ShapeCache } from '../draw/shape';
import type { DrawingElement, Point } from '../schema/types';
import { huapingText } from '../i18n/text';
import { type Camera, type Size, sheetPlacement } from './camera';
import { paintPlaced } from './paintPlaced';
import { stageRecipe as r } from './stage.recipe';
import { type Placed, TILE, TileBook, layersOf } from './tiles';

/** Drawn past the edge, so a pan does not run into empty tiles. */
const MARGIN = 128;

interface TileLayerProps {
  readonly placed: readonly Placed[];
  readonly col: number;
  readonly row: number;
  readonly zoom: number;
  readonly look: Look;
  readonly shapes: ShapeCache;
  readonly pictures: Pictures;
  /** Goes up when a picture on this tile may have become ready. */
  readonly pictureCount: number;
}

/** One tile. It is recorded again only when what stands on it changes. */
function TileLayers({ placed, col, row, zoom, look, shapes, pictures }: TileLayerProps) {
  // Tiles meet between two pixels of the screen, where the paper would show through as a hairline: they overlap, unless what is seen through would come out darker there.
  const side = placed.some(({ element, around, dim }) => dim !== undefined || element.opacity < 100 || (around.frame && around.frame.opacity < 100)) ? TILE : TILE + 1;
  return (
    <>
      {layersOf(placed, zoom, shapes).map((layer, i) => (
        <canvas
          key={i}
          aria-label={huapingText('@huaping.canvas')}
          className={r.tile}
          style={{ left: 0, top: 0, width: side, height: side }}
          paint={ctx => {
            ctx.translate(-col * TILE, -row * TILE);
            ctx.scale(zoom, zoom);
            paintPlaced(ctx, layer, zoom, look, shapes, pictures);
          }}
        />
      ))}
    </>
  );
}

export interface SheetProps {
  readonly elements: readonly DrawingElement[];
  readonly hidden: ReadonlySet<string>;
  readonly faded: ReadonlySet<string>;
  /** Null while the drawing stands as `rest` has it. */
  readonly camera: Local<Camera | null>;
  readonly rest: Camera;
  readonly size: Size;
  readonly look: Look;
  readonly shapes: ShapeCache;
  readonly pictures: Pictures;
  readonly pictureCount: number;
  /** Shows it all this far away, on the drawing: what is dragged. */
  readonly by?: Point;
  readonly scale?: number;
  readonly angle?: number;
}

/** The drawing in tiles. A pan or a zoom moves the sheet; its tiles are drawn again once it rests. */
export function Sheet({ elements, hidden, faded, camera, rest, size, look, shapes, pictures, pictureCount, by = [0, 0], scale = 1, angle = 0 }: SheetProps) {
  const book = useRef<TileBook | null>(null);
  book.current ??= new TileBook();
  const at = camera.value ?? rest;
  const { at: [left, top], translate, view, scale: stretch } = sheetPlacement(at, size, MARGIN, by, scale, angle);
  const tiles = size.width && size.height ? book.current.tilesFor({ elements, hidden, faded, zoom: at.drawnAt, view }) : [];
  return (
    <view aria-hidden className={r.sheet} style={{ left: 0, top: 0, width: 0, height: 0, translate, scale: stretch, rotate: angle * 180 / Math.PI, transformOrigin: [0, 0] }}>
      {tiles.map(({ key, col, row, placed }) => (
        // Placed from outside: a tile that only moves is not painted again.
        <view key={`${key}@${at.drawnAt}`} className={r.tile} style={{ left: col * TILE - left, top: row * TILE - top, width: TILE, height: TILE }}>
          <TileLayers
            placed={placed}
            col={col}
            row={row}
            zoom={at.drawnAt}
            look={look}
            shapes={shapes}
            pictures={pictures}
            pictureCount={placed.some(({ element }) => element.type === 'image') ? pictureCount : 0}
          />
        </view>
      ))}
    </view>
  );
}
