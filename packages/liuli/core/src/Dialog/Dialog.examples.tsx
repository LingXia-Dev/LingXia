import { List, useLocal, useView, type ScrollEdgeEvent, type View } from '@lingxia/view';
import { Said, unused } from '../example';
import { Button } from '../Button/Button';
import { Footer } from '../internal/footer';
import { LayerContext } from '../internal/layer';
import { TextArea } from '../TextArea/TextArea';
import { TextInput } from '../TextInput/TextInput';
import { Switch } from '../Switch/Switch';
import { CheckboxList } from '../CheckboxList/CheckboxList';
import { IconButton } from '../IconButton/IconButton';
import { Item, ItemList } from '../Item/Item';
import { RadioGroup } from '../RadioGroup/RadioGroup';
import { ToastRegion } from '../Toast/Toast';
import { AlertDialog, Dialog, useAlertDialog, type DialogProps } from './Dialog';
import { dialogRecipe } from './Dialog.recipe';

/** A confirmation that interrupts: Escape and back cancel, a backdrop tap does not; the destructive action is last. */
export function Confirm() {
  const open = useLocal(false);
  const deleted = useLocal(false);
  return (
    <view className="gap-2">
      <Button label="Delete note" variant="destructive" width="content" onClick={() => open.set(true)} data-testid="confirm-open" />
      {deleted.value && <text role="status" data-testid="outcome" className="text-footnote text-muted">Deleted</text>}
      <AlertDialog
        open={open.value}
        onOpenChange={next => open.set(next)}
        label="Delete this note?"
        description="It leaves every device you are signed in on."
        confirmLabel="Delete"
        confirmAction={() => deleted.set(true)}
        destructive
        data-testid="confirm-dialog"
      />
    </view>
  );
}

/** An answer too long for half a phone's row: the actions stack, the main one on top. */
export function LongAnswer() {
  const open = useLocal(false);
  const changed = useLocal(false);
  return (
    <view className="gap-2">
      <Button label="Change address" width="content" onClick={() => open.set(true)} data-testid="address-open" />
      {changed.value && <text role="status" data-testid="address-outcome" className="text-footnote text-muted">Address changed</text>}
      <AlertDialog
        open={open.value}
        onOpenChange={next => open.set(next)}
        label="Deliver to the new address?"
        description="Orders already on the way still go to the old one."
        confirmLabel="Use the new address"
        confirmAction={() => changed.set(true)}
        data-testid="address-dialog"
      />
    </view>
  );
}

function ArchiveButton() {
  const alert = useAlertDialog();
  const archived = useLocal(0);
  const archive = async () => {
    if (await alert.confirm({ label: 'Archive 3 chats?', description: 'They leave the list but stay searchable.', confirmLabel: 'Archive' })) archived.set(archived.value + 3);
  };
  return (
    <view className="gap-2">
      <Button label="Archive chats" width="content" onClick={archive} data-testid="ask-open" />
      <text role="status" data-testid="ask-outcome" className="text-footnote text-muted">{`${archived.value} archived`}</text>
    </view>
  );
}

/** A confirmation from a handler in one line: `await useAlertDialog().confirm(…)` answers true or false. The page's ToastRegion shows it. */
export function Ask() {
  return <ToastRegion><ArchiveButton /></ToastRegion>;
}

type Actions = { publish(): Promise<void> };

/** AlertDialog runs the action itself: the button loads until it settles, and a failure stays in the dialog to try again. */
export function Alert() {
  const { actions } = useView() as View<Actions>;
  const open = useLocal(false);
  const offline = useLocal(true);
  const deleted = useLocal(false);
  return (
    <view className="gap-3">
      <Switch label="Fail the request" bind={offline} data-testid="alert-offline" />
      <Button label="Delete note" variant="destructive" width="content" onClick={() => open.set(true)} data-testid="alert-open" />
      {deleted.value && <text role="status" className="text-footnote text-muted">Deleted</text>}
      <AlertDialog
        open={open.value}
        onOpenChange={next => open.set(next)}
        label="Delete this note?"
        description="It leaves every device you are signed in on."
        confirmLabel="Delete"
        destructive
        confirmAction={async () => {
          await actions.publish();
          if (offline.value) throw Error('offline');
          deleted.set(true);
        }}
        data-testid="alert"
      />
    </view>
  );
}

/**
 * A short form. The draft lives outside the dialog, since closing discards the dialog's own state.
 * Only Escape and back cancel, so a stray backdrop tap does not lose the typing.
 */
export function Form() {
  const open = useLocal(false);
  const name = useLocal('');
  return (
    <view className="gap-2">
      <Button label="Rename" width="content" onClick={() => open.set(true)} data-testid="rename-open" />
      <Dialog
        open={open.value}
        onOpenChange={next => open.set(next)}
        label="Rename notebook"
        closedBy="closerequest"
        data-testid="rename-dialog"
        actions={<Button label="Save" variant="primary" disabled={name.value.trim() === ''} onClick={() => open.set(false)} data-testid="save" />}
      >
        <TextInput bind={name} label="Name" autoFocus enterKeyHint="done" onSubmit={() => open.set(false)} data-testid="name" />
      </Dialog>
    </view>
  );
}

/** A dialog that introduces something: a picture reaches the panel's top edges, with the close button over it. */
export function Hero() {
  const open = useLocal(false);
  return (
    <view className="flex-row">
      <Button label="What is new" width="content" onClick={() => open.set(true)} data-testid="hero-open" />
      <Dialog
        open={open.value}
        onOpenChange={next => open.set(next)}
        label="Shared notebooks"
        description="Invite people to a notebook and write in it together. Changes show as they are made."
        size="sm"
        media={<image src="public/photos/photo-2.png" alt="" className="h-40 w-full object-cover" />}
        data-testid="hero-dialog"
        actions={
          <>
            <Button label="Not now" onClick={() => open.set(false)} />
            <Button label="Try it" variant="primary" onClick={() => open.set(false)} data-testid="hero-try" />
          </>
        }
      />
    </view>
  );
}

/**
 * The tile: the panel at rest with real buttons, since a real dialog covers the page. shadow-modal's
 * two layers are scaled down so the shadow stays inside the stage.
 */
/** Filters for the list behind it: the list stays in view while they are chosen. */
export function Filters() {
  const open = useLocal(false);
  const sort = useLocal<string | null>('edited');
  const kinds = useLocal<readonly string[]>(['notes', 'lists']);
  return (
    <view className="items-start gap-2">
      <Button label="Filters" startIcon="filter" onClick={() => open.set(true)} data-testid="filters-open" />
      <Dialog
        placement="end"
        open={open.value}
        onOpenChange={next => open.set(next)}
        label="Filters"
        data-testid="filters"
        actions={
          <>
            <Button label="Clear" onClick={() => { kinds.set([]); sort.set('edited'); }} />
            <Button label="Show results" variant="primary" onClick={() => open.set(false)} data-testid="filters-apply" />
          </>
        }
      >
        <RadioGroup bind={sort} label="Sort by" items={[{ value: 'edited', label: 'Last edited' }, { value: 'created', label: 'Created' }, { value: 'title', label: 'Title' }]} />
        <CheckboxList
          label="Show"
          value={kinds.value}
          onChange={next => kinds.set(next)}
          items={[{ value: 'notes', label: 'Notes' }, { value: 'lists', label: 'Lists' }, { value: 'photos', label: 'Photos' }, { value: 'archived', label: 'Archived' }]}
        />
      </Dialog>
    </view>
  );
}

/** From the start edge, for the places of an app. */
export function Navigation() {
  const open = useLocal(false);
  return (
    <view className="items-start">
      <Button label="Menu" startIcon="menu" onClick={() => open.set(true)} data-testid="nav-open" />
      <Dialog placement="start" open={open.value} onOpenChange={next => open.set(next)} label="Notes" description="ana@example.com" size="sm" data-testid="nav">
        <ItemList label="Places">
          <Item label="All notes" startIcon="file" onClick={() => open.set(false)} data-testid="nav-all" />
          <Item label="Shared with me" startIcon="users" onClick={() => open.set(false)} />
          <Item label="Archive" startIcon="folder" onClick={() => open.set(false)} />
          <Item label="Settings" startIcon="settings" onClick={() => open.set(false)} />
        </ItemList>
      </Dialog>
    </view>
  );
}

const historyEnd = 120;
/** The next page of changes, 30 at most, from row `from` on. */
const historyRows = (from: number) => Array.from({ length: Math.min(30, historyEnd - from) }, (_, offset) => {
  const index = from + offset;
  const who = ['Ana', 'Kai', 'Mira', 'Leo'][index % 4];
  const what = ['edited', 'commented on', 'shared', 'renamed'][index % 4];
  const note = ['Trip plan', 'Q3 budget', 'Reading list', 'Hiring notes', 'Garden'][index % 5];
  return { id: `h${index}`, text: `${who} ${what} ${note}`, when: `${index + 1} h ago` };
});

/**
 * A long history beside the page: the panel hands its body to a List, which builds only the rows on screen and
 * pages in the next ones as it reaches its end.
 */
export function History() {
  const open = useLocal(false);
  const rows = useLocal(historyRows(0));
  const loadMore = async ({ edge, at }: ScrollEdgeEvent) => {
    if (edge !== 'end' || !at || rows.value.length >= historyEnd) return;
    // An app awaits its Logic action here; the next page arrives at once in the gallery.
    const next = await Promise.resolve(historyRows(rows.value.length));
    rows.set([...rows.value, ...next]);
  };
  return (
    <view className="items-start">
      <Button label="History" startIcon="clock" onClick={() => open.set(true)} data-testid="history-open" />
      <Dialog
        placement="end"
        open={open.value}
        onOpenChange={next => open.set(next)}
        label="History"
        contentScrolls
        actions={<Button label="Done" variant="primary" onClick={() => open.set(false)} />}
        data-testid="history"
      >
        <List
          aria-label="Changes"
          items={rows.value}
          getKey={row => row.id}
          scrollEdgeAction={loadMore}
          renderItem={row => (
            <view className="gap-0.5 py-2" data-testid={`history-${row.id}`}>
              <text className="text-body text-text">{row.text}</text>
              <text className="text-footnote text-muted">{row.when}</text>
            </view>
          )}
          className="overscroll-contain"
          data-testid="history-list"
        />
      </Dialog>
    </view>
  );
}

const moveTargets = ['Inbox', 'Travel', 'Work', 'Recipes'];

const comments = [
  ['Ana', 'Can we move the review to Thursday?'],
  ['Kai', 'Thursday works. I will update the plan.'],
  ['Mira', 'Added the budget numbers under Q3.'],
  ['Ana', 'Thanks. The hiring section still needs dates.'],
  ['Kai', 'I will add them after the sync.'],
  ['Mira', 'Linked the research notes as well.'],
] as const;

const places = ['Harbor café', 'Pier bakery', 'Old town market', 'Lighthouse museum', 'Ferry terminal', 'Botanic garden', 'Hill viewpoint', 'River walk'];

/** Choosing where a note goes: a sheet as tall as its list, dragged down or tapped outside to cancel. */
export function MoveTo() {
  const open = useLocal(false);
  const folder = useLocal('Inbox');
  return (
    <view className="gap-3">
      <Button label="Move note" width="content" onClick={() => open.set(true)} data-testid="move-open" />
      <text className="text-footnote text-muted" data-testid="folder">{`In ${folder.value}`}</text>
      <Dialog placement="bottom" open={open.value} onOpenChange={next => open.set(next)} label="Move to"
        headerEnd={<IconButton icon="add" label="New folder" size="sm" onClick={unused} data-testid="move-new-folder" />}
        data-testid="move"
      >
        <ItemList label="Folders">
          {moveTargets.map(name => (
            <Item key={name} label={name} onClick={() => { folder.set(name); open.set(false); }} data-testid={`folder-${name}`} />
          ))}
        </ItemList>
      </Dialog>
    </view>
  );
}

/** A long list: the sheet opens halfway and drags up to nearly the full height. */
export function Comments() {
  const open = useLocal(false);
  return (
    <view className="gap-3">
      <Button label="Show comments" width="content" onClick={() => open.set(true)} data-testid="comments-open" />
      <Dialog
        placement="bottom"
        open={open.value}
        onOpenChange={next => open.set(next)}
        label="Comments"
        hasCloseButton
        detents="expandable"
        data-testid="comments"
      >
        {comments.map(([who, text], index) => (
          <view key={`c${index}`} className="gap-0.5" data-testid={`comment-${index}`}>
            <text className="text-footnote font-semibold text-text">{who}</text>
            <text className="text-body text-text">{text}</text>
          </view>
        ))}
      </Dialog>
    </view>
  );
}

/** Results over a map: the sheet rests low, at half or high, so the map stays in view while the list is browsed. */
export function Detents() {
  const open = useLocal(false);
  return (
    <view className="gap-3">
      <Button label="Show nearby" width="content" onClick={() => open.set(true)} data-testid="nearby-open" />
      <Dialog placement="bottom" open={open.value} onOpenChange={next => open.set(next)} label="Nearby" detents={[0.25, 0.5, 0.9]} hasCloseButton data-testid="nearby">
        <ItemList label="Places">
          {places.map(name => <Item key={name} label={name} onClick={() => open.set(false)} />)}
        </ItemList>
      </Dialog>
    </view>
  );
}

/** A sheet that leaves the page in use: no scrim, and the button beside it still counts while it rests low. */
export function Beside() {
  const open = useLocal(false);
  const zoom = useLocal(1);
  return (
    <view className="gap-3">
      <Button label="Show places" width="content" onClick={() => open.set(true)} data-testid="beside-open" />
      <Button label={`Zoom ${zoom.value}×`} width="content" variant="secondary" onClick={() => zoom.set(zoom.value + 1)} data-testid="beside-zoom" />
      <Dialog placement="bottom" modal={false} open={open.value} onOpenChange={next => open.set(next)} label="Places" detents={[0.25, 0.6]} hasCloseButton data-testid="beside">
        <ItemList label="Places">
          {places.map(name => <Item key={name} label={name} onClick={() => open.set(false)} />)}
        </ItemList>
      </Dialog>
    </view>
  );
}

/** A form taller than the sheet: the fields scroll between the title and the actions, which stay put. */
export function TallForm() {
  const open = useLocal(false);
  const name = useLocal('Game server');
  const external = useLocal('25565');
  const address = useLocal('192.168.1.24');
  const internal = useLocal('25565');
  const note = useLocal('');
  const allowed = useLocal('');
  const protocol = useLocal('TCP');
  return (
    <view className="gap-3">
      <Button label="New port rule" width="content" onClick={() => open.set(true)} data-testid="rule-open" />
      <Dialog
        placement="bottom"
        open={open.value}
        onOpenChange={next => open.set(next)}
        label="New port rule"
        hasCloseButton
        actions={
          <>
            <Button label="Cancel" onClick={() => open.set(false)} data-testid="rule-cancel" />
            <Button label="Save" variant="primary" onClick={() => open.set(false)} data-testid="rule-save" />
          </>
        }
        data-testid="rule"
      >
        <TextInput bind={name} label="Name" data-testid="rule-name" />
        <TextInput bind={protocol} label="Protocol" description="TCP, UDP or both." autoCapitalize="characters" data-testid="rule-protocol" />
        <TextInput bind={external} label="External port" inputMode="numeric" data-testid="rule-external" />
        <TextInput bind={address} label="Device address" inputMode="decimal" description="The device on your network that takes the traffic." data-testid="rule-address" />
        <TextInput bind={internal} label="Device port" inputMode="numeric" data-testid="rule-internal" />
        <TextInput bind={allowed} label="Allowed from" placeholder="Any address" required={false} description="Leave empty to accept traffic from anywhere." data-testid="rule-allowed" />
        <TextInput bind={note} label="Note" placeholder="What it is for" data-testid="rule-note" />
      </Dialog>
    </view>
  );
}

/** A step that must be answered: no drag off, no tap outside. */
export function Required() {
  const open = useLocal(false);
  const answer = useLocal('');
  return (
    <view className="gap-3">
      <Button label="Leave notebook" variant="destructive" width="content" onClick={() => open.set(true)} data-testid="leave-open" />
      {answer.value !== '' && <text className="text-footnote text-muted" data-testid="answer">{answer.value}</text>}
      <Dialog
        placement="bottom"
        open={open.value}
        onOpenChange={next => open.set(next)}
        label="Leave this notebook?"
        description="You lose access to its notes until someone invites you again."
        closedBy="none"
        data-testid="leave"
        actions={
          <>
            <Button label="Stay" onClick={() => { answer.set('Stayed'); open.set(false); }} data-testid="stay" />
            <Button label="Leave" variant="destructive" onClick={() => { answer.set('Left'); open.set(false); }} data-testid="leave-confirm" />
          </>
        }
      />
    </view>
  );
}

export function Specimen() {
  return (
    <view className="p-2.5 gap-2 rounded-container border border-line bg-surface-overlay shadow-[0_2px_4px_--alpha(var(--color-shadow)/10%),0_6px_14px_--alpha(var(--color-shadow)/18%)]">
      <text className="text-footnote font-semibold text-text">Delete note?</text>
      <LayerContext.Provider value="overlay">
        <view className="flex-row justify-end gap-1.5">
          <Button label="Keep" size="sm" onClick={unused} />
          <Button label="Delete" variant="destructive" size="sm" onClick={unused} />
        </view>
      </LayerContext.Provider>
    </view>
  );
}

/**
 * The panel drawn at rest on a scrim, for the gallery's parts stage: Dialog's own part classes,
 * without the overlay, so it sits in the page; its actions are a dialog's own footer, shared or stacked as there.
 */
export function Parts() {
  return (
    <Said>
      {say => (
        <view className="items-center rounded-container bg-scrim px-4 py-8">
          <view className="w-full max-w-90 p-5 gap-4 rounded-dialog border border-line bg-surface-overlay shadow-modal">
            <view className={dialogRecipe.header.base}>
              <text className={dialogRecipe.title.base}>Delete this note?</text>
            </view>
            <text className={dialogRecipe.description.base}>It leaves every device you are signed in on.</text>
            <Footer className={dialogRecipe.footer.base} rowClassName={dialogRecipe.footer.row} stackedClassName={dialogRecipe.footer.stacked}>
              <Button label="Cancel" onClick={() => say('Kept the note')} />
              <Button label="Delete" variant="destructive" onClick={() => say('Deleted the note')} />
            </Footer>
          </view>
        </view>
      )}
    </Said>
  );
}

/** Full screen: a task with its own content to scroll, closed from its header. */
export function Full() {
  const open = useLocal(false);
  const title = useLocal('Trip to the coast');
  const body = useLocal('');
  return (
    <view className="gap-2">
      <Button label="New note" variant="primary" width="content" onClick={() => open.set(true)} data-testid="full-open" />
      <Dialog
        open={open.value}
        onOpenChange={next => open.set(next)}
        label="New note"
        size="full"
        closedBy="closerequest"
        data-testid="full-dialog"
        actions={
          <>
            <Button label="Discard" onClick={() => open.set(false)} data-testid="full-discard" />
            <Button label="Save note" variant="primary" onClick={() => open.set(false)} data-testid="full-save" />
          </>
        }
      >
        <TextInput bind={title} label="Title" />
        <TextArea bind={body} label="Note" rows={8} maxRows={16} />
      </Dialog>
    </view>
  );
}

/** The playground's props that are not plain values. */
export function playground() {
  return {
    actions: <Button label="Delete" variant="destructive" onClick={unused} />,
  } satisfies Partial<DialogProps>;
}
