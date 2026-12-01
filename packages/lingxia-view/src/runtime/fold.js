// A modal layer keeps to one screen of a dual-screen device, so the hinge never cuts a dialog:
// across a vertical hinge the start screen; across a horizontal one the lower half, where the
// hands are on a half-folded device. How far each physical edge of the layer moves in, or null
// where no hinge crosses the page.
export function foldInsets(env, rtl) {
  const hinge = env?.hinge, viewport = env?.viewport;
  if (!hinge || !viewport) return null;
  if (hinge.orientation === 'vertical') {
    return rtl
      ? { top: 0, right: 0, bottom: 0, left: Math.max(0, hinge.x + hinge.width) }
      : { top: 0, right: Math.max(0, viewport.width - hinge.x), bottom: 0, left: 0 };
  }
  return { top: Math.max(0, hinge.y + hinge.height), right: 0, bottom: 0, left: 0 };
}

/** `insets` grown to clear the fold: each edge is the larger of the two, logical edges included. */
export function clearOfFold(insets, fold, rtl) {
  if (!fold) return insets;
  const edge = side => Math.max(insets?.[side] ?? 0, fold[side]);
  const grown = { top: edge('top'), right: edge('right'), bottom: edge('bottom'), left: edge('left') };
  return { ...grown, inlineStart: rtl ? grown.right : grown.left, inlineEnd: rtl ? grown.left : grown.right };
}
