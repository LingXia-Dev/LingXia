import type { ColorRole } from './generated/authoring.js';
import type { PaletteSlot } from './generated/palette.js';

export { defaultPalette } from './generated/palette.js';
export type { PaletteSlot } from './generated/palette.js';
export type { ColorRole } from './generated/authoring.js';

/** The role `role` draws as inside an element whose nearest surface background is `surface`, as native paints it: `line`, `line-strong` and `danger` inside `surface-raised` or `surface-overlay` take that surface's own, and `surface` and `surface-raised` on `surface-overlay` are `surface-overlay`. */
export declare function roleUnder(role: ColorRole, surface: ColorRole): PaletteSlot;
