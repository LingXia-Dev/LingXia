import { List, t, useAction, useLocal } from '@lingxia/view';
import { Button } from '@liulidesign/core/Button';
import { AlertDialog, Dialog } from '@liulidesign/core/Dialog';
import { Menu, type MenuEntry } from '@liulidesign/core/Menu';
import { EmptyState } from '@liulidesign/core/EmptyState';
import { Icon, type IconDefinition } from '@liulidesign/core/Icon';
import { IconButton } from '@liulidesign/core/IconButton';
import { Item } from '@liulidesign/core/Item';
import { NavList } from '@liulidesign/core/NavList';
import { SearchField } from '@liulidesign/core/SearchField';
import { Select } from '@liulidesign/core/Select';
import { Switch } from '@liulidesign/core/Switch';
import { TextInput } from '@liulidesign/core/TextInput';
import { ToastRegion, useToast } from '@liulidesign/core/Toast';
import { hostOf, originOf } from '../../shared/format';
import { SiteIcon } from '../../components/SiteIcon';
import type { View } from './$types';
import type { PageConfig } from '@lingxia/view';

export const config = { title: { message: 'bookmarks.title' } } satisfies PageConfig;

// The chrome's pin glyph, since pinning puts a bookmark on the sidebar; filled marks a pinned row.
const PIN_HEAD = 'M9 3.5h6l-.75 5 2.75 3V13H7v-1.5l2.75-3L9 3.5z';
const pinIcon: IconDefinition = { paths: [PIN_HEAD, 'M12 13v7.5'] };
const pinnedIcon: IconDefinition = { paths: [{ d: PIN_HEAD, fill: 'currentColor' }, 'M12 13v7.5'] };

const ALL = '__all__';
const UNGROUPED = '__ungrouped__';
const PINNED = '__pinned__';
// A fixed height lets the list place any of thousands of imported bookmarks without measuring them.
const ROW_HEIGHT = 56;

type Bookmark = View['data']['entries'][number];
type Notice = { message: string } | null;

export function render(view: View) {
  return (
    <page data-testid="bookmarks-page" className="bg-surface text-text">
      <ToastRegion>
        <Bookmarks {...view} />
      </ToastRegion>
    </page>
  );
}

function Bookmarks({ data, actions }: View) {
  const query = useLocal('');
  // Which dialog is open: '' for none, 'add', 'group', 'renameGroup', 'deleteGroup', or `edit:<id>`.
  const dialog = useLocal('');
  // Why the open dialog's save failed; cleared whenever a dialog opens or closes.
  const problem = useLocal<string | null>(null);
  const formTitle = useLocal('');
  const formUrl = useLocal('');
  const formGroup = useLocal<string | null>(UNGROUPED);
  const formPinned = useLocal(false);
  const groupName = useLocal('');

  const selectGroup = useAction(actions.selectGroup);
  const addBookmark = useAction(actions.addBookmark);
  const updateBookmark = useAction(actions.updateBookmark);
  const removeBookmark = useAction(actions.removeBookmark);
  const setPinned = useAction(actions.setPinned);
  const shiftBookmark = useAction(actions.shiftBookmark);
  const createGroup = useAction(actions.createGroup);
  const renameGroup = useAction(actions.renameGroup);
  const shiftGroup = useAction(actions.shiftGroup);
  const deleteGroup = useAction(actions.deleteGroup);
  const importHtml = useAction(actions.importHtml);
  const exportHtml = useAction(actions.exportHtml);
  const openUrl = useAction(actions.openUrl);
  const toast = useToast();

  const notify = async (outcome: Promise<{ ok: true; value: Notice } | { ok: false }>) => {
    const result = await outcome;
    if (result.ok && result.value) {
      toast.show({ message: result.value.message, tone: 'success' });
    }
  };

  // A pin the sidebar has no room for says so; the menu has no dialog to hold the problem.
  const warn = async (outcome: Promise<{ ok: true; value: { problem: string } | null } | { ok: false }>) => {
    const result = await outcome;
    if (result.ok && result.value) toast.show({ message: result.value.problem, tone: 'danger' });
  };

  const q = query.value.trim().toLowerCase();
  const visible = data.entries.filter((entry) => {
    if (data.selectedGroupId === UNGROUPED && entry.groupId) return false;
    if (data.selectedGroupId === PINNED && !data.pinnedIds.includes(entry.id)) return false;
    if (!data.selectedGroupId.startsWith('__') && entry.groupId !== data.selectedGroupId) return false;
    return !q || entry.title.toLowerCase().includes(q) || entry.url.toLowerCase().includes(q);
  });
  const selectedGroup = data.groups.find((group) => group.id === data.selectedGroupId);
  const groupIndex = selectedGroup ? data.groups.indexOf(selectedGroup) : -1;
  // Order is kept per group, so reorder only while one group's list shows in full.
  const canReorder = data.selectedGroupId !== ALL && data.selectedGroupId !== PINNED && !q;
  const heading = selectedGroup?.name
    ?? (data.selectedGroupId === UNGROUPED ? t('bookmarks.other') : data.selectedGroupId === PINNED ? t('bookmarks.pinned') : t('bookmarks.all'));
  const pinnedCount = data.entries.filter((entry) => data.pinnedIds.includes(entry.id)).length;
  const ungroupedCount = data.entries.filter((entry) => !entry.groupId).length;
  const groupItems = [
    { value: UNGROUPED, label: t('bookmarks.ungrouped') },
    ...data.groups.map((group) => ({ value: group.id, label: group.name })),
  ];
  const editing = dialog.value.startsWith('edit:') ? data.entries.find((entry) => `edit:${entry.id}` === dialog.value) : undefined;

  const close = () => { problem.set(null); dialog.set(''); };
  // Read while rendering: `t` throws once a handler has awaited.
  const failedText = t('bookmarks.problem.failed');
  /** Closes a dialog whose save went through; a failed one stays open with its input and says why. */
  const settle = (result: { ok: true; value: { problem: string } | null } | { ok: false }) => {
    if (result.ok && !result.value) close();
    else problem.set(result.ok && result.value ? result.value.problem : failedText);
  };
  const problemLine = problem.value
    ? <text role="alert" className="text-footnote text-danger" data-testid="bookmarks-dialog-problem">{problem.value}</text>
    : null;
  const openAdd = () => {
    formTitle.set('');
    formUrl.set('');
    dialog.set('add');
  };
  const openEdit = (entry: Bookmark) => {
    formTitle.set(entry.title);
    formGroup.set(entry.groupId ?? UNGROUPED);
    formPinned.set(data.pinnedIds.includes(entry.id));
    dialog.set(`edit:${entry.id}`);
  };

  const rowMenu = (entry: Bookmark, index: number): MenuEntry[] => {
    const pinned = data.pinnedIds.includes(entry.id);
    return [
      { label: t('bookmarks.open'), icon: 'external-link', onClick: () => { void openUrl.run({ url: entry.url }); } },
      { label: t('bookmarks.edit'), icon: 'edit', onClick: () => openEdit(entry) },
      { label: pinned ? t('bookmarks.unpin') : t('bookmarks.pin'), icon: pinIcon, onClick: () => { void warn(setPinned.run({ id: entry.id, pinned: !pinned })); } },
      ...(canReorder ? [
        { label: t('bookmarks.moveUp'), icon: 'arrow-up', disabled: index === 0, onClick: () => { void shiftBookmark.run({ id: entry.id, delta: -1 }); } },
        { label: t('bookmarks.moveDown'), icon: 'arrow-down', disabled: index === visible.length - 1, onClick: () => { void shiftBookmark.run({ id: entry.id, delta: 1 }); } },
      ] satisfies MenuEntry[] : []),
      { type: 'divider' },
      { label: t('common.delete'), icon: 'delete', variant: 'destructive', onClick: () => { void removeBookmark.run({ id: entry.id }); } },
    ];
  };

  const renderRow = (entry: Bookmark, index: number) => {
    const title = entry.title || entry.url;
    return (
      <view className="h-14">
      <Menu openOn="context" label={title} items={rowMenu(entry, index)} data-testid={`bookmark-${entry.id}`}>
        <Item
          label={title}
          labelEnd={data.pinnedIds.includes(entry.id) ? <Icon icon={pinnedIcon} size="sm" label={t('bookmarks.pinned')} className="text-muted" /> : undefined}
          description={entry.url}
          descriptionLines={1}
          startContent={<SiteIcon host={hostOf(entry.url)} icon={data.icons[originOf(entry.url) ?? '']} />}
          density="compact"
          onClick={() => { void openUrl.run({ url: entry.url }); }}
          endButton={{ label: t('bookmarks.editNamed', { title }), icon: 'more', onClick: () => openEdit(entry), 'data-testid': `bookmark-edit-${entry.id}` }}
          className="h-14 rounded-control"
        />
      </Menu>
      </view>
    );
  };

  const groupMenu: MenuEntry[] = selectedGroup ? [
    { label: t('bookmarks.renameGroup'), icon: 'edit', onClick: () => { groupName.set(selectedGroup.name); dialog.set('renameGroup'); } },
    { label: t('bookmarks.moveGroupUp'), icon: 'arrow-up', disabled: groupIndex <= 0, onClick: () => { void shiftGroup.run({ id: selectedGroup.id, delta: -1 }); } },
    { label: t('bookmarks.moveGroupDown'), icon: 'arrow-down', disabled: groupIndex >= data.groups.length - 1, onClick: () => { void shiftGroup.run({ id: selectedGroup.id, delta: 1 }); } },
    { type: 'divider' },
    { label: t('bookmarks.deleteGroup'), icon: 'delete', variant: 'destructive', onClick: () => dialog.set('deleteGroup') },
  ] : [];

  return (
    <view className="grow min-h-0">
      <view className="grow min-h-0 flex-row bg-canvas">
        <view className="w-[240px] shrink-0 px-3 py-4 gap-2 border-e border-line">
          <NavList
            label={t('bookmarks.title')}
            sections={[
              { id: 'library', items: [
                { value: ALL, label: t('bookmarks.all'), endText: String(data.entries.length) },
                ...(pinnedCount ? [{ value: PINNED, label: t('bookmarks.pinned'), endText: String(pinnedCount) }] : []),
                // Without groups every bookmark is ungrouped, so "Other" would repeat "All".
                ...(data.groups.length && ungroupedCount ? [{ value: UNGROUPED, label: t('bookmarks.other'), endText: String(ungroupedCount) }] : []),
              ] },
              ...(data.groups.length ? [{ id: 'groups', title: t('bookmarks.groups'), items: data.groups.map((group) => ({
                value: group.id,
                label: group.name,
                endText: String(data.entries.filter((entry) => entry.groupId === group.id).length),
              })) }] : []),
            ]}
            value={data.selectedGroupId}
            onChange={(groupId) => { void selectGroup.run({ groupId }); }}
            data-testid="bookmarks-groups"
          />
          <view className="flex-row">
            <Button label={t('bookmarks.newGroup')} variant="ghost" size="sm" startIcon="add" onClick={() => { groupName.set(''); dialog.set('group'); }} data-testid="bookmarks-new-group" />
          </view>
        </view>

        <view className="grow basis-0 min-w-0 min-h-0 px-6 pt-4 gap-3">
          <view className="flex-row items-center gap-2 min-h-control-md">
            <text role="heading" aria-level={2} className="grow shrink basis-0 min-w-0 truncate text-title font-semibold">{heading}</text>
            {selectedGroup ? (
              <Menu label={t('bookmarks.groupActions', { name: selectedGroup.name })} size="sm" alignment="end" items={groupMenu}>
                <IconButton label={t('bookmarks.groupActions', { name: selectedGroup.name })} icon="edit" size="sm" data-testid="bookmarks-group-more" />
              </Menu>
            ) : null}
            <Button label={t('bookmarks.add')} variant="primary" size="sm" startIcon="add" onClick={openAdd} data-testid="bookmarks-add" />
            <Menu
              label={t('bookmarks.more')}
              size="sm"
              alignment="end"
              items={[
                { label: t('bookmarks.import'), icon: 'upload', onClick: () => { void notify(importHtml.run()); } },
                { label: t('bookmarks.export'), icon: 'download', onClick: () => { void notify(exportHtml.run()); } },
              ]}
            >
              <IconButton label={t('bookmarks.more')} icon="more" size="sm" edge="end" data-testid="bookmarks-more" />
            </Menu>
          </view>
          <SearchField label={t('bookmarks.search')} labelHidden placeholder={t('bookmarks.search')} bind={query} data-testid="bookmarks-search" />
          {data.selectedGroupId === PINNED ? (
            <view className="flex-row items-center gap-2 text-muted" data-testid="bookmarks-pin-hint">
              <Icon icon={pinnedIcon} size="sm" />
              <text className="shrink min-w-0 text-footnote text-muted">{t('bookmarks.pinHint')}</text>
            </view>
          ) : null}
          {data.loading ? null : visible.length === 0 ? (
            <EmptyState
              title={q ? t('bookmarks.noMatches') : t('bookmarks.empty')}
              description={q ? undefined : t('bookmarks.emptyHint')}
              actions={q ? undefined : <Button label={t('bookmarks.add')} variant="secondary" startIcon="add" onClick={openAdd} />}
              className="grow justify-center"
              data-testid="bookmarks-empty"
            />
          ) : (
            <List
              items={visible}
              getKey={(entry) => entry.id}
              getItemHeight={() => ROW_HEIGHT}
              renderItem={renderRow}
              className="grow pb-6"
              data-testid="bookmarks-list"
            />
          )}
        </view>
      </view>

      <Dialog
        open={dialog.value === 'add'}
        onOpenChange={(open) => { if (!open) close(); }}
        label={t('bookmarks.add')}
        size="sm"
        data-testid="bookmarks-add-dialog"
        actions={
          <>
            <Button label={t('common.cancel')} onClick={close} />
            <Button
              label={t('common.save')}
              variant="primary"
              disabled={!formUrl.value.trim()}
              clickAction={async () => {
                settle(await addBookmark.run({ title: formTitle.value, url: formUrl.value, groupId: data.selectedGroupId }));
              }}
              data-testid="bookmarks-add-save"
            />
          </>
        }
      >
        <view className="gap-4">
          <TextInput translate="no" label={t('bookmarks.url')} bind={formUrl} type="text" inputMode="text" autoCapitalize="none" placeholder="https://" autoFocus required />
          <TextInput label={t('bookmarks.name')} bind={formTitle} optionalLabel={t('common.optional')} />
          {problemLine}
        </view>
      </Dialog>

      <Dialog
        open={editing !== undefined}
        onOpenChange={(open) => { if (!open) close(); }}
        label={t('bookmarks.edit')}
        description={editing?.url}
        size="sm"
        data-testid="bookmarks-edit-dialog"
        actions={
          <>
            <Button
              label={t('common.delete')}
              variant="ghost"
              className="me-auto"
              clickAction={async () => { if (editing) await removeBookmark.run({ id: editing.id }); close(); }}
            />
            <Button label={t('common.cancel')} onClick={close} />
            <Button
              label={t('common.save')}
              variant="primary"
              clickAction={async () => {
                if (!editing) return;
                settle(await updateBookmark.run({ id: editing.id, title: formTitle.value, groupId: formGroup.value ?? UNGROUPED, pinned: formPinned.value }));
              }}
              data-testid="bookmarks-edit-save"
            />
          </>
        }
      >
        <view className="gap-4">
          <TextInput label={t('bookmarks.name')} bind={formTitle} placeholder={editing?.url} />
          {data.groups.length ? <Select label={t('bookmarks.group')} bind={formGroup} items={groupItems} /> : null}
          <Switch label={t('bookmarks.pinToSidebar')} description={t('bookmarks.pinHint')} bind={formPinned} />
          {problemLine}
        </view>
      </Dialog>

      <Dialog
        open={dialog.value === 'group' || dialog.value === 'renameGroup'}
        onOpenChange={(open) => { if (!open) close(); }}
        label={dialog.value === 'group' ? t('bookmarks.newGroup') : t('bookmarks.renameGroup')}
        size="sm"
        actions={
          <>
            <Button label={t('common.cancel')} onClick={close} />
            <Button
              label={t('common.save')}
              variant="primary"
              disabled={!groupName.value.trim()}
              clickAction={async () => {
                settle(dialog.value === 'group' || !selectedGroup
                  ? await createGroup.run({ name: groupName.value })
                  : await renameGroup.run({ id: selectedGroup.id, name: groupName.value }));
              }}
              data-testid="bookmarks-group-save"
            />
          </>
        }
      >
        <view className="gap-4">
          <TextInput label={t('bookmarks.groupName')} bind={groupName} autoFocus />
          {problemLine}
        </view>
      </Dialog>

      <AlertDialog
        open={dialog.value === 'deleteGroup' && selectedGroup !== undefined}
        onOpenChange={(open) => { if (!open) close(); }}
        label={t('bookmarks.deleteGroupConfirm', { name: selectedGroup?.name ?? '' })}
        description={t('bookmarks.deleteGroupHint')}
        confirmLabel={t('bookmarks.deleteGroup')}
        confirmAction={async () => { if (selectedGroup) await deleteGroup.run({ id: selectedGroup.id }); }}
        destructive
        cancelLabel={t('common.cancel')}
      />
    </view>
  );
}
