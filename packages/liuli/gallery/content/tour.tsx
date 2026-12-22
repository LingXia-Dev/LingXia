// Generated from the doc file by scripts/generate.mjs; do not edit.
import { Welcome } from '../../core/src/Tour/Tour.examples';
import { t } from '@lingxia/view';
import { Lead, PageSection, Stage } from '../components/Layout';
import { doc } from '../components/docText';

export function Content() {
  return (
    <>
      <Lead text={doc("Tour.lead", "Use a tour to point out a few things the first time someone arrives.")}>
        <Welcome />
      </Lead>
    </>
  );
}
