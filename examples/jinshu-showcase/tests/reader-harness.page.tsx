import { JinshuView } from '@liulidesign/jinshu/JinshuView';
import type { JinshuDocument, JinshuProgress } from '@liulidesign/jinshu/schema';

// Test harness: the reader, with copy on unless `noCopy`, and saved progress.
export function render({
  data,
}: {
  data: { doc: JinshuDocument; noCopy?: boolean; progress?: JinshuProgress };
}) {
  return (
    <page>
      <scroll className="grow">
        <JinshuView
          doc={data.doc}
          progress={data.progress}
          hasCodeCopyButton={!data.noCopy}
          data-testid="reader"
        />
      </scroll>
    </page>
  );
}
