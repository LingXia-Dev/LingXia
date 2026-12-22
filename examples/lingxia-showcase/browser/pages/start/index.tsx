import { t, useAction, useChannel, useElement, useEnv, useLocal, type Child, type Local } from '@lingxia/view';
import { Button } from '@liulidesign/core/Button';
import { Dialog } from '@liulidesign/core/Dialog';
import { IconButton } from '@liulidesign/core/IconButton';
import { Icon } from '@liulidesign/core/Icon';
import { Menu } from '@liulidesign/core/Menu';
import { Popover } from '@liulidesign/core/Popover';
import { SearchField } from '@liulidesign/core/SearchField';
import { Slider } from '@liulidesign/core/Slider';
import { TextInput } from '@liulidesign/core/TextInput';
import { SiteIcon, siteHueFill, siteMonogram } from '../../components/SiteIcon';
import type { View } from './$types';
import type { PageConfig } from '@lingxia/view';

export const config = { title: { message: 'start.title' } } satisfies PageConfig;

type Data = View['data'];
type Site = Data['pins'][number];
type Actions = View['actions'];

export function render(view: View) {
  const { data } = view;
  // The veil the Customize slider is held at, shown until the stored one comes back.
  const veil = useLocal<number | null>(null);
  return (
    <page data-testid="start-page" className="bg-canvas text-text">
      {data.photo ? (
        <>
          <image src={data.photo} alt="" aria-hidden className="absolute inset-0 w-full h-full object-cover" data-testid="start-photo" />
          <view aria-hidden className="absolute inset-0 bg-black" style={{ opacity: veil.value ?? data.veil }} data-testid="start-veil-layer" />
        </>
      ) : null}
      <Start {...view} veil={veil} />
    </page>
  );
}

function Start({ data, actions, veil }: View & { veil: Local<number | null> }) {
  const env = useEnv();
  const compact = env.sizeClass === 'compact';
  const field = useElement();
  const query = useLocal('');
  const problem = useLocal<string | null>(null);
  const submit = useAction(actions.submit);
  // The field takes focus only when Logic's claim was granted.
  useChannel(actions.focusLine, { onData: () => field.focus() });

  const go = async (input: string) => {
    problem.set(null);
    const result = await submit.run({ input });
    if (!result.ok) return;
    // No problem means the tab left for the site; Back finds an empty field.
    if (result.value) problem.set(result.value.problem);
    else query.set('');
  };
  const engine = data.engines.find((each) => each.id === data.defaultId) ?? null;
  const onPhoto = data.photo !== null;

  return (
    <view className="grow min-h-0">
      <scroll className="grow basis-0">
        <view
          className={`w-full self-center ${compact ? 'max-w-[560px] px-4 pt-2 pb-8 gap-6' : 'max-w-[720px] px-8 gap-8'}`}
          // Desktop: the block sits 3:7 in the free height, as start pages do; it scrolls once it is taller.
          style={compact ? undefined : { minHeight: env.viewport.height }}
        >
          {compact ? null : <view style={{ flexGrow: 3, minHeight: 64 }} />}
          {compact ? (
            <view className="flex-row justify-end -me-1">
              <Customize data={data} actions={actions} compact veil={veil} />
            </view>
          ) : null}
          <view className="gap-2">
            <view className="flex-row items-center gap-2">
              {data.engines.length ? <EngineMenu data={data} actions={actions} /> : null}
              <SearchField
                ref={field}
                label={t('start.search.label')}
                labelHidden
                // The engine's name is on the button beside the field.
                placeholder={engine ? t('start.search.placeholder') : t('start.search.addressOnly')}
                bind={query}
                onChange={() => problem.set(null)}
                onSubmit={(input) => { void go(input); }}
                loading={submit.pending}
                size="lg"
                className="grow basis-0 min-w-0"
                data-testid="start-search"
              />
            </view>
            {problem.value ? <text role="alert" className={`text-footnote ps-1 ${onPhoto ? 'text-white' : 'text-danger'}`} data-testid="start-problem">{problem.value}</text> : null}
          </view>
          <Pins data={data} actions={actions} compact={compact} onPhoto={onPhoto} />
          {data.ephemeral ? null : <Recent data={data} actions={actions} compact={compact} onPhoto={onPhoto} />}
          {compact ? null : <view style={{ flexGrow: 7, minHeight: 48 }} />}
        </view>
      </scroll>
      {compact ? null : (
        <view className="absolute top-3 end-3">
          <Customize data={data} actions={actions} compact={false} veil={veil} />
        </view>
      )}
    </view>
  );
}

function EngineMenu({ data, actions }: { data: Data; actions: Actions }) {
  const setEngine = useAction(actions.setEngine);
  const manage = useAction(actions.manageEngines);
  const engine = data.engines.find((each) => each.id === data.defaultId) ?? data.engines[0];
  return (
    <Menu
      label={t('start.engine.label')}
      size="lg"
      data-testid="start-engine"
      items={[
        {
          type: 'radio',
          label: t('start.engine.label'),
          value: data.defaultId,
          keepOpen: false,
          onChange: (id) => { void setEngine.run({ id }); },
          options: data.engines.map((each) => ({ value: each.id, label: each.name, 'data-testid': `start-engine-${each.id}` })),
        },
        { type: 'divider' },
        { label: t('start.engine.manage'), onClick: () => { void manage.run(); }, 'data-testid': 'start-engine-manage' },
      ]}
    >
      <view className="h-12 flex-row items-center gap-2 ps-3 pe-2 rounded-control bg-surface border border-line">
        <SiteIcon host={engine.host} icon={engine.icon} size="sm" />
        <text className="text-callout font-medium">{engine.name}</text>
        <Icon name="chevron-down" size="sm" className="text-muted" />
      </view>
    </Menu>
  );
}

function SectionTitle({ label, onPhoto }: { label: string; onPhoto: boolean }) {
  return <text role="heading" aria-level={2} className={`text-footnote font-semibold ${onPhoto ? 'text-white' : 'text-muted'}`}>{label}</text>;
}

function Pins({ data, actions, compact, onPhoto }: { data: Data; actions: Actions; compact: boolean; onPhoto: boolean }) {
  const adding = useLocal(false);
  const renaming = useLocal<Site | null>(null);
  const full = data.pinMax > 0 && data.pins.length >= data.pinMax;
  return (
    <view className="gap-3" data-testid="start-pins">
      <SectionTitle label={t('start.pins')} onPhoto={onPhoto} />
      <view className={`grid gap-y-4 ${compact ? 'grid-cols-4' : 'grid-cols-8'}`}>
        {data.pins.map((pin) => (
          <PinTile key={pin.id} pin={pin} actions={actions} onPhoto={onPhoto} onRename={() => renaming.set(pin)} />
        ))}
        <AddTile full={full} max={data.pinMax} onPhoto={onPhoto} onAdd={() => adding.set(true)} />
      </view>
      <AddPinDialog open={adding.value} onOpenChange={(open) => adding.set(open)} actions={actions} />
      <RenameDialog pin={renaming.value} onClose={() => renaming.set(null)} actions={actions} />
    </view>
  );
}

/** A tile's square and its name under it; the same frame holds a pin and the add tile. `fill` replaces the surface. */
function TileFrame({ label, onPhoto, fill, children }: { label: string; onPhoto: boolean; fill?: string; children: Child }) {
  const surface = fill ?? (onPhoto ? 'bg-surface/90' : 'bg-surface border border-line');
  return (
    <view className="items-center gap-1.5 w-full">
      <view className={`size-14 items-center justify-center rounded-2xl overflow-hidden ${surface}`}>{children}</view>
      <text className={`text-caption text-center truncate w-full px-1 ${onPhoto ? 'text-white' : 'text-text'}`}>{label}</text>
    </view>
  );
}

function PinTile({ pin, actions, onPhoto, onRename }: { pin: Site; actions: Actions; onPhoto: boolean; onRename: () => void }) {
  const open = useAction(actions.open);
  const unpin = useAction(actions.unpin);
  const remove = useAction(actions.removeBookmark);
  return (
    <Menu
      openOn="context"
      label={pin.title}
      data-testid={`start-pin-${pin.id}`}
      items={[
        { label: t('start.pin.unpin'), icon: 'pin', onClick: () => { void unpin.run({ id: pin.id }); }, 'data-testid': `start-pin-${pin.id}-unpin` },
        { label: t('start.pin.rename'), icon: 'edit', onClick: onRename },
        { type: 'divider' },
        { label: t('start.pin.remove'), icon: 'delete', variant: 'destructive', onClick: () => { void remove.run({ id: pin.id }); } },
      ]}
    >
      <button
        aria-label={pin.title}
        className="w-full"
        onClick={(event) => { void open.run({ url: pin.url, newTab: event.metaKey || event.ctrlKey }); }}
        data-testid={`start-pin-${pin.id}-open`}
      >
        {pin.icon ? (
          <TileFrame label={pin.title} onPhoto={onPhoto}>
            <SiteIcon host={pin.host} icon={pin.icon} />
          </TileFrame>
        ) : (
          // No icon: the monogram's hue is the tile itself, one frame not two.
          <TileFrame label={pin.title} onPhoto={onPhoto} fill={siteHueFill(pin.host)}>
            <text aria-hidden className="text-title font-semibold text-text">{siteMonogram(pin.host)}</text>
          </TileFrame>
        )}
      </button>
    </Menu>
  );
}

function AddTile({ full, max, onPhoto, onAdd }: { full: boolean; max: number; onPhoto: boolean; onAdd: () => void }) {
  return (
    <button
      aria-label={t('start.pin.add')}
      aria-disabled={full}
      className="w-full"
      onClick={() => { if (!full) onAdd(); }}
      data-testid="start-pin-add"
    >
      <TileFrame label={full ? t('start.pin.full', { max }) : t('start.pin.add')} onPhoto={onPhoto}>
        <Icon name="add" className={full ? 'text-muted' : 'text-text'} />
      </TileFrame>
    </button>
  );
}

function AddPinDialog({ open, onOpenChange, actions }: { open: boolean; onOpenChange: (open: boolean) => void; actions: Actions }) {
  const title = useLocal('');
  const url = useLocal('');
  const problem = useLocal<string | null>(null);
  const add = useAction(actions.addPin);
  const close = () => {
    title.set('');
    url.set('');
    problem.set(null);
    onOpenChange(false);
  };
  const save = async () => {
    const result = await add.run({ title: title.value, url: url.value });
    if (!result.ok) return;
    if (result.value) problem.set(result.value.problem);
    else close();
  };
  return (
    <Dialog
      open={open}
      onOpenChange={(next) => { if (!next) close(); }}
      label={t('start.pin.add')}
      size="sm"
      actions={(
        <>
          <Button label={t('common.cancel')} variant="secondary" onClick={close} />
          <Button label={t('common.save')} clickAction={save} data-testid="start-pin-add-save" />
        </>
      )}
      data-testid="start-pin-add-dialog"
    >
      <view className="gap-3">
        <TextInput label={t('start.pin.name')} optionalLabel={t('common.optional')} bind={title} data-testid="start-pin-add-title" />
        <TextInput
          label={t('start.pin.url')}
          placeholder="https://example.com"
          translate="no"
          autoCapitalize="none"
          spellCheck={false}
          bind={url}
          onChange={() => problem.set(null)}
          status={problem.value ? { type: 'error', message: problem.value } : undefined}
          data-testid="start-pin-add-url"
        />
      </view>
    </Dialog>
  );
}

function RenameDialog({ pin, onClose, actions }: { pin: Site | null; onClose: () => void; actions: Actions }) {
  const title = useLocal<string | null>(null);
  const rename = useAction(actions.renamePin);
  const close = () => {
    title.set(null);
    onClose();
  };
  return (
    <Dialog
      open={pin !== null}
      onOpenChange={(next) => { if (!next) close(); }}
      label={t('start.pin.rename')}
      size="sm"
      actions={(
        <>
          <Button label={t('common.cancel')} variant="secondary" onClick={close} />
          <Button
            label={t('common.save')}
            clickAction={async () => {
              if (!pin) return;
              const result = await rename.run({ id: pin.id, title: title.value ?? pin.title });
              if (result.ok) close();
            }}
            data-testid="start-pin-rename-save"
          />
        </>
      )}
    >
      <TextInput label={t('start.pin.name')} value={title.value ?? pin?.title ?? ''} onChange={(next) => title.set(next)} data-testid="start-pin-rename-title" />
    </Dialog>
  );
}

function Recent({ data, actions, compact, onPhoto }: { data: Data; actions: Actions; compact: boolean; onPhoto: boolean }) {
  if (!data.recent.length) return null;
  return (
    <view className="gap-3" data-testid="start-recent">
      <SectionTitle label={t('start.recent')} onPhoto={onPhoto} />
      <view className={`rounded-2xl p-1 ${onPhoto ? 'bg-surface/90' : 'bg-surface border border-line'} ${compact ? '' : 'grid grid-cols-2'}`}>
        {data.recent.map((site) => <RecentRow key={site.id} site={site} actions={actions} />)}
      </view>
    </view>
  );
}

function RecentRow({ site, actions }: { site: Site; actions: Actions }) {
  const open = useAction(actions.open);
  const forget = useAction(actions.forgetSite);
  return (
    <Menu
      openOn="context"
      label={site.title}
      data-testid={`start-recent-${site.host}`}
      items={[{ label: t('start.recent.forget'), icon: 'delete', variant: 'destructive', onClick: () => { void forget.run({ host: site.host }); } }]}
    >
      <button
        aria-label={`${site.title}, ${site.host}`}
        className="flex-row items-center justify-start gap-3 px-3 py-2.5 rounded-xl hover:bg-text/4"
        onClick={(event) => { void open.run({ url: site.url, newTab: event.metaKey || event.ctrlKey }); }}
        data-testid={`start-recent-${site.host}-open`}
      >
        <SiteIcon host={site.host} icon={site.icon} size="sm" />
        <view className="grow basis-0 min-w-0 items-start">
          <text className="text-body text-start truncate w-full">{site.title}</text>
          <text className="text-footnote text-muted text-start truncate w-full">{site.host}</text>
        </view>
      </button>
    </Menu>
  );
}

/** Background and engine, in a popover by the corner button, or a sheet over this page on a phone. */
function Customize({ data, actions, compact, veil }: { data: Data; actions: Actions; compact: boolean; veil: Local<number | null> }) {
  const open = useLocal(false);
  const content = <CustomizePanel data={data} actions={actions} veil={veil} />;
  if (compact) {
    return (
      <>
        <IconButton label={t('start.customize')} icon="sliders" variant="secondary" onClick={() => open.set(true)} data-testid="start-customize" />
        <Dialog open={open.value} onOpenChange={(next) => open.set(next)} label={t('start.customize')} placement="bottom" data-testid="start-customize-sheet">
          {content}
        </Dialog>
      </>
    );
  }
  return (
    <Popover
      open={open.value}
      onOpenChange={(next) => open.set(next)}
      title={t('start.customize')}
      placement="bottom"
      alignment="end"
      content={content}
      panelClassName="w-[320px]"
      data-testid="start-customize"
    >
      <IconButton label={t('start.customize')} icon="sliders" variant="secondary" />
    </Popover>
  );
}

function CustomizePanel({ data, actions, veil: preview }: { data: Data; actions: Actions; veil: Local<number | null> }) {
  const choose = useAction(actions.choosePhoto);
  const removePhoto = useAction(actions.removePhoto);
  const setVeil = useAction(actions.setVeil);
  const setEngine = useAction(actions.setEngine);
  const problem = useLocal<string | null>(null);
  const percent = Math.round((preview.value ?? data.veil) * 100);
  return (
    <view className="gap-5">
      <view className="gap-3">
        <text role="heading" aria-level={3} className="text-footnote font-semibold text-muted">{t('start.background')}</text>
        {/* One row when both fit, else one full-width button a line. */}
        <view className="flex-row flex-wrap gap-2">
          <Button
            label={t('start.background.choose')}
            variant="secondary"
            startIcon="image"
            className="grow"
            clickAction={async () => {
              problem.set(null);
              const result = await choose.run();
              if (result.ok && result.value) problem.set(result.value.problem);
            }}
            data-testid="start-background-choose"
          />
          {data.photo ? <Button label={t('start.background.remove')} variant="secondary" className="grow" clickAction={() => removePhoto.run()} data-testid="start-background-remove" /> : null}
        </view>
        {problem.value ? <text role="alert" className="text-footnote text-danger">{problem.value}</text> : null}
        <Slider
          label={t('start.background.veil')}
          value={percent}
          min={0}
          max={80}
          step={5}
          valueLabel={`${percent}%`}
          disabled={!data.photo}
          onChange={(value) => preview.set(value / 100)}
          onChangeEnd={(value) => {
            void setVeil.run({ veil: value / 100 }).then(() => preview.set(null));
          }}
          data-testid="start-veil"
        />
      </view>
      {data.engines.length ? (
        <view className="gap-3">
          <text role="heading" aria-level={3} className="text-footnote font-semibold text-muted">{t('start.engine.label')}</text>
          <view className="gap-1" role="radiogroup" aria-label={t('start.engine.label')}>
            {data.engines.map((engine) => (
              <button
                key={engine.id}
                role="radio"
                aria-checked={engine.id === data.defaultId}
                aria-label={engine.name}
                className="flex-row items-center justify-start gap-3 px-2 py-2 rounded-control hover:bg-text/4"
                onClick={() => { void setEngine.run({ id: engine.id }); }}
                data-testid={`start-customize-engine-${engine.id}`}
              >
                <SiteIcon host={engine.host} icon={engine.icon} size="sm" />
                <text className="grow basis-0 text-body text-start">{engine.name}</text>
                {engine.id === data.defaultId ? <Icon name="check" size="sm" className="text-accent" /> : null}
              </button>
            ))}
          </view>
        </view>
      ) : null}
    </view>
  );
}
