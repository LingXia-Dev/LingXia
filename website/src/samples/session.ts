// A recorded lxdev session on samples/packing.tsx in the LingXia Runner (0.40.0), trimmed to the lines
// that matter. Record it again when the CLI's output changes; do not edit the output by hand.
type Line = { cmd: string; out?: undefined } | { out: string; cmd?: undefined };

export const SESSION: Line[] = [
  { cmd: 'lingxia dev --background' },
  { out: 'Dev session ready.' },
  { cmd: 'lxdev page snapshot' },
  { out: '- button "Tent and poles ✓" [ref=e17]' },
  { out: '- button "Sleeping bags ✓" [ref=e20]' },
  { out: '- button "Stove and fuel" [ref=e23]' },
  { out: '- button "Rain jackets" [ref=e26]' },
  { out: '- button "First-aid kit" [ref=e29]' },
  { out: '- textbox "New item" [ref=e33]' },
  { out: '- button "Add" [ref=e34] [disabled]' },
  { cmd: 'lxdev page click --ref e23' },
  { cmd: 'lxdev test tests/pages/packing.test.ts' },
  { out: '→ [1/1] packing an item checks it off' },
  { out: '✓ passed packing an item checks it off [gpu] (0.80s)' },
  { out: '1 passed, 0 failed, 0 skipped, 0 timeout, 0 xfail, 0 xpass (1 cases, 0.8s)' },
];
