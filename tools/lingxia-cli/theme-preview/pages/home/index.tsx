import { reveal, useEnv, useLocal } from '@lingxia/view';
import { Badge } from '@liulidesign/core/Badge';
import { Banner } from '@liulidesign/core/Banner';
import { Button } from '@liulidesign/core/Button';
import { Card } from '@liulidesign/core/Card';
import { Checkbox } from '@liulidesign/core/Checkbox';
import { IconButton } from '@liulidesign/core/IconButton';
import { Item, ItemList } from '@liulidesign/core/Item';
import { Link } from '@liulidesign/core/Link';
import { MessageBubble } from '@liulidesign/core/MessageBubble';
import { NavList } from '@liulidesign/core/NavList';
import { Slider } from '@liulidesign/core/Slider';
import { Switch } from '@liulidesign/core/Switch';
import { Tabs } from '@liulidesign/core/Tabs';
import { TextInput } from '@liulidesign/core/TextInput';
import { BarChart } from '@liulidesign/charts/BarChart';
import { word } from './words';

const proofs = [
  { file: 'cover', tone: 'success', status: 'ready' },
  { file: 'inside', tone: 'info', status: 'review' },
  { file: 'index', tone: 'warning', status: 'waiting' },
] as const;

function Heading({ title }: { title: string }) {
  return <text role="heading" aria-level={2} className="text-callout font-semibold">{title}</text>;
}

function Overview() {
  const selected = useLocal('inside');
  return (
    <view className="gap-4 min-w-0">
      <Card>
        <Heading title={word('progress')} />
        <BarChart label={word('progress')} size="xs" layout="stacked" x="day"
          rows={[
            { day: word('start'), ready: 12, review: 8, waiting: 28 },
            { day: word('middle'), ready: 24, review: 10, waiting: 14 },
            { day: word('end'), ready: 36, review: 8, waiting: 4 },
          ]}
          y={proofs.map(({ status }) => ({ field: status, label: word(status) }))} />
      </Card>
      <view className="gap-2">
        <Heading title={word('files')} />
        <ItemList label={word('files')} density="compact">
          {proofs.map(({ file, tone, status }) => (
            <Item key={file} label={word(file)} selected={selected.value === file}
              onClick={() => selected.set(file)} data-testid={file}
              endContent={<Badge size="sm" tone={tone} label={word(status)} />} />
          ))}
        </ItemList>
      </view>
      <view className="gap-3">
        <Heading title={word('team')} />
        <MessageBubble text={word('question')} />
        <MessageBubble side="end" text={word('answer')} />
      </view>
    </view>
  );
}

function PrintRun() {
  const stock = useLocal<string | null>(null);
  const copies = useLocal('80');
  const ink = useLocal(65);
  const duplex = useLocal(true);
  const proof = useLocal(true);
  const saved = useLocal(false);
  const started = useLocal(false);
  const edited = () => {
    saved.set(false);
    started.set(false);
  };
  const invalid = !/^\d+$/.test(copies.value) || Number(copies.value) < 100;
  const reset = () => {
    stock.set(null);
    copies.set('80');
    ink.set(65);
    duplex.set(true);
    proof.set(true);
    edited();
  };
  return (
    <view id="details" className="min-w-0">
      <Card>
        <view className="flex-row flex-wrap items-center justify-between gap-2">
          <Heading title={word('details')} />
          {invalid && <Badge tone="danger" label={word('blocked')} />}
        </view>
        <TextInput label={word('stock')} value={stock.value ?? word('matte')}
          onChange={value => { stock.set(value); edited(); }} />
        <TextInput label={word('copies')} bind={copies} onChange={edited} inputMode="numeric" data-testid="copies"
          status={invalid ? { type: 'error', message: word('error') } : undefined} />
        <Slider bind={ink} onChange={edited} label={word('ink')} valueLabel={`${ink.value}%`} />
        <Switch label={word('double')} bind={duplex} onChange={edited} />
        <Checkbox label={word('proof')} bind={proof} onChange={edited} />
        <Button label={word(saved.value ? 'saved' : 'save')} variant="primary" width="fill"
          onClick={() => saved.set(true)} />
        <view className="flex-row flex-wrap gap-2 justify-between">
          <Button label={word('reset')} variant="ghost" onClick={reset} />
          <Button label={word(started.value ? 'started' : 'submit')} disabled={invalid || started.value}
            onClick={() => started.set(true)} />
        </view>
      </Card>
    </view>
  );
}

function Updates({ discard }: { discard: () => void }) {
  const open = useLocal(true);
  return (
    <view id="notes" className="gap-4 min-w-0">
      <view className="gap-3">
        <Heading title={word('notes')} />
        {(['neutral', 'info', 'success', 'warning', 'danger'] as const).map(tone =>
          <Banner key={tone} tone={tone} title={word(tone)} data-testid={`notice-${tone}`} />
        )}
      </view>
      {open.value ? (
        <Card variant="floating" className="bg-surface-overlay rounded-dialog" data-testid="confirmation">
          <view role="group" aria-label={word('remove')} className="gap-3">
            <Heading title={word('remove')} />
            <text className="text-body text-muted">{word('consequence')}</text>
            <view className="flex-row flex-wrap justify-end gap-2 pt-2">
              <Button label={word('keep')} variant="secondary" onClick={() => open.set(false)} />
              <Button label={word('discard')} variant="destructive" onClick={() => { discard(); open.set(false); }} />
            </view>
          </view>
        </Card>
      ) : <Button label={word('reopen')} onClick={() => open.set(true)} />}
    </view>
  );
}

export function render() {
  const { appearance, highContrast, sizeClass, viewport } = useEnv();
  const look = `${highContrast ? 'high-contrast-' : ''}${appearance}`;
  const regular = sizeClass === 'regular';
  const current = useLocal('overview');
  const draft = useLocal(0);
  const items = [
    { value: 'overview', icon: 'home', label: word('overview') },
    { value: 'details', icon: 'file', label: word('details') },
    { value: 'notes', icon: 'notifications', label: word('notes') },
  ] as const;
  const go = (id: string) => {
    current.set(id);
    reveal(id, { block: 'start' });
  };
  return (
    <page className="bg-canvas text-text">
      <view className="flex-1 min-h-0 flex-row" data-testid={`sample-${look}`}>
        {regular && (
          <view className="w-44 shrink-0 gap-6 py-8 px-3 border-e border-line bg-surface">
            <text className="px-3 text-callout font-semibold">{word('workspace')}</text>
            <NavList label={word('workspace')} sections={[{ id: 'desk', items }]}
              value={current.value} onChange={go} data-testid="sidebar" />
          </view>
        )}
        <scroll className="flex-1 min-w-0" data-testid="workspace">
          <view id="overview" className="gap-4 p-4 regular:px-8 regular:py-5 w-full max-w-[1260px] self-center">
            <view className="gap-2">
              <view className="relative gap-2 pe-14">
                <view className="flex-row flex-wrap gap-2">
                  <Badge label={word('edition')} hue={1} />
                  <Badge label={word('process')} hue={2} />
                  <Badge label={word('format')} hue={3} />
                </view>
                <text role="heading" aria-level={1} className="text-display font-semibold break-words">{word('title')}</text>
                <IconButton icon="settings" label={word('details')} variant="glass" className="absolute end-0 top-2"
                  onClick={() => go('details')} />
              </view>
              <text className="text-body text-muted">{word('intro')}<Link label={word('link')} onClick={() => go('notes')} /></text>
            </view>
            <view className={viewport.width >= 1160 ? 'grid grid-cols-3 gap-6 items-start'
              : viewport.width >= 900 ? 'grid grid-cols-2 gap-6 items-start' : 'gap-5'}>
              <Overview />
              <PrintRun key={draft.value} />
              <Updates discard={() => draft.set(draft.value + 1)} />
            </view>
          </view>
        </scroll>
      </view>
      {!regular && <Tabs label={word('workspace')} items={items} value={current.value}
        onChange={go} className="shrink-0 bg-surface" data-testid="tabs" />}
    </page>
  );
}
