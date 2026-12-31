import type { IconDefinition, IconRef } from '@liulidesign/core/Icon';
import type { Tool } from '../edit/act';

const own = (...paths: string[]): IconRef => ({ paths });
const stroked = (width: number): IconRef => ({ paths: [{ d: 'M5 12h14', stroke: 'currentColor', strokeWidth: width, strokeLinecap: 'round' }] });

const box = 'M5 5h14v14H5z';

export const toolIcons: Record<Tool | 'image', IconRef> = {
  select: own('M6 4l12.5 7.2-5.6 1.4-2.8 5.2z'),
  hand: own('M8 13V6.5a1.5 1.5 0 0 1 3 0V11', 'M11 10.5v-5a1.5 1.5 0 0 1 3 0V11', 'M14 7a1.5 1.5 0 0 1 3 0v5', 'M17 9.5a1.5 1.5 0 0 1 3 0V14a6.5 6.5 0 0 1-6.5 6.5h-1.6a6 6 0 0 1-4.6-2.2L4 14.3a1.5 1.5 0 0 1 2.2-2L8 14'),
  rectangle: own('M6 6h12a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H6a2 2 0 0 1-2-2V8a2 2 0 0 1 2-2z'),
  diamond: own('M11 4.4a1.4 1.4 0 0 1 2 0l6.6 6.6a1.4 1.4 0 0 1 0 2L13 19.6a1.4 1.4 0 0 1-2 0L4.4 13a1.4 1.4 0 0 1 0-2z'),
  ellipse: 'circle',
  arrow: own('M5 19L19 5', 'M10 5h9v9'),
  line: own('M5 19L19 5'),
  pen: 'edit',
  text: own('M6 7V5h12v2', 'M12 5v14', 'M9.5 19h5'),
  stickynote: own('M6 4h12a2 2 0 0 1 2 2v8l-6 6H6a2 2 0 0 1-2-2V6a2 2 0 0 1 2-2z', 'M20 14h-4a2 2 0 0 0-2 2v4'),
  frame: own('M8 3v18', 'M16 3v18', 'M3 8h18', 'M3 16h18'),
  eraser: own('M13.5 5.5l5 5a1.5 1.5 0 0 1 0 2L12 19H8l-3.5-3.5a1.5 1.5 0 0 1 0-2l8-8a1 1 0 0 1 1 0z', 'M9 9.5l5.5 5.5', 'M12 19h7'),
  laser: own('M4.4 16.4l7.4-7.4 3.2 3.2-7.4 7.4a1.2 1.2 0 0 1-1.7 0l-1.5-1.5a1.2 1.2 0 0 1 0-1.7z', 'M14.5 3.5v2.5', 'M18 9.5h2.5', 'M17 7l2.5-2.5'),
  image: 'image',
};

export const sizeIcon = own('M4 8V4h4', 'M20 16v4h-4', 'M4 4l16 16');
export const shelfIcon = own('M5 4h5v5H5z', 'M16.5 4a2.5 2.5 0 1 1 0 5 2.5 2.5 0 0 1 0-5z', 'M7.5 14l3 5h-6z', 'M14 14.5h5v5h-5z');
export const dropperIcon = own('M4 20l1-4 8-8 3 3-8 8z', 'M11.5 6.5l6 6', 'M13.5 8.5l3.4-3.4a1.9 1.9 0 0 1 2.7 2.7l-3.3 3.3');
export const brushIcon = own('M6 4h11a1 1 0 0 1 1 1v4a1 1 0 0 1-1 1H6a1 1 0 0 1-1-1V5a1 1 0 0 1 1-1z', 'M18 7h2v5h-8v3', 'M10.5 15h3v5h-3z');

export const fillIcons: Record<string, IconRef> = {
  hachure: own(box, 'M5 11l6-6', 'M5 17L17 5', 'M9 19L19 9', 'M15 19l4-4'),
  'cross-hatch': own(box, 'M5 12l7-7', 'M5 19L19 5', 'M12 19l7-7', 'M12 5l7 7', 'M5 5l14 14', 'M5 12l7 7'),
  zigzag: own(box, 'M5 11l5-5-2 8 8-8-5 12 7-7'),
  solid: { paths: [{ d: box, fill: 'currentColor', stroke: 'currentColor', strokeWidth: 1.5, strokeLinejoin: 'round' }] },
};

export const widthIcons = { thin: stroked(1), bold: stroked(2.5), extra: stroked(4.5) };

export const lineIcons: Record<string, IconRef> = {
  solid: own('M4 12h16'),
  dashed: own('M4 12h4', 'M10 12h4', 'M16 12h4'),
  dotted: own('M4.5 12h.01', 'M8.25 12h.01', 'M12 12h.01', 'M15.75 12h.01', 'M19.5 12h.01'),
};

/** How loose the hand is, never how thick the line. */
export const roughnessIcons = {
  neat: own('M4 17L20 7'),
  sketched: own('M4 16c2.5-6 5-6 7-3s4.5 2.5 9-6'),
  loose: own('M3.5 17.5C8 8 14 15 20.5 5.5', 'M4 11c5-3.5 9 8.5 16 3.5'),
};

export const cornerIcons = { sharp: own('M6 19V6h13'), round: own('M6 19v-5a8 8 0 0 1 8-8h5') };
export const arrowIcons = {
  straight: own('M5 18L18 6', 'M12 6h6v6'),
  curved: own('M5 18C5 11 9 8 18 8', 'M14 4l4 4-4 4'),
  elbow: own('M5 18V8h13', 'M14 4l4 4-4 4'),
};

/** Where the selection does not agree: half one, half another. */
export const mixedIcon: IconDefinition = { paths: ['M4 12a8 8 0 1 0 16 0a8 8 0 1 0-16 0', { d: 'M12 4a8 8 0 0 1 0 16z', fill: 'currentColor' }] };
export const mixedHeadIcon: IconRef = own('M4 12h6', 'M14 12h6');

const head = (...paths: string[]) => own('M4 12h16', ...paths);
export const endHeadIcons: Record<string, IconRef> = {
  none: head(), arrow: head('M14 6l6 6-6 6'), triangle: head('M12 7l8 5-8 5z'), circle: own('M4 12h10', 'M14 12a3 3 0 1 0 6 0a3 3 0 1 0-6 0'), bar: head('M20 6v12'),
  triangle_outline: own('M4 12h8', 'M12 7l8 5-8 5z'), circle_outline: own('M4 12h10', 'M14 12a3 3 0 1 0 6 0a3 3 0 1 0-6 0'), diamond: { paths: ['M4 12h8', { d: 'M12 12l4-4 4 4-4 4z', fill: 'currentColor' }] }, diamond_outline: own('M4 12h8', 'M12 12l4-4 4 4-4 4z'),
  cardinality_one: head('M17 7v10'), cardinality_many: head('M13 12l7-5', 'M13 12l7 5'), cardinality_one_or_many: head('M13 12l7-5', 'M13 12l7 5', 'M11 7v10'), cardinality_exactly_one: head('M17 7v10', 'M13 7v10'),
  cardinality_zero_or_one: own('M4 12h5', 'M9 12a2.5 2.5 0 1 0 5 0a2.5 2.5 0 1 0-5 0', 'M14 12h6', 'M17 7v10'), cardinality_zero_or_many: own('M4 12h4', 'M8 12a2.5 2.5 0 1 0 5 0a2.5 2.5 0 1 0-5 0', 'M13 12h7', 'M13 12l7-5', 'M13 12l7 5'),
};
export const startHeadIcons: Record<string, IconRef> = {
  none: head(), arrow: head('M10 6l-6 6 6 6'), triangle: head('M12 7l-8 5 8 5z'), circle: own('M10 12h10', 'M4 12a3 3 0 1 0 6 0a3 3 0 1 0-6 0'), bar: head('M4 6v12'),
  triangle_outline: own('M20 12h-8', 'M12 7l-8 5 8 5z'), circle_outline: own('M10 12h10', 'M4 12a3 3 0 1 0 6 0a3 3 0 1 0-6 0'), diamond: { paths: ['M20 12h-8', { d: 'M12 12l-4-4-4 4 4 4z', fill: 'currentColor' }] }, diamond_outline: own('M20 12h-8', 'M12 12l-4-4-4 4 4 4z'),
  cardinality_one: head('M7 7v10'), cardinality_many: head('M11 12l-7-5', 'M11 12l-7 5'), cardinality_one_or_many: head('M11 12l-7-5', 'M11 12l-7 5', 'M13 7v10'), cardinality_exactly_one: head('M7 7v10', 'M11 7v10'),
  cardinality_zero_or_one: own('M20 12h-5', 'M10 12a2.5 2.5 0 1 0 5 0a2.5 2.5 0 1 0-5 0', 'M10 12H4', 'M7 7v10'), cardinality_zero_or_many: own('M20 12h-4', 'M11 12a2.5 2.5 0 1 0 5 0a2.5 2.5 0 1 0-5 0', 'M11 12H4', 'M11 12l-7-5', 'M11 12l-7 5'),
};

export const alignIcons: Record<string, IconRef> = {
  left: own('M4 6h16', 'M4 12h10', 'M4 18h13'), center: own('M4 6h16', 'M7 12h10', 'M5.5 18h13'), right: own('M4 6h16', 'M10 12h10', 'M7 18h13'),
};

export const verticalIcons: Record<string, IconRef> = {
  top: own('M4 5h16', 'M12 20V9', 'M8 13l4-4 4 4'), middle: own('M4 12h16', 'M12 3v5', 'M9.5 6l2.5 2.5L14.5 6', 'M12 21v-5', 'M9.5 18l2.5-2.5 2.5 2.5'), bottom: own('M4 19h16', 'M12 4v11', 'M8 11l4 4 4-4'),
};

export const arrangeIcons = {
  left: own('M4 4v16', 'M8 7h11v3H8z', 'M8 14h7v3H8z'), center: own('M12 4v3', 'M12 10v4', 'M12 17v3', 'M6 7h12v3H6z', 'M8 14h8v3H8z'), right: own('M20 4v16', 'M5 7h11v3H5z', 'M9 14h7v3H9z'),
  top: own('M4 4h16', 'M7 8h3v11H7z', 'M14 8h3v7h-3z'), middle: own('M4 12h3', 'M10 12h4', 'M17 12h3', 'M7 6h3v12H7z', 'M14 8h3v8h-3z'), bottom: own('M4 20h16', 'M7 5h3v11H7z', 'M14 9h3v7h-3z'),
  x: own('M4 5v14', 'M20 5v14', 'M10 8h4v8h-4z'), y: own('M5 4h14', 'M5 20h14', 'M8 10h8v4H8z'),
} as const satisfies Record<string, IconRef>;

/** Two sheets for a second one on the board, a clipboard for what goes elsewhere. */
export const duplicateIcon: IconRef = own('M9 9h11v11H9z', 'M5 15H4V4h11v1', 'M14.5 12v5', 'M12 14.5h5');
export const cropIcon: IconRef = own('M7 3v12a2 2 0 0 0 2 2h12', 'M3 7h12a2 2 0 0 1 2 2v12');
export const cutIcon: IconRef = own('M4 6.5a2.5 2.5 0 1 0 5 0a2.5 2.5 0 1 0-5 0', 'M4 17.5a2.5 2.5 0 1 0 5 0a2.5 2.5 0 1 0-5 0', 'M8.5 8.5L20 19', 'M8.5 15.5L20 5');
