import { useLocal } from '@lingxia/view';
import { Button } from '../Button/Button';
import { Item, ItemList } from '../Item/Item';
import { Progress, Spinner, type TransferProgress } from './Progress';

/** The app words the amount; Liuli formats no numbers. */
export function Determinate() {
  const sent = useLocal(3);
  return (
    <view className="gap-3">
      <Progress label="Uploading photos" value={sent.value} max={8} valueLabel={`${sent.value} of 8`} data-testid="upload" />
      <Button
        label="Send one more"
        size="sm"
        width="content"
        isDisabled={sent.value === 8}
        onClick={() => sent.set(sent.value + 1)}
        data-testid="more"
      />
    </view>
  );
}

/** A meter with a goal on it: the mark shows whether the day has reached it. */
export function Goal() {
  const steps = useLocal(6400);
  return (
    <view className="gap-3">
      <Progress
        label="Steps today"
        value={steps.value}
        max={10000}
        valueLabel={`${steps.value.toLocaleString('en')} of 10,000`}
        tone={steps.value >= 8000 ? 'success' : 'accent'}
        marks={[{ value: 8000, label: 'Goal' }]}
        data-testid="steps"
      />
      <Button label="Walk 1,000 more" size="sm" width="content" isDisabled={steps.value >= 10000} onClick={() => steps.set(steps.value + 1000)} data-testid="walk" />
    </view>
  );
}

export function Indeterminate() {
  return <Progress label="Preparing the export" data-testid="export" />;
}

/** A thin bar under a heading that already says what is happening. */
export function Compact() {
  return (
    <view className="gap-2">
      <text className="text-footnote font-medium text-text">Storage</text>
      <Progress label="Storage used" isLabelHidden size="sm" value={72} valueLabel="7.2 of 10 GB" data-testid="storage" />
    </view>
  );
}

export function Spinners() {
  return (
    <view className="flex-row items-center gap-4">
      <Spinner label="Loading" isLabelHidden size="sm" />
      <Spinner label="Loading messages" isLabelHidden data-testid="spinner" />
      <Spinner label="Loading" isLabelHidden size="lg" />
    </view>
  );
}

/** A whole panel that is loading says what, under the ring. */
export function LoadingMessage() {
  return (
    <view className="items-center py-6">
      <Spinner label="Loading your notes" size="lg" data-testid="loading-notes" />
    </view>
  );
}

/** The home tile. */
export function Specimen() {
  return (
    <view className="flex-row items-center gap-3">
      <Progress label="Uploading" isLabelHidden value={62} className="w-20" />
      <Progress shape="ring" label="Progress" value={66} size="sm" />
      <Spinner label="Loading" isLabelHidden size="sm" />
    </view>
  );
}

export function Sizes() {
  return (
    <view className="gap-4">
      <Progress label="Small" size="sm" value={40} />
      <Progress label="Medium" value={40} />
    </view>
  );
}

export function StateStarted() {
  return <Progress label="Sync" value={20} />;
}

export function StateHalf() {
  return <Progress label="Sync" value={50} />;
}

export function StateDone() {
  return <Progress label="Sync" value={100} />;
}

export function StateUnknown() {
  return <Progress label="Sync" />;
}

/** Meters: the fill says how the amount stands, and the words say it too. */
export function Tones() {
  return (
    <view className="gap-4">
      <Progress label="Monthly goal" value={100} valueLabel="Reached" tone="success" data-testid="tone-goal" />
      <Progress label="Storage" value={86} valueLabel="43 of 50 GB, nearly full" tone="warning" data-testid="tone-storage" />
      <Progress label="Data plan" value={100} valueLabel="Over by 1.2 GB" tone="danger" data-testid="tone-plan" />
    </view>
  );
}

/** Over a picture that is still loading, and beside quiet text. */
export function SpinnerTones() {
  return (
    <view className="gap-3">
      <view className="h-36 items-center justify-center rounded-container bg-media">
        <Spinner label="Loading the video" isLabelHidden size="xl" tone="on-media" data-testid="on-media" />
      </view>
      <view className="flex-row items-center gap-2">
        <Spinner label="Checking for updates" isLabelHidden size="sm" tone="muted" data-testid="quiet" />
        <text className="text-footnote text-muted">Checking for updates</text>
      </view>
    </view>
  );
}

// What a download's stream yields, in order: nothing yet, a size not known, then a known size from empty to full.
const yields: readonly (TransferProgress | null)[] = [
  null,
  { loaded: 1_200_000 },
  { loaded: 0, total: 10_000_000, fraction: 0 },
  { loaded: 3_100_000, total: 10_000_000, fraction: 0.31 },
  { loaded: 10_000_000, total: 10_000_000, fraction: 1 },
];
// The app words the amount; megabytes to one place, so the figures keep their width.
const megabytes = (bytes: number) => (bytes / 1_000_000).toFixed(1);

/** A transfer's progress as it streams: `progress={download.data}`, unknown until a size is known. */
export function Transfer() {
  const step = useLocal(3);
  const value = yields[step.value];
  const words = value?.total === undefined ? undefined : `${megabytes(value.loaded)} of ${megabytes(value.total)} MB`;
  return (
    <view className="gap-3">
      <Progress label="Downloading the map" progress={value} valueLabel={words} data-testid="download" />
      <Button
        label="Next value"
        size="sm"
        width="content"
        onClick={() => step.set((step.value + 1) % yields.length)}
        data-testid="next-value"
      />
    </view>
  );
}

/** A ring with a goal on a tile: the app's words in its middle. */
export function Ring() {
  return (
    <view className="flex-row items-center gap-4">
      <Progress shape="ring" label="Steps today" value={7200} max={10000} valueLabel="72%" size="lg" data-testid="ring-steps" />
      <view className="shrink min-w-0 gap-0.5">
        <text className="text-body font-medium text-text">7,200 steps</text>
        <text className="text-footnote text-muted">2,800 to your goal of 10,000</text>
      </view>
    </view>
  );
}

/** Small rings at the end of rows, where a bar has no room; without a value one spins. */
export function RingInRows() {
  return (
    <ItemList label="Uploads">
      <Item label="Harbour at dawn.jpg" description="4.2 MB" endContent={<Progress shape="ring" label="Uploading Harbour at dawn.jpg" value={64} valueLabel="64%" size="sm" data-testid="ring-row" />} />
      <Item label="Market stalls.jpg" description="3.1 MB" endContent={<Progress shape="ring" label="Uploading Market stalls.jpg" size="sm" data-testid="ring-waiting" />} />
      <Item label="Tram 28.jpg" description="5.6 MB" endContent={<Progress shape="ring" label="Uploaded Tram 28.jpg" value={100} valueLabel="Done" size="sm" tone="success" />} />
    </ItemList>
  );
}

export function RingSizes() {
  return (
    <view className="flex-row flex-wrap items-center gap-5">
      <Progress shape="ring" label="Storage used" value={40} valueLabel="40%" size="sm" />
      <Progress shape="ring" label="Storage used" value={40} valueLabel="40%" />
      <Progress shape="ring" label="Storage used" value={40} valueLabel="40%" size="lg" />
    </view>
  );
}

/** Ring meters in a tone: the words say how each stands too. */
export function RingTones() {
  return (
    <view className="flex-row flex-wrap items-center gap-5">
      <Progress shape="ring" label="Monthly goal" value={100} valueLabel="Done" tone="success" size="lg" />
      <Progress shape="ring" label="Storage" value={86} valueLabel="86%" tone="warning" size="lg" />
      <Progress shape="ring" label="Data plan" value={100} valueLabel="Over" tone="danger" size="lg" data-testid="ring-over" />
    </view>
  );
}
