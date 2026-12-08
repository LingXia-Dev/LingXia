import { JinshuView } from '@liulidesign/jinshu/JinshuView';
import type { JinshuDocument, JinshuProgress } from '@liulidesign/jinshu/schema';

// Test harness: the reader, with copy on unless `noCopy`, and resume.
export function render({
  data,
}: {
  data: { doc: JinshuDocument; noCopy?: boolean; resume?: JinshuProgress };
}) {
  return (
    <page>
      <scroll className="grow">
        <JinshuView
          doc={data.doc}
          resume={data.resume}
          hasCodeCopyButton={!data.noCopy}
          data-testid="reader"
        />
      </scroll>
    </page>
  );
}
