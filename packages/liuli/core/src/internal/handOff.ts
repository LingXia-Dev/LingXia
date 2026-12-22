import { useElement, type ElementHandle } from '@lingxia/view';

/**
 * Focus for a control a press replaces, as Resolve becomes Reopen: give both `ref`, and wrap the press in `then`.
 * Focus lands on whichever is mounted after the press, so keyboard and screen reader users stay where they were;
 * a tap moves it too, but draws no ring.
 */
export function useHandOff(): { ref: ElementHandle; then: (act: () => void) => () => void } {
  const ref = useElement();
  return { ref, then: act => () => { act(); ref.focus(); } };
}
