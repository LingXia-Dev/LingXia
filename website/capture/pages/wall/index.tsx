import { useEnv, useLocal } from '@lingxia/view';
import type { Child, PageConfig } from '@lingxia/view';
import { GaugeChart } from '@liulidesign/charts/GaugeChart';
import { Sparkline } from '@liulidesign/charts/Sparkline';
import { Stat } from '@liulidesign/charts/Stat';
import { Badge } from '@liulidesign/core/Badge';
import { Banner } from '@liulidesign/core/Banner';
import { Button } from '@liulidesign/core/Button';
import { Calendar } from '@liulidesign/core/Calendar';
import { Checkbox } from '@liulidesign/core/Checkbox';
import { Item, ItemList } from '@liulidesign/core/Item';
import { Kbd } from '@liulidesign/core/Kbd';
import { MessageBubble } from '@liulidesign/core/MessageBubble';
import { MetadataList } from '@liulidesign/core/MetadataList';
import { NumberInput } from '@liulidesign/core/NumberInput';
import { Pagination } from '@liulidesign/core/Pagination';
import { Progress } from '@liulidesign/core/Progress';
import { RadioGroup } from '@liulidesign/core/RadioGroup';
import { SearchField } from '@liulidesign/core/SearchField';
import { Slider } from '@liulidesign/core/Slider';
import { StatusDot } from '@liulidesign/core/StatusDot';
import { Stepper } from '@liulidesign/core/Stepper';
import { Switch } from '@liulidesign/core/Switch';
import { Table } from '@liulidesign/core/Table';
import { Tabs } from '@liulidesign/core/Tabs';
import { TextInput } from '@liulidesign/core/TextInput';
import { TimeInput } from '@liulidesign/core/TimeInput';
import { Token, TokenList } from '@liulidesign/core/Token';
import { TreeList } from '@liulidesign/core/TreeList';
import { words } from '../../shared/words';

export const config = { navigationBar: 'none' } satisfies PageConfig;

const nothing = () => undefined;

function Tile({ children }: { children: Child }) {
  return <view className="gap-4 rounded-2xl border border-line bg-surface p-4">{children}</view>;
}
function Column({ children }: { children: Child }) {
  return <view className="grow basis-0 gap-4">{children}</view>;
}

/** Many components side by side: the picture of the components section, at a desktop window's size. */
export function render() {
  const w = words(useEnv().language).wall;
  const offline = useLocal(true), pace = useLocal(55), stay = useLocal<string | null>('hut'), people = useLocal<number | null>(3);
  const meal = useLocal(true), dog = useLocal(false), email = useLocal(''), at = useLocal<string | null>('08:00'), query = useLocal('');
  const step = useLocal(1), day = useLocal<string | null>('2027-06-19'), page = useLocal(2), tab = useLocal('0'), file = useLocal<string | null>(w.files[2]!);
  return (
    <page title={w.title} className="flex-row gap-4 overflow-hidden bg-canvas p-4">
      <Column>
        <Tile><Calendar label={w.date} bind={day} today="2027-06-07" /></Tile>
        <Tile>
          <view className="flex-row flex-wrap gap-2">
            <Button label={w.save} variant="primary" onClick={nothing} />
            <Button label={w.share} variant="tonal" startIcon="share" onClick={nothing} />
            <Button label={w.skip} variant="ghost" onClick={nothing} />
          </view>
          <view className="flex-row flex-wrap gap-2">
            <Badge label={w.badges[0]!} tone="accent" /><Badge label={w.badges[1]!} tone="success" /><Badge label={w.badges[2]!} tone="info" /><Badge label={w.badges[3]!} tone="danger" />
          </view>
        </Tile>
        <Tile><RadioGroup bind={stay} label={w.stay} items={w.stays.map(([value, label, description]) => ({ value: value!, label: label!, description: description! }))} /></Tile>
        <Tile>
          {w.keys.map(([label, keys]) => <view key={label!} className="flex-row items-center justify-between"><text className="text-base text-text">{label}</text><Kbd keys={keys!.split(' ')} label={keys!} /></view>)}
        </Tile>
      </Column>
      <Column>
        <Tile><Stat label={w.walk} value={w.walked} delta="12%" deltaDirection="up" deltaLabel={w.up} chart={<Sparkline values={[9, 12, 11, 15, 14, 18, 17, 22, 26]} variant="area" curve="smooth" hasEndDot tone="positive" label={w.up} />} /></Tile>
        <Tile>
          <Slider bind={pace} label={w.pace} valueLabel={w.paceValue} />
          <Switch bind={offline} label={w.offline} description={w.offlineNote} />
          <Checkbox bind={meal} label={w.meal} />
          <Checkbox bind={dog} label={w.dog} />
        </Tile>
        <Table label={w.table} keyField="id" columns={[{ field: 'name', header: w.cols[0]!, width: '2fr' }, { field: 'length', header: w.cols[1]!, align: 'end' }, { field: 'climb', header: w.cols[2]!, align: 'end' }]}
          rows={w.rows.map(([name, length, climb]) => ({ id: name!, name: name!, length: length!, climb: climb! }))} />
        <Banner tone="warning" title={w.wind} description={w.windNote} action={{ label: w.see, onClick: nothing }} />
        <Tile><Pagination label={w.pages} bind={page} pageCount={5} positionLabel={(n, of) => `${n} / ${of}`} pageLabel={n => `${w.page} ${n}`} previousLabel={w.prev} nextLabel={w.next} /></Tile>
      </Column>
      <Column>
        <SearchField label={w.search} labelHidden placeholder={w.search} bind={query} />
        <Tile>
          <TextInput bind={email} label={w.email} placeholder={w.hint} type="email" />
          <TimeInput bind={at} label={w.start} />
          <NumberInput label={w.people} bind={people} min={1} max={12} decimals={0} decrementLabel={w.fewer} incrementLabel={w.more} />
        </Tile>
        <Tile><Stepper label={w.stepsLabel} steps={w.steps.map((label, i) => ({ id: `${i}`, label }))} bind={step} /></Tile>
        <Tile>
          <TokenList label={w.tagsLabel}>{w.tags.map((label, i) => <Token key={label} label={label} hue={([5, 2, 3] as const)[i]!} />)}</TokenList>
          <Progress label={w.upload} value={5} max={8} valueLabel={w.uploaded} />
        </Tile>
        <ItemList label={w.status}>
          {w.huts.map(([label, state, tone]) => <Item key={label!} label={label!} endContent={<StatusDot label={state!} tone={tone as 'success'} size="sm" />} />)}
        </ItemList>
      </Column>
      <Column>
        <Tile><GaugeChart variant="rings" rows={w.goal.map((name, i) => ({ name, value: [82, 64, 45][i]! }))} x="name" y="value" max={100} title={w.goals} /></Tile>
        <view className="gap-1">
          <MessageBubble text={w.msg} />
          <MessageBubble side="end" text={w.msg2} />
        </view>
        <Tile><Tabs label={w.title} items={w.tabs.map((label, i) => ({ value: `${i}`, label }))} bind={tab}>
          <TreeList label={w.tree} bind={file} defaultOpenBranches={['root']} items={[{ id: 'root', label: w.files[0]!, icon: 'folder', children: w.files.slice(1).map(label => ({ id: label, label, icon: 'file' as const })) }]} />
        </Tabs></Tile>
        <Tile><MetadataList label={w.details} items={[...w.facts.map(([label, value]) => ({ id: label!, label: label!, value: value! })), { id: 'state', label: w.state, value: <Badge label={w.paid} tone="success" size="sm" /> }]} /></Tile>
      </Column>
    </page>
  );
}
