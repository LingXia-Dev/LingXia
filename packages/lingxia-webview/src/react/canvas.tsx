import * as React from "react";
import { attachCanvas, type CanvasController, type CanvasHandle, type CanvasOptions } from "../canvas/index.js";

export interface CanvasProps extends CanvasOptions, Omit<React.HTMLAttributes<HTMLDivElement>, "children"> {
  /** `draw` and `append` from handlers, as the View's `useCanvas()`. */
  ref?: React.Ref<CanvasHandle>;
}

/**
 * The View's `<canvas>` for a WebView page: `paint`, `paintFrame`, `frameRate` and a ref with
 * `draw`/`append`, drawn with the same `CanvasContext`. It fills its box; give it a size.
 */
export function Canvas({ paint, paintFrame, frameRate, ref, ...rest }: CanvasProps) {
  const host = React.useRef<HTMLDivElement>(null);
  const controller = React.useRef<CanvasController | null>(null);
  React.useLayoutEffect(() => {
    const attached = attachCanvas(host.current!);
    controller.current = attached;
    return () => {
      attached.destroy();
      controller.current = null;
    };
  }, []);
  // Every render, as the View's `paint` runs on each render.
  React.useLayoutEffect(() => {
    controller.current?.update({ paint, paintFrame, frameRate });
  });
  React.useImperativeHandle(
    ref,
    () => ({
      draw: (fn) => controller.current?.draw(fn),
      append: (fn) => controller.current?.append(fn),
    }),
    [],
  );
  return <div role={rest["aria-label"] ? "img" : undefined} {...rest} ref={host} />;
}
