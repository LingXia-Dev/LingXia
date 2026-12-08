// Generated from the doc file by scripts/generate.mjs; do not edit.
import { Zoom } from '../../charts/src/ChartOverview/ChartOverview.examples';
import { t } from '@lingxia/view';
import { Lead, PageSection, Stage } from '../components/Layout';
import { doc } from '../components/docText';

export function Content() {
  return (
    <>
      <Lead text={doc("ChartOverview.lead", "Use an overview under a chart of a long series, so people can zoom into part of it and move along.")}>
        <Zoom />
      </Lead>
    </>
  );
}
