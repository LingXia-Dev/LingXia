// Generated from the doc file by scripts/generate.mjs; do not edit.
import { Prices, RedUp } from '../../charts/src/CandlestickChart/CandlestickChart.examples';
import { t } from '@lingxia/view';
import { Lead, PageSection, Stage } from '../components/Layout';
import { doc } from '../components/docText';

export function Content() {
  return (
    <>
      <Lead text={doc("CandlestickChart.lead", "Use a candlestick chart for a price over periods, with each period's open, high, low and close.")}>
        <Prices />
      </Lead>
      <PageSection title={t('section.variants')}>
        <Stage caption={doc("CandlestickChart.examples.RedUp", "Rising periods in red")}>
          <RedUp />
        </Stage>
      </PageSection>
    </>
  );
}
