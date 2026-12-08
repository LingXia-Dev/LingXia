// Generated from the doc file by scripts/generate.mjs; do not edit.
import { Answer } from '../../core/src/Citation/Citation.examples';
import { t } from '@lingxia/view';
import { Lead, PageSection, Stage } from '../components/Layout';
import { doc } from '../components/docText';

export function Content() {
  return (
    <>
      <Lead text={doc("Citation.lead", "Use citations to show which source backs each claim of an answer.")}>
        <Answer />
      </Lead>
    </>
  );
}
