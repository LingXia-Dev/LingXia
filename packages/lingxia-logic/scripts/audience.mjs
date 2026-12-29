// The Rust Logic route table checks the published audience of each member.
export function audienceOf(path) {
  if (/^lx\.control\.preferences\.language(\.|$)/.test(path)) return "controlAppOrSurfaceOrNativePluginPage";
  if (/^lx\.control\.preferences(\.|$)/.test(path)) return "controlAppOrSurface";
  if (/^lx\.control(\.|$)/.test(path)) return "controlApp";
  return "any";
}
