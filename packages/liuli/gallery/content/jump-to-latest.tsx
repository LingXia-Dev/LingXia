// Generated from the doc file by scripts/generate.mjs; do not edit.
import { Follow } from '../../core/src/JumpToLatest/JumpToLatest.examples';
import { t } from '@lingxia/view';
import { Lead, PageSection, Stage } from '../components/Layout';
import { doc } from '../components/docText';

export function Content() {
  return (
    <>
      <Lead text={doc("JumpToLatest.lead", "Use it with a List that grows while it is read, such as a conversation or a log.")}>
        <Follow />
      </Lead>
    </>
  );
}
