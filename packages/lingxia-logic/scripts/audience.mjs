// Who may call a member follows from where it lives: `lx.control` is the Control app's, and
// its `preferences` also admit control surfaces. The Rust route table is asserted against it.
export function audienceOf(path) {
  if (/^lx\.control\.preferences(\.|$)/.test(path)) return "controlAppOrSurface";
  if (/^lx\.control(\.|$)/.test(path)) return "controlApp";
  return "any";
}
