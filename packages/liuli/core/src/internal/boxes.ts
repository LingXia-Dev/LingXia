import { useLocal, useRef, type BoxSize } from '@lingxia/view';

/** One measured element of a `useBoxes` family: pass `report` as its `onLayout`. */
export interface MeasuredBox {
  readonly value: BoxSize | null;
  readonly report: (size: BoxSize) => void;
}

export interface Boxes { of(key: string | number): MeasuredBox }

const same = (a: BoxSize | undefined, b: BoxSize) =>
  a !== undefined && a.width === b.width && a.height === b.height && a.minContentWidth === b.minContentWidth && a.maxContentWidth === b.maxContentWidth &&
  a.truncated === b.truncated;

/**
 * The sizes of a varying number of elements, keyed by the caller: hooks cannot run per item, so
 * one cell holds them all. `of(key)` is the same object across renders.
 */
export function useBoxes(): Boxes {
  const sizes = useLocal<Record<string, BoxSize>>({});
  const held = useRef<{ sizes: typeof sizes; boxes: Map<string, MeasuredBox> }>({ sizes, boxes: new Map() }).current;
  held.sizes = sizes;
  return {
    of(key) {
      const name = String(key);
      let box = held.boxes.get(name);
      if (!box) {
        box = Object.freeze({
          get value() { return held.sizes.value[name] ?? null; },
          report: (size: BoxSize) => held.sizes.set(all => same(all[name], size) ? all : { ...all, [name]: size }),
        });
        held.boxes.set(name, box);
      }
      return box;
    },
  };
}
