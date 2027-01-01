// The render helpers of Liuli core's test harness, bound to this package.
import { fileURLToPath } from 'node:url';
import { harnessFor } from '../../../core/src/testing/harness.mjs';

export const { renderPage, renderExample, described } = harnessFor(
  fileURLToPath(new URL('../..', import.meta.url)),
  [fileURLToPath(new URL('../../../jinshu', import.meta.url))],
);

export const zh = { env: { language: 'zh-CN' } };

/** Gives a board its size, as the device does, and its canvases theirs; returns what they then drew. */
export function layBoard(screen, testId, width = 800, height = 600) {
  screen.layout(screen.getByTestId(testId), { width, height });
  return drawn(screen);
}

/** Lays out every canvas on screen and takes what they recorded: numbers, colors and texts of each. */
export function drawn(screen) {
  // Asked for again each time: an answer from Logic may render the page anew in between.
  const canvases = () => screen.queryAll(node => node.tag === 'canvas');
  for (let i = 0; i < canvases().length; i++) {
    const canvas = canvases()[i];
    const { width = 800, height = 600 } = canvas.props;
    if (typeof width === 'number') screen.layout(canvas, { width, height: typeof height === 'number' ? height : 600 });
    else screen.layout(canvas, { width: 800, height: 600 });
  }
  return screen.host.__lingxiaTakeCanvas().map(([id, isAppended, ops, styles, texts]) => ({ id, isAppended, ops: [...ops], styles, texts }));
}
