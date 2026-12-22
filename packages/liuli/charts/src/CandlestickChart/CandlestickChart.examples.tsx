import { useEnv, useLocal } from '@lingxia/view';
import { numberFormat } from '../format';
import { CandlestickChart } from './CandlestickChart';

// Twenty trading days of a made-up share, fixed so the picture is the same each time.
const days = Array.from({ length: 20 }, (_, index) => {
  const drift = 40 + index * 0.6 + Math.sin(index / 2) * 2.4;
  const open = Math.round((drift + ((index * 7) % 5) * 0.3 - 0.6) * 100) / 100;
  const close = Math.round((drift + ((index * 3) % 7) * 0.35 - 1) * 100) / 100;
  const high = Math.round((Math.max(open, close) + 0.4 + ((index * 5) % 4) * 0.25) * 100) / 100;
  const low = Math.round((Math.min(open, close) - 0.35 - ((index * 11) % 4) * 0.2) * 100) / 100;
  return { day: `${index + 1} Jun`, open, high, low, close, volume: 1200000 + ((index * 37) % 13) * 180000 };
});

/** A month of daily prices with volume: tap a day to read its open, high, low and close. */
export function Prices() {
  const { language } = useEnv();
  const day = useLocal<string | null>(null);
  return (
    <CandlestickChart
      rows={days}
      x="day"
      openField="open"
      highField="high"
      lowField="low"
      closeField="close"
      volumeField="volume"
      label="Daily share price in June"
      title="Share price"
      description="June, with volume"
      formatValue={numberFormat(language, { currency: 'USD' })}
      bind={day}
      data-testid="prices"
    />
  );
}

/** Rising periods in red, as markets in China, Japan and Korea show them. */
export function RedUp() {
  return <CandlestickChart rows={days.slice(0, 12)} x="day" openField="open" highField="high" lowField="low" closeField="close" risingColor="red" label="Daily price" title="Price" size="sm" data-testid="redup" />;
}

export function Specimen() {
  return <CandlestickChart rows={days.slice(0, 12)} x="day" openField="open" highField="high" lowField="low" closeField="close" label="Daily price" size="xs" className="w-28 self-center" />;
}
