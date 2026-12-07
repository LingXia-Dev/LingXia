import { t, useLocal, useView } from '@lingxia/view';
import { Button } from '@liulidesign/core/Button';
import { ItemList } from '@liulidesign/core/Item';
import { CodeBlock } from '@liulidesign/core/Code';
import { Combobox } from '@liulidesign/core/Combobox';
import { NumberInput } from '@liulidesign/core/NumberInput';
import { SegmentedControl } from '@liulidesign/core/SegmentedControl';
import { Select } from '@liulidesign/core/Select';
import { Switch } from '@liulidesign/core/Switch';
import { TextInput } from '@liulidesign/core/TextInput';
import { PageSection, Stage } from '../components/Layout';
import { playgroundEntries, PlaygroundSubject, type PlaygroundControl, type PlaygroundProps, type PlaygroundValue } from '../components/playground.generated';

type Value = string | number | boolean | undefined;

// Segments hold a few short words; anything longer or optional goes in a select, which can be empty.
const fitsSegments = (control: PlaygroundControl, value: Value) =>
  value !== undefined && control.options!.length <= 4 && control.options!.join('').length <= 24;

function Control({ control, value, onChange }: { control: PlaygroundControl; value: Value; onChange: (value: Value) => void }) {
  const testId = `prop-${control.name}`;
  if (control.kind === 'boolean') return <Switch label={control.name} value={value === true} onChange={onChange} variant="row" data-testid={testId} />;
  if (control.kind === 'number')
    return (
      <NumberInput
        label={control.name}
        value={typeof value === 'number' ? value : null}
        onChange={next => onChange(next ?? undefined)}
        min={0}
        decrementLabel={t('content.playground.lower', { name: control.name })}
        incrementLabel={t('content.playground.raise', { name: control.name })}
        size="sm"
        data-testid={testId}
      />
    );
  if (control.kind === 'text')
    return (
      <TextInput
        label={control.name}
        value={typeof value === 'string' ? value : ''}
        onChange={next => onChange(next === '' && !control.required ? undefined : next)}
        placeholder={control.required ? undefined : t('content.playground.notSet')}
        autoCapitalize="none"
        size="sm"
        data-testid={testId}
      />
    );
  const options = control.options!.map(option => ({ value: option, label: option }));
  if (fitsSegments(control, value))
    return (
      // Segments carry no visible label of their own; this one matches the fields around it.
      <view className="gap-1.5">
        <text aria-hidden translate="no" className="pb-0.5 text-caption font-medium text-text">{control.name}</text>
        <SegmentedControl label={control.name} items={options} value={String(value)} onChange={onChange} size="sm" data-testid={testId} />
      </view>
    );
  // A long list, such as an icon's names, is searched rather than scrolled.
  if (options.length > 24)
    return (
      <Combobox
        label={control.name}
        value={typeof value === 'string' ? value : null}
        onChange={next => onChange(next ?? undefined)}
        placeholder={t('content.playground.notSet')}
        items={options}
        searchLabel={t('content.playground.searchProp', { name: control.name })}
        noMatchesLabel={t('content.playground.noMatch')}
        size="sm"
        data-testid={testId}
      />
    );
  return (
    <Select
      label={control.name}
      value={typeof value === 'string' ? value : null}
      onChange={next => onChange(next ?? undefined)}
      placeholder={t('content.playground.notSet')}
      items={options}
      size="sm"
      data-testid={testId}
    />
  );
}

/** The JSX that draws what the stage shows: one line when short, a prop per line when not. Props that are not plain values are named, as an app would pass them. */
function codeFor(name: string, props: PlaygroundProps, order: string[], fixed: string[], binds: Record<string, string>) {
  const written = [
    ...order
      .filter(prop => props[prop] !== undefined && props[prop] !== false)
      .map(prop => {
        const value = props[prop];
        return value === true ? prop : typeof value === 'number' ? `${prop}={${value}}` : typeof value === 'string' ? `${prop}=${JSON.stringify(value)}` : `${prop}={${prop}}`;
      }),
    ...fixed.map(prop => `${prop}={${prop}}`),
    ...Object.entries(binds).filter(([state]) => props[state] !== undefined && !order.includes(state)).map(([state]) => `${state}={${state}}`),
    ...Object.values(binds).map(handler => `${handler}={${handler}}`),
  ];
  const line = `<${name} ${written.join(' ')} />`;
  return line.length <= 44 ? line : `<${name}\n${written.map(each => `  ${each}`).join('\n')}\n/>`;
}

const kindOrder = { text: 0, number: 1, choice: 2, boolean: 3 };


export function Content() {
  const chosen = useLocal<string | null>('Button');
  const edits = useLocal<Record<string, PlaygroundProps>>({});
  const entry = playgroundEntries.find(each => each.name === chosen.value) ?? playgroundEntries[0];
  const props = edits.value[entry.name] ?? entry.defaults;
  const fields = entry.controls.filter(control => control.kind !== 'boolean').sort((a, b) => kindOrder[a.kind] - kindOrder[b.kind]);
  const flags = entry.controls.filter(control => control.kind === 'boolean');
  const set = (name: string, value: PlaygroundValue | undefined) => {
    const next = { ...props };
    if (value === undefined) delete next[name];
    else next[name] = value;
    edits.set({ ...edits.value, [entry.name]: next });
  };
  const reset = () => {
    const { [entry.name]: _, ...rest } = edits.value;
    edits.set(rest);
  };
  // On a phone the component stays put while its props scroll under it; beside the gallery's sidebar the two sit side by side.
  const isWide = useView().env.sizeClass === 'regular';
  const row = (control: PlaygroundControl) => (
    <Control key={`${entry.name}-${control.name}`} control={control} value={props[control.name] as Value} onChange={value => set(control.name, value)} />
  );
  // Every component is in the list, so it is searched.
  const picker = (
    <Combobox
      label={t('content.playground.component')}
      isLabelHidden={!isWide}
      bind={chosen}
      items={playgroundEntries.map(each => ({ value: each.name, label: each.name }))}
      searchLabel={t('home.search')}
      noMatchesLabel={t('content.playground.noComponent')}
      data-testid="playground-component"
    />
  );
  const stage = (
    <Stage>
      {/* A vertical part (a divider, a slider) takes its height from a row. */}
      <view className={props.orientation === 'vertical' ? 'h-24 flex-row justify-center' : 'min-h-20 justify-center'} data-testid="playground-stage">
        {/* An overlay with no trigger of its own opens from the stage, as on its page. */}
        {entry.opener !== undefined && <Button label={entry.opener} width="content" onClick={() => set('isOpen', true)} data-testid="playground-opener" />}
        <PlaygroundSubject name={entry.name} props={props} set={set} />
      </view>
    </Stage>
  );
  const code = <CodeBlock code={codeFor(entry.component, props, entry.controls.map(each => each.name), entry.fixed, entry.binds)} label={t('content.playground.codeOf', { component: entry.component })} data-testid="playground-code" />;
  const form = (
    <PageSection title={t('content.playground.props')}>
      <view className="gap-4">
        {fields.map(row)}
        {/* On-off props are rows of one list, as in a settings screen, so their larger labels read as a group of their own. */}
        {flags.length > 0 && <ItemList label={t('content.playground.onOrOff')}>{flags.map(row)}</ItemList>}
        <view className="flex-row">
          <Button label={t('content.playground.reset')} size="sm" width="content" isDisabled={edits.value[entry.name] === undefined} onClick={reset} data-testid="playground-reset" />
        </view>
      </view>
    </PageSection>
  );
  if (isWide)
    return (
      <view className="gap-8">
        <text className="text-body text-muted">{t('content.playground.lead')}</text>
        <view className="grid grid-cols-2 gap-x-8">
          <view className="gap-4">
            {picker}
            {stage}
            {code}
          </view>
          {form}
        </view>
      </view>
    );
  return (
    <view className="grow basis-0 min-h-0 gap-3">
      {picker}
      {stage}
      <scroll className="grow basis-0 min-h-0">
        <view className="gap-8 pt-3 pb-6">
          {form}
          <PageSection title={t('content.playground.code')}>{code}</PageSection>
        </view>
      </scroll>
    </view>
  );
}
