import '../../../theme/index.css';
import type { Color, FontSize } from '@lingxia/view';
import type { View } from './$types';
import type { PageConfig } from '@lingxia/logic';

export const config = {
  title: { message: 'title.specStyle' },
  orientation: 'auto',
} satisfies PageConfig;

export function render({ data }: View) {
  return (
    <page translate="no" data-testid="spec-style" className="bg-canvas gap-4 p-6">
      <vector data-testid="spec-style-vector" className="w-12 h-12" viewBox={[0, 0, 4, 4]}
        paths={[{ d: 'M0 0h4v4H0z', fill: '#f00' }, { d: 'M1 1h2v2H1z', fill: data.tint as Color }]} />
      <view data-testid="spec-style-dropped" className="h-6 rounded-md" style={{ backgroundColor: data.broken as Color, opacity: 0.9 }} />
      <view data-testid="spec-style-mix" className="h-10 rounded-md border border-line" style={{ backgroundColor: data.mix as Color }} />
      <view className="flex-row items-start gap-4 text-[10px]">
        <text data-testid="spec-style-em" className="text-[2em]">Ag</text>
        <text data-testid="spec-style-runtime-em" style={{ fontSize: data.em as FontSize }}>Ag</text>
        <text data-testid="spec-style-px" className="text-[20px]">Ag</text>
      </view>
      <text className="font-serif text-lg">Serif from the theme</text>
      <text className="font-mono text-lg">Mono from the theme</text>
      <text className="text-lg" style={{ font: data.font }}>Platform sans, small caps</text>
    </page>
  );
}
