import { JinshuEditor } from '@liulidesign/jinshu/JinshuEditor';
import type { AnyJinshuOp, JinshuDocument } from '@liulidesign/jinshu/schema';

// Test harness: the editor in controlled mode; the test gives each document back.
// The document is made outside the page's realm, so what it holds is copied before an action takes it.
export function render({ data, actions }: { data: { doc: JinshuDocument }; actions: { ops: (ops: readonly AnyJinshuOp[]) => void; change: (doc: JinshuDocument) => void } }) {
  return (
    <page>
      <scroll className="grow">
        <JinshuEditor doc={data.doc} onOps={ops => actions.ops(JSON.parse(JSON.stringify(ops)))} onChange={doc => actions.change(JSON.parse(JSON.stringify(doc)))} confirmLeave={false} data-testid="editor" />
      </scroll>
    </page>
  );
}
