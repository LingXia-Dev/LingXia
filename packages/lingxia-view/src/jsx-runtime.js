// The automatic JSX runtime, for code compiled with `jsxImportSource: "@lingxia/view"`. The View
// compiler itself emits `h` calls; this serves a package published already compiled.
import { h, Fragment } from './runtime/nodes.js';

export { Fragment };

export function jsx(type, props, key) {
  const { children, ...rest } = props ?? {};
  if (key !== undefined) rest.key = key;
  return children === undefined ? h(type, rest) : h(type, rest, children);
}

// `children` is the array of a tag's several children, spread as `h` takes them.
export function jsxs(type, props, key) {
  const { children, ...rest } = props ?? {};
  if (key !== undefined) rest.key = key;
  return h(type, rest, ...children);
}
