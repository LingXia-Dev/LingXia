// Generated from the doc file by scripts/generate.mjs; do not edit.
import { Orders } from '../../core/src/ListDetail/ListDetail.examples';
import { t } from '@lingxia/view';
import { Lead, PageSection, Stage } from '../components/Layout';
import { doc } from '../components/docText';

export function Content() {
  return (
    <>
      <Lead text={doc("ListDetail.lead", "Use ListDetail when choosing a row in a list opens its record: side by side on a wide or unfolded screen, one over the other on a phone, with Back.")} bare>
        <Orders />
      </Lead>
    </>
  );
}
