/** `x` and `y`. */
export type Point = readonly [number, number];
export type Line = [Point, Point];

/** One command of an absolute path. */
export type Segment = readonly ['M' | 'L' | 'Q' | 'C' | 'Z', ...number[]];

export type RoughFill = 'hachure' | 'cross-hatch' | 'zigzag' | 'solid';

export interface RoughOptions {
  readonly seed: number;
  /** How far the line strays: 0 is ruled, 1 a steady hand, 2 a loose one. */
  readonly roughness: number;
  /** How the inside is filled; absent leaves it empty. */
  readonly fill?: RoughFill;
  /** Whether the outline is drawn; on unless false. */
  readonly outline?: boolean;
  /** Distance between the lines of a pattern fill. */
  readonly gap?: number;
  /** One pass of the pen instead of two, so that dashes do not cover each other. */
  readonly singleStroke?: boolean;
  /** Keeps corners where they are and only bows the edges. */
  readonly keepCorners?: boolean;
}

export interface Op {
  readonly op: 'move' | 'curve' | 'line';
  readonly data: readonly number[];
}

export interface OpSet {
  /** `outline` is stroked, `area` filled, and `pattern` the strokes of a pattern fill. */
  readonly type: 'outline' | 'area' | 'pattern';
  readonly ops: readonly Op[];
}

/** Options with the random stream a shape draws from; every part of a shape continues the same one. */
export interface Pen extends RoughOptions {
  readonly random: () => number;
}
