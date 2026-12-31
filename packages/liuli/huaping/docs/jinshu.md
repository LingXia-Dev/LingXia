# A drawing in a document

With `@liulidesign/jinshu` installed, register `drawingBlock` with the document source in Logic.
The drawing stays in [its own source](../README.md#a-saved-drawing). The block holds its key, label and a summary for search.

```ts
// logic/reports.ts
import { lx } from '@lingxia/logic';
import { createRegistry } from '@liulidesign/jinshu/schema';
import { createJinshuSources, deviceSourceOptions, type JinshuSource } from '@liulidesign/jinshu/source';
import { drawingAttributes, drawingBlock } from '@liulidesign/huaping/jinshu';
import type { HuapingSource } from '@liulidesign/huaping/source';

const registry = createRegistry({ blocks: [drawingBlock] });
export const reports = createJinshuSources(key => ({ ...deviceSourceOptions(lx.storage, `report/${key}`), registry }));

export function addPlan(report: JinshuSource, board: HuapingSource) {
  const { key, drawing } = board.getState();
  const attributes = drawingAttributes(key, 'Plan', drawing);
  const block = { id: 'plan', type: drawingBlock.type, version: drawingBlock.version, attributes, fallback: drawingBlock.fallbackText(attributes) };
  return report.apply([{ op: 'insert', at: { end: 'doc' }, blocks: [block] }]);
}

export function updatePlan(report: JinshuSource, board: HuapingSource) {
  const { key, drawing } = board.getState();
  const attributes = drawingAttributes(key, 'Plan', drawing);
  return report.apply([{ op: 'update', id: 'plan', attributes }]);
}
```

Call `addPlan` once with the open report and drawing. After editing the drawing, call `updatePlan` to refresh
the summary and fallback text. Check each result for a refusal. The live picture follows the drawing on its own.

```ts
// pages/report/index.ts
import { definePage } from '@lingxia/logic';
import { drawings } from '../../logic/drawings';
import { reports } from '../../logic/reports';

export default definePage({ actions: { syncDoc: reports.serve, syncDrawing: drawings.serve } });
```

```tsx
// pages/report/index.tsx
import { useView } from '@lingxia/view';
import { JinshuView } from '@liulidesign/jinshu/JinshuView';
import type { BlockProps } from '@liulidesign/jinshu/schema';
import { HuapingProvider, HuapingView } from '@liulidesign/huaping/HuapingView';
import { drawingBlock } from '@liulidesign/huaping/jinshu';
import type page from './index';

function Picture({ block }: BlockProps<typeof drawingBlock>) {
  const { drawingKey, label, height = 320 } = block.attributes;
  return (
    <view style={{ height }}>
      <HuapingView drawingKey={drawingKey} label={label} dragMode="scroll" className="grow" />
    </view>
  );
}

export function render() {
  const { actions } = useView<typeof page>();
  return (
    <page>
      <HuapingProvider channel={actions.syncDrawing}>
        <JinshuView channel={actions.syncDoc} docKey="review" customBlocks={{ [drawingBlock.type]: Picture }} />
      </HuapingProvider>
    </page>
  );
}
```
