<!-- Generated from the doc file by scripts/generate.mjs; do not edit. -->

# Dialog

A modal panel: centered, on a side edge, or a sheet on the bottom edge. Status: preview.

```ts
import { Dialog, AlertDialog, useAlertDialog } from '@liulidesign/core/Dialog';
```

Dialog interrupts the page to ask for a decision or a short piece of input, and keeps focus and assistive tech inside until it closes. It is controlled: `open` shows it, `onOpenChange(false)` reports every close request. `placement` says where it sits: `center` for a decision or a short task; `end` or `start`, the screen's height on a side edge, for filters, a record or an app's places beside the page (on a compact window these come up from the bottom); `bottom`, in reach of a thumb, as tall as its content, or opening halfway and dragging up (`detents="expandable"`), or resting at the heights `detents` lists. A drag off screen closes a bottom sheet, and its scrim fades as it is dragged down. `modal={false}` makes a bottom sheet part of the page: no scrim, the page around it stays in use. The description and the body scroll together when they outgrow the panel, and the title and the actions stay in reach; `contentScrolls` hands that to the content instead: one child, such as a `<List>` that pages in with its own `scrollEdgeAction`, fills the room between the header and the footer and scrolls itself. AlertDialog, from the same import, is the two-answer confirmation: it runs its action, loads until it settles and keeps a failure in the dialog.

## Examples

### Confirm a destructive action, as an alert dialog

```tsx
import { useLocal } from '@lingxia/view';
import { Button } from '@liulidesign/core/Button';
import { AlertDialog } from '@liulidesign/core/Dialog';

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
```

### AlertDialog: an action that loads, and a failure that stays

```tsx
import { useLocal, useView, type View } from '@lingxia/view';
import { Button } from '@liulidesign/core/Button';
import { Switch } from '@liulidesign/core/Switch';
import { AlertDialog } from '@liulidesign/core/Dialog';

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
```

### An answer too long for half the row, stacked on a phone

```tsx
import { useLocal } from '@lingxia/view';
import { Button } from '@liulidesign/core/Button';
import { AlertDialog } from '@liulidesign/core/Dialog';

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
```

### A one-line confirm from a handler, useAlertDialog

```tsx
import { ToastRegion } from '@liulidesign/core/Toast';
import { useAlertDialog } from '@liulidesign/core/Dialog';

/** A confirmation from a handler in one line: `await useAlertDialog().confirm(…)` answers true or false. The page's ToastRegion shows it. */
export function Ask() {
  return <ToastRegion><ArchiveButton /></ToastRegion>;
}
```

### A short form

```tsx
import { useLocal } from '@lingxia/view';
import { Button } from '@liulidesign/core/Button';
import { TextInput } from '@liulidesign/core/TextInput';
import { Dialog } from '@liulidesign/core/Dialog';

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
```

### Full screen

```tsx
import { useLocal } from '@lingxia/view';
import { Button } from '@liulidesign/core/Button';
import { TextArea } from '@liulidesign/core/TextArea';
import { TextInput } from '@liulidesign/core/TextInput';
import { Dialog } from '@liulidesign/core/Dialog';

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
```

### With a picture above the title

```tsx
import { useLocal } from '@lingxia/view';
import { Button } from '@liulidesign/core/Button';
import { Dialog } from '@liulidesign/core/Dialog';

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
```

### Filters, from the end edge

```tsx
import { useLocal } from '@lingxia/view';
import { Button } from '@liulidesign/core/Button';
import { CheckboxList } from '@liulidesign/core/CheckboxList';
import { RadioGroup } from '@liulidesign/core/RadioGroup';
import { Dialog } from '@liulidesign/core/Dialog';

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
```

### Navigation, from the start edge

```tsx
import { useLocal } from '@lingxia/view';
import { Button } from '@liulidesign/core/Button';
import { Item, ItemList } from '@liulidesign/core/Item';
import { Dialog } from '@liulidesign/core/Dialog';

const places = ['Harbor café', 'Pier bakery', 'Old town market', 'Lighthouse museum', 'Ferry terminal', 'Botanic garden', 'Hill viewpoint', 'River walk'];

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
```

### A long list beside the page that pages in as it scrolls

```tsx
import { List, useLocal, type ScrollEdgeEvent } from '@lingxia/view';
import { Button } from '@liulidesign/core/Button';
import { Dialog } from '@liulidesign/core/Dialog';

const historyEnd = 120;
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
```

### A bottom sheet as tall as its list

```tsx
import { useLocal } from '@lingxia/view';
import { unused } from '../example';
import { Button } from '@liulidesign/core/Button';
import { IconButton } from '@liulidesign/core/IconButton';
import { Item, ItemList } from '@liulidesign/core/Item';
import { Dialog } from '@liulidesign/core/Dialog';

const moveTargets = ['Inbox', 'Travel', 'Work', 'Recipes'];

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
```

### A long list, opening halfway

```tsx
import { useLocal } from '@lingxia/view';
import { Button } from '@liulidesign/core/Button';
import { Dialog } from '@liulidesign/core/Dialog';

const comments = [
  ['Ana', 'Can we move the review to Thursday?'],
  ['Kai', 'Thursday works. I will update the plan.'],
  ['Mira', 'Added the budget numbers under Q3.'],
  ['Ana', 'Thanks. The hiring section still needs dates.'],
  ['Kai', 'I will add them after the sync.'],
  ['Mira', 'Linked the research notes as well.'],
] as const;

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
```

### A bottom sheet resting at its own heights

```tsx
import { useLocal } from '@lingxia/view';
import { Button } from '@liulidesign/core/Button';
import { Item, ItemList } from '@liulidesign/core/Item';
import { Dialog } from '@liulidesign/core/Dialog';

const places = ['Harbor café', 'Pier bakery', 'Old town market', 'Lighthouse museum', 'Ferry terminal', 'Botanic garden', 'Hill viewpoint', 'River walk'];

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
```

### A bottom sheet that leaves the page in use

```tsx
import { useLocal } from '@lingxia/view';
import { Button } from '@liulidesign/core/Button';
import { Item, ItemList } from '@liulidesign/core/Item';
import { Dialog } from '@liulidesign/core/Dialog';

const places = ['Harbor café', 'Pier bakery', 'Old town market', 'Lighthouse museum', 'Ferry terminal', 'Botanic garden', 'Hill viewpoint', 'River walk'];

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
```

### A form that scrolls between the title and the actions

```tsx
import { useLocal } from '@lingxia/view';
import { Button } from '@liulidesign/core/Button';
import { TextInput } from '@liulidesign/core/TextInput';
import { Dialog } from '@liulidesign/core/Dialog';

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
```

### A question that must be answered

```tsx
import { useLocal } from '@lingxia/view';
import { Button } from '@liulidesign/core/Button';
import { Dialog } from '@liulidesign/core/Dialog';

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
```

## Props

| Prop | Type | Default | Description |
| --- | --- | --- | --- |
| `open` (required) | `boolean` |  | Whether it is shown. A closed dialog renders nothing, so local state inside starts over. |
| `onOpenChange` (required) | `(open: boolean) => void` |  | Called with `false` on a close request: Escape, back, the backdrop or a drag off screen per `closedBy`, the close button. |
| `label` (required) | `string` |  | The title, and the dialog's accessible name. |
| `labelHidden` | `boolean` | `false` | Keeps `label` as the name without drawing it as a title. |
| `description` | `string` |  | One or two sentences under the title, read as the dialog's description. When the panel reaches its height it scrolls with the body, between the title and the actions. |
| `children` | `Child` |  | The body; it scrolls when the panel reaches its height, unless `contentScrolls`. |
| `contentScrolls` | `boolean` | `false` | The body is not a scroll: `children`, one element, fills the room between the header and the footer and scrolls itself, such as a `<List>` that pages in with its own `scrollEdgeAction`. The panel stands at its tallest, since the content gives it no height: a centered one at 85% of the screen, a `fit` sheet at 90%. |
| `actions` | `Child` |  | The footer, typically Buttons, the main action last. On a phone they share the row equally; when a label would not fit its share on one line they stack, a row each, the main action on top. |
| `headerEnd` | `Child` |  | Beside the title, before the close button: one small control that acts on the whole panel, such as Refresh. |
| `hasCloseButton` | `boolean` | `true, except at the bottom, where Escape, a tap outside, Back or a drag already close it` | Shows a close button in the header. |
| `closeLabel` | `string` |  | Names the close button. Defaults to "Close" in the page's language. |
| `closedBy` | `DialogClosedBy` | `'any'` | Which requests close it, as HTML's `closedby`: `any` adds a backdrop tap (and at the bottom a drag off screen) to `closerequest` (Escape, back); `none` leaves closing to your code, for a step that must finish. |
| `glass` | `boolean` | `false` | Draws the floating modal or sheet panel in Liquid Glass. A `full` dialog floats over nothing and stays solid. |
| `className` | `string` |  | Classes for the panel. |
| `data-testid` | `string` |  |  |
| `placement` | `"bottom" \| "center" \| "end" \| "start"` | `'center'` | Where the panel sits. `center` floats over the page, for a decision or a short task. `end` and `start` are the screen's height on a side edge, for details, filters or an app's places beside the page; on a compact window they come up from the bottom instead. `bottom` is in reach of a thumb and follows a drag between its `detents`. |
| `size` | `DialogSize` | `'md'` | Maximum width: 360, 480 or 640. `full` covers the screen, for a task with its own scrolling content: an editor, a long form on a phone. Maximum width: 320, 420 or 560; never more than most of the screen. |
| `media` | `Child` |  | A picture or an illustration above the title, edge to edge under the panel's top corners: for a dialog that introduces something. Give it its own height or aspect ratio. The close button, if any, sits over it. |
| `detents` | `DialogDetents` | `'fit'` | The heights the sheet rests at. |
| `defaultDetent` | `DialogDetent` | `'half'` | Where an `expandable` sheet opens: `full` when its working field sits at its bottom (a composer, a form), which `half` would hide. With a list of detents, one of them; the lowest by default. |

- `size` | `detents` + `defaultDetent` + `modal`: props from one side only.

## AlertDialog props

| Prop | Type | Default | Description |
| --- | --- | --- | --- |
| `hasCancel` | `boolean` | `true` | Without Cancel the alert is acknowledged with its one button; Escape and back still close it. Offers Cancel beside the action. |
| `confirmAction` | `(() => void \| Promise<unknown>)` |  | Runs as the button is pressed, as with Cancel; without it the button only closes the alert. Runs the action. A returned promise keeps the dialog open with the button loading until it settles; it closes on success and shows `failedMessage` on failure. |
| `open` (required) | `boolean` |  | Whether it is shown. |
| `onOpenChange` (required) | `(open: boolean) => void` |  | Called with `false` on cancel, Escape or back, and after `confirmAction` succeeds. |
| `label` (required) | `string` |  | The question, as the title and the dialog's accessible name ("Delete this note?"). |
| `description` | `string` |  | What happens if the person goes on. |
| `confirmLabel` (required) | `string` |  | Names the action by its outcome ("Delete"). |
| `destructive` | `boolean` | `false` | Draws the action in the danger color, for something that cannot be undone. |
| `cancelLabel` | `string` |  | Names the cancel button. Defaults to "Cancel" in the page's language. |
| `failedMessage` | `string` |  | Shown in the dialog when `confirmAction` fails; the person can try again or cancel. Defaults to "That didn't work. Try again." in the page's language. |
| `data-testid` | `string` |  |  |

## Anatomy

| Part | Element | Required | Description |
| --- | --- | --- | --- |
| panel | `<dialog>` | yes | The dialog primitive in the top layer above a scrim: centered on the overlay surface (at `full` it covers the screen on the page's canvas); on a side edge, the screen's height, rounded on its inner side; or on the bottom edge, rounded at the top, following the finger between its detents. |
| grabber | `<view>` | no | At the bottom, the handle at the top edge; decoration, hidden from assistive tech. |
| media | `<view>` | no | `media`: a picture above the title, reaching the panel's top edges; hidden from assistive tech. |
| mediaClose | `<button>` | no | With `media`, the close button sits over the picture on its own dock. |
| title | `<text>` | yes | `label` as a level-2 heading, unless `labelHidden`. |
| close | `<button>` | no | A close button, unless `hasCloseButton` is false; a bottom sheet and an AlertDialog have none unless asked. `closeLabel` names it. |
| description | `<text>` | no | Text under the title, the first lines of the body. |
| body | `<scroll>` | no | The description and `children`, in a scroll that takes the remaining height. A hairline shows at an edge while content is scrolled under it. |
| content | `<view>` | no | With `contentScrolls`, in place of `children` in the body: a cell that takes the remaining height, which its one child fills and scrolls itself; no hairlines. |
| headerEnd | `<view>` | no | `headerEnd`: one small control beside the title that acts on the whole panel, such as Refresh. |
| failure | `<view>` | no | AlertDialog: the failure row, right above the actions, when `confirmAction` fails. |
| failureIcon | `<vector>` | no | AlertDialog: the danger glyph that marks the failure. |
| failureText | `<text>` | no | AlertDialog: the failure message, in the body color. |
| footer | `<view>` | no | `actions`: on a phone they share the width equally, the main one last, and stack with the main one on top when a label does not fit its share; wider, they keep their own widths at the end, wrapping when narrow. |

## What an app may override

- `className`: Classes for the panel.
- Scale tokens it reads, set in the app's stylesheet under `@theme`: `--text-body`, `--text-title`, `--shadow-modal`, `--radius-dialog`.
- Color roles it paints with, set by the theme: `canvas`, `danger`, `focus`, `line`, `line-strong`, `media`, `on-media`, `surface-overlay`, `text`, `text-muted`.

## Accessibility

- Pattern: dialog.
- Name: label.
- Description: description.
- States: modal (from open; AlertDialog is announced as an alert dialog).
- Escape: onOpenChange(false), unless closedBy is none; an AlertDialog takes it as cancel, and ignores it while its action runs.
- Up, Down: A bottom sheet, focused: the next detent up or down..
- An `AlertDialog` is glass by itself, and solid where the device or a setting asks for it; `"glass": "solid"` in the theme turns it off.
- Opened from a hardware keyboard, focus moves to the first control and returns to the opener on close; opened by touch, focus stays put.
- Android back and the screen reader dismiss gesture are close requests, like Escape; so is a drag off screen at the bottom.
- A side panel mirrors with the reading direction: `end` is the right edge in left-to-right text.
- Screen readers announce a bottom sheet as adjustable: increment and decrement step it between detents. It pads its bottom by the safe area, so its last control clears the home indicator.
- Under reduced motion a side panel and a sheet fade instead of sliding.
- A sheet with `modal={false}` is a non-modal dialog: Tab and assistive tech reach the page around it, and Escape and back leave it open; its close button or a drag off screen closes it.
- An AlertDialog never closes on a backdrop tap. AlertDialog puts Cancel first, so a keyboard lands on the safe answer, and announces a failure as an alert.
- The close button is 32 px; a finger reaches it in a 44 pt band around it. Offer an action button too, so closing is never the only way on.

| Contrast | Pair | Minimum | Light | Dark |
| --- | --- | --- | --- | --- |
| title | `text` on `surface-overlay` | 4.5:1 | 16.26:1 | 10.11:1 |
| close button over a picture | `on-media` on `media` | 3:1 | 7.94:1 | 7.94:1 |
| description | `text-muted` on `surface-overlay` | 4.5:1 | 5.89:1 | 4.84:1 |
| AlertDialog failure mark | `danger` on `surface-overlay` | 3:1 | 5.21:1 | 5.43:1 |
| title, full screen | `text` on `canvas` | 4.5:1 | 15.19:1 | 15.31:1 |
| description, full screen | `text-muted` on `canvas` | 4.5:1 | 5.50:1 | 7.33:1 |

Ratios are computed from @lingxia/view/theme and rounded down.

## Guidance

- Do: Title it with the question or the task ("Delete this note?").
- Do: Name the actions by their outcome; put the main one last.
- Do: Keep a draft in state declared outside the dialog.
- Do: Put filters and a record beside a list at `end`; an app's places at `start`. Give a side panel its close button.
- Do: Give a long or paged list in a side panel or a sheet `contentScrolls` and a `<List>` with its own `scrollEdgeAction`, rather than every row and a "Load more" button.
- Do: At the bottom, use `expandable` for a list that can grow long and `fit` for a few rows; open with `defaultDetent="full"` when the working field sits at the sheet's bottom, a composer or a form.
- Don't: Open a dialog from a dialog; finish or close the first.
- Don't: Put a long scrolling list in a centered dialog; use a bottom sheet or a page.
- Don't: Use `closedBy="none"` unless the step must be answered.
- Don't: Give `contentScrolls` content that does not scroll itself, or several children; it fills one cell and nothing scrolls it.
- Don't: Place it inside a Button; overlays cannot sit in a pressable control.

## Not yet

| Missing | Needs | Meanwhile |
| --- | --- | --- |
| A theme-wide motion token for the enter and exit timing. | duration and easing utilities that read the theme's motion tokens | duration-200 ease-out in the recipe. |

## Limits

- A side panel does not follow the finger; it opens and closes as a whole.
- With `contentScrolls` the body draws no hairlines at its edges: the content's scroll edges are its own.
- Centered and side panels are always modal: a panel that stays open beside the page is the aside of a Split. Only a bottom sheet takes `modal={false}`.

Related: Button, Menu, ActionSheet, Split.
