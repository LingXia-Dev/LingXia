// A recorded lxdev session on capture/pages/packing in the LingXia Runner (0.41.0), once in each language,
// trimmed to the lines that matter. Record it again when the CLI's output changes; do not edit it by hand.
import testEn from '../../capture/tests/pages/packing.test.ts?raw';
import testZh from '../../capture/tests/pages/packing.zh.test.ts?raw';
import type { Lang } from '~/i18n/ui';

type Line = { cmd: string; out?: undefined } | { out: string; cmd?: undefined };

const session = (rows: string[], ref: string, test: string): Line[] => [
  { cmd: 'lingxia dev --background' },
  { out: 'Dev session ready.' },
  { cmd: 'lxdev page snapshot' },
  ...rows.map((out) => ({ out })),
  { out: '…' },
  { cmd: `lxdev page click --ref ${ref}` },
  { cmd: `lxdev test ${test}` },
];

export const SESSION: Record<Lang, Line[]> = {
  en: [
    ...session(['- button "Tent and poles ✓" [ref=e10261]', '- button "Sleeping bags ✓" [ref=e10264]', '- button "Stove and fuel" [ref=e10267]'], 'e10267', 'tests/pages/packing.test.ts'),
    { out: '✓ passed in 0.9s' },
  ],
  zh: [
    ...session(['- button "帐篷和支杆 ✓" [ref=e25601]', '- button "睡袋 ✓" [ref=e25604]', '- button "炉子和燃料" [ref=e25607]'], 'e25607', 'tests/pages/packing.zh.test.ts'),
    { out: '✓ passed in 0.9s' },
  ],
};

export const TEST: Record<Lang, string> = { en: testEn.trimEnd(), zh: testZh.trimEnd() };
