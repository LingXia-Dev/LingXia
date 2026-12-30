import { test } from 'node:test';
import assert from 'node:assert/strict';
import { textOf } from '@lingxia/view/testing/wire';
import { described, renderExample, renderPage } from '../testing/harness.mjs';
// Wire props arrive decoded, built in the page's realm; this copies them into the test's.
const wire = value => JSON.parse(typeof value === 'string' ? value : JSON.stringify(value));

const turn = () => new Promise(resolve => setImmediate(resolve));
const phone = { env: { sizeClass: 'compact', viewport: { width: 393, height: 852 } } };
const wide = { env: { sizeClass: 'regular', viewport: { width: 1024, height: 768 } } };
const dialogs = screen => screen.queryAll(node => node.tag === 'dialog');
// The scrim fades in from nothing and back out to it on the panel's own timing.
const presence = node => { const { durationMs, easing } = wire(node.props.transition); return { durationMs, easing, enters: node.props.stateStyles?.starting !== undefined, leaves: node.props.stateStyles?.exit !== undefined }; };
const timing = node => { const { durationMs, easing } = wire(node.props.transition); return { durationMs, easing, enters: true, leaves: true }; };

test('Confirm: the scrim arrives and leaves with the dialog, on its timing', async () => {
  const screen = await renderExample('Dialog/Dialog', 'Confirm');
  screen.press(screen.getByTestId('confirm-open'));
  assert.deepEqual(presence(screen.getByTestId('confirm-dialog-backdrop')), timing(screen.getByTestId('confirm-dialog')));
});

test('Confirm: closed renders nothing; open, an alert dialog named by its title and described by its text, answered by its actions with no close button', async () => {
  const screen = await renderExample('Dialog/Dialog', 'Confirm');
  assert.equal(dialogs(screen).length, 0);
  screen.press(screen.getByTestId('confirm-open'));
  const dialog = screen.getByTestId('confirm-dialog');
  assert.equal(dialog.props.ariaLabel, 'Delete this note?');
  assert.equal(dialog.props.role, 'alertdialog');
  assert.equal(screen.queryAll(node => node.tag === 'button' && node.props.ariaLabel === 'Close').length, 0);
  assert.deepEqual(described(screen, dialog), ['It leaves every device you are signed in on.']);
  const heading = screen.getByText('Delete this note?');
  assert.equal(heading.props.role, 'heading');
  assert.equal(textOf(screen.getByText('It leaves every device you are signed in on.')), 'It leaves every device you are signed in on.');
  screen.press(screen.getByTestId('confirm-dialog-confirm'));
  await turn(); await turn();
  screen.rerender({});
  assert.equal(dialogs(screen).length, 0);
  assert.equal(textOf(screen.getByTestId('outcome')), 'Deleted');
});

test('Form: the close button is named "Close" by default and closes; Save waits for a name', async () => {
  const screen = await renderExample('Dialog/Dialog', 'Form');
  screen.press(screen.getByTestId('rename-open'));
  assert.equal(screen.getByTestId('rename-dialog').props.role, 'dialog');
  assert.equal(screen.getByTestId('rename-dialog').props.ariaDescribedBy, undefined);
  assert.equal(screen.getByTestId('save').props.onClick, undefined, 'disabled while empty');
  screen.type(screen.getByTestId('name'), 'Recipes');
  screen.press(screen.getByTestId('save'));
  assert.equal(dialogs(screen).length, 0);
  screen.press(screen.getByTestId('rename-open'));
  const close = screen.queryAll(node => node.tag === 'button' && node.props.ariaLabel === 'Close');
  assert.equal(close.length, 1);
  screen.press(close[0]);
  assert.equal(dialogs(screen).length, 0);
});

test('Full: covers the screen with square corners and no floating shadow; the body takes the room left', async () => {
  const screen = await renderExample('Dialog/Dialog', 'Full');
  screen.press(screen.getByTestId('full-open'));
  const dialog = screen.getByTestId('full-dialog');
  assert.deepEqual([dialog.props.widthPercent, dialog.props.heightPercent, dialog.props.radius, dialog.props.boxShadow, dialog.props.background], [100, 100, 0, undefined, 'canvas']);
  assert.equal(dialog.children.find(node => node.tag === 'scroll').props.grow, 1);
});

test('Hero: the picture is drawn only, and the close button over it still closes', async () => {
  const screen = await renderExample('Dialog/Dialog', 'Hero');
  screen.press(screen.getByTestId('hero-open'));
  const dialog = screen.getByTestId('hero-dialog');
  assert.equal(dialog.props.ariaLabel, 'Shared notebooks');
  const [media] = dialog.children;
  assert.ok(media.children[0].props.ariaHidden, 'the picture is not read');
  const close = media.children[1];
  assert.equal(close.props.ariaLabel, 'Close');
  assert.equal(close.props.background, 'media');
  screen.press(close);
  assert.equal(screen.queryAll(node => node.props.testId === 'hero-dialog').length, 0);
});

const shown = (screen, id) => screen.queryAll(node => node.testId === id).length;

test('Confirm: an alert closes on Escape and back, never on a backdrop tap', async () => {
  const screen = await renderExample('Dialog/Dialog', 'Confirm');
  screen.press(screen.getByTestId('confirm-open'));
  screen.press(screen.getByTestId('confirm-dialog-backdrop'));
  assert.equal(shown(screen, 'confirm-dialog'), 1, 'a backdrop tap does nothing');
  assert.equal(screen.escape(), true);
  assert.equal(shown(screen, 'confirm-dialog'), 0);
});

// A Logic action the test settles by hand.
const inScroll = node => { for (let at = node.parent; at; at = at.parent) if (at.tag === 'scroll') return true; return false; };
const deferred = () => { let settle; const promise = new Promise((resolve, reject) => { settle = { resolve, reject }; }); return { promise, ...settle }; };

test('Alert: Cancel comes first; while the action runs the button loads and nothing closes it; a failure stays in the dialog', async () => {
  let pending;
  const screen = await renderExample('Dialog/Dialog', 'Alert', { actions: { publish: () => (pending = deferred()).promise } });
  screen.press(screen.getByTestId('alert-open'));
  const answers = screen.queryAll(node => node.tag === 'button').map(node => textOf(node)).filter(text => text === 'Cancel' || text === 'Delete');
  assert.deepEqual(answers, ['Cancel', 'Delete']);
  screen.press(screen.getByTestId('alert-confirm'));
  await turn();
  screen.escape();
  assert.equal(shown(screen, 'alert'), 1, 'Escape waits too');
  assert.equal(screen.getByTestId('alert-cancel').props.onClick, undefined, 'cancel waits');
  pending.resolve();
  await turn(); await turn();
  screen.rerender({});
  assert.equal(shown(screen, 'alert'), 1, 'a failure keeps it open');
  const failed = screen.getByTestId('alert-failure');
  assert.equal(failed.props.role, 'alert');
  assert.equal(textOf(failed), "That didn't work. Try again.");
  assert.equal(inScroll(failed), false, 'it stays by the buttons while a long description scrolls');
  screen.press(screen.getByTestId('alert-cancel'));
  assert.equal(shown(screen, 'alert'), 0);
  screen.toggle(screen.getByTestId('alert-offline'), false);
  screen.press(screen.getByTestId('alert-open'));
  assert.equal(shown(screen, 'alert-failure'), 0, 'reopened without the old failure');
  screen.press(screen.getByTestId('alert-confirm'));
  await turn();
  pending.resolve();
  await turn(); await turn();
  screen.rerender({});
  assert.equal(shown(screen, 'alert'), 0, 'success closes it');
});

test('AlertDialog: an action that fails after the dialog has gone settles quietly', async () => {
  let pending;
  const screen = await renderPage(`
    import { useLocal, useView } from '@lingxia/view';
    import { AlertDialog } from '@liulidesign/core/AlertDialog';
    export function render() {
      const { actions } = useView();
      const shown = useLocal(true);
      return <page>
        <button data-testid="drop" onClick={() => shown.set(false)}><text>Drop</text></button>
        {shown.value && <AlertDialog open onOpenChange={() => {}} label="Delete?" confirmLabel="Delete" confirmAction={() => actions.publish()} data-testid="gone" />}
      </page>;
    }
  `, { actions: { publish: () => (pending = deferred()).promise } });
  screen.press(screen.getByTestId('gone-confirm'));
  await turn();
  screen.press(screen.getByTestId('drop'));
  const errors = [];
  const original = console.error;
  console.error = (...parts) => errors.push(parts.join(' '));
  try {
    pending.reject(Error('offline'));
    await turn(); await turn();
  } finally {
    console.error = original;
  }
  assert.equal(shown(screen, 'gone'), 0);
  assert.ok(errors.every(line => !line.includes('VIEW_LOCAL')), errors.join('\n'));
});

test('a close button carries <id>-close, over media too, and an AlertDialog keeps its data-* props', async () => {
  const screen = await renderPage(`
    import { Dialog, AlertDialog } from '@liulidesign/core/Dialog';
    export function render() {
      return (
        <page>
          <Dialog open onOpenChange={() => {}} label="Plain" hasCloseButton data-testid="plain"><text>Body</text></Dialog>
          <AlertDialog open onOpenChange={() => {}} label="Delete?" confirmLabel="Delete" confirmAction={() => {}} data-testid="alert" data-kind="delete" />
        </page>
      );
    }`);
  assert.equal(screen.getByTestId('plain-close').tag, 'button');
  assert.deepEqual(wire(screen.getByTestId('alert').props.dataAttributes), { kind: 'delete' });
});

test('AlertDialog: tells the author about a vague confirm, a confirm that reads as cancel, and a destructive action left unexplained', async () => {
  const warned = [];
  const warn = console.warn;
  console.warn = message => warned.push(message);
  try {
    await renderPage(`
      import { AlertDialog } from '@liulidesign/core/Dialog';
      const run = async () => {};
      export function render() {
        return <page>
          <AlertDialog open onOpenChange={() => {}} label="Leave the draft?" confirmLabel="OK" confirmAction={run} />
          <AlertDialog open onOpenChange={() => {}} label="Stop sharing?" confirmLabel="Cancel" confirmAction={run} />
          <AlertDialog open onOpenChange={() => {}} label="Delete the folder?" confirmLabel="Delete" destructive confirmAction={run} />
          <AlertDialog open onOpenChange={() => {}} label="Archive the note?" description="You can find it in Archive." confirmLabel="Archive" confirmAction={run} />
        </page>;
      }
    `);
    assert.equal(warned.length, 3, warned.join('\n'));
    assert.ok(warned[0].includes('"Leave the draft?"') && warned[0].includes('names no outcome'));
    assert.ok(warned[1].includes('both read "Cancel"'));
    assert.ok(warned[2].includes('"Delete the folder?" is destructive with no description'));
  } finally {
    console.warn = warn;
  }
});

// A side panel.
test('Filters: the scrim arrives and leaves with a side panel, on its timing', async () => {
  const screen = await renderExample('Dialog/Dialog', 'Filters', wide);
  screen.press(screen.getByTestId('filters-open'));
  assert.deepEqual(presence(screen.getByTestId('filters-backdrop')), timing(screen.getByTestId('filters')));
});

test('Filters: closed renders nothing; open, a dialog named by its title on the end edge, the height of the screen', async () => {
  const screen = await renderExample('Dialog/Dialog', 'Filters', wide);
  assert.equal(dialogs(screen).length, 0);
  screen.press(screen.getByTestId('filters-open'));
  const drawer = screen.getByTestId('filters');
  assert.deepEqual([drawer.props.ariaLabel, drawer.props.heightPercent, drawer.props.maxWidth, drawer.props.marginInlineEnd], ['Filters', 100, 420, 0]);
  assert.equal(drawer.children.find(node => node.tag === 'scroll').props.grow, 1, 'the body takes the height left');
  screen.press(screen.getByTestId('filters-apply'));
  assert.equal(dialogs(screen).length, 0);
});

test('Navigation: from the start edge, narrow, described by the line under its title', async () => {
  const screen = await renderExample('Dialog/Dialog', 'Navigation', wide);
  screen.press(screen.getByTestId('nav-open'));
  const drawer = screen.getByTestId('nav');
  assert.deepEqual([drawer.props.maxWidth, drawer.props.marginInlineStart], [320, 0]);
  assert.ok(drawer.props.ariaDescribedBy);
  screen.press(screen.getByTestId('nav-all'));
  assert.equal(dialogs(screen).length, 0);
});

test('a side panel with labelHidden keeps the label as the name without a title, the close button at the end, marked <id>-close', async () => {
  const screen = await renderPage(`
    import { Dialog } from '@liulidesign/core/Dialog';
    export function render() { return <page><Dialog placement="end" open onOpenChange={() => {}} label="Filters" labelHidden data-testid="filters"><text>Body</text></Dialog></page>; }`, wide);
  const panel = screen.getByTestId('filters');
  assert.equal(panel.props.ariaLabel, 'Filters');
  assert.equal(screen.queryAll(node => node.props.role === 'heading').length, 0);
  assert.ok(!textOf(panel).includes('Filters'));
  const close = screen.getByTestId('filters-close');
  assert.equal(close.parent.props.justify, 'end');
});

test('a side panel opened inside a compact scope on a wide window stays a side panel, with no grabber or drag', async () => {
  const screen = await renderPage(`
    import { Dialog } from '@liulidesign/core/Dialog';
    import { SizeClassScope } from '@lingxia/view';
    export function render() {
      return <page><SizeClassScope value="compact"><view>
        <Dialog placement="end" open onOpenChange={() => {}} label="Inspector" data-testid="inspector"><text>Body</text></Dialog>
      </view></SizeClassScope></page>;
    }`, wide);
  const panel = screen.getByTestId('inspector');
  assert.equal(panel.props.drag, undefined);
  assert.equal(screen.queryAll(node => node.props.ariaHidden && node.parent === panel && node.children.length === 0).length, 0, 'no grabber');
  assert.deepEqual([panel.props.heightPercent, panel.props.marginInlineStart, panel.props.marginInlineEnd], [100, 'auto', 0], 'full height on the end edge');
});

test('Filters: on a compact window the side panel comes up from the bottom, as a sheet that drags off, its close button kept', async () => {
  const screen = await renderExample('Dialog/Dialog', 'Filters', phone);
  screen.press(screen.getByTestId('filters-open'));
  const panel = screen.getByTestId('filters');
  assert.notEqual(panel.props.heightPercent, 100);
  assert.equal(wire(panel.props.drag).axis, 'y');
  assert.equal(screen.queryAll(node => node.testId === 'filters-close').length, 1);
});

// A bottom sheet.
const sheet = (screen, testId) => screen.queryAll(node => node.testId === testId)[0];
const drag = node => wire(node.props.drag);

test('MoveTo: the scrim arrives and leaves with the sheet, on its timing', async () => {
  const screen = await renderExample('Dialog/Dialog', 'MoveTo');
  screen.press(screen.getByTestId('move-open'));
  assert.deepEqual(presence(sheet(screen, 'move-backdrop')), timing(sheet(screen, 'move')));
});

test('MoveTo: a named dialog on the bottom edge, as tall as its content, that drags off', async () => {
  const screen = await renderExample('Dialog/Dialog', 'MoveTo');
  assert.equal(sheet(screen, 'move'), undefined);
  screen.press(screen.getByTestId('move-open'));
  const panel = sheet(screen, 'move');
  assert.equal(panel.props.ariaLabel, 'Move to');
  assert.deepEqual(drag(panel), { axis: 'y', points: [0, '100%'], index: 0 });
  screen.press(screen.getByTestId('folder-Travel'));
  assert.equal(sheet(screen, 'move'), undefined);
  assert.equal(textOf(screen.getByTestId('folder')), 'In Travel');
});

test('MoveTo: coming to rest off screen closes it, and the next open starts at the top again', async () => {
  const screen = await renderExample('Dialog/Dialog', 'MoveTo');
  screen.press(screen.getByTestId('move-open'));
  screen.drag(sheet(screen, 'move'), { phase: 'settle', index: 1, hidden: true });
  assert.equal(sheet(screen, 'move'), undefined);
  screen.press(screen.getByTestId('move-open'));
  assert.equal(drag(sheet(screen, 'move')).index, 0);
});

test('Comments: an expandable sheet opens halfway, drags up, and reopens halfway after the close button', async () => {
  const screen = await renderExample('Dialog/Dialog', 'Comments');
  screen.press(screen.getByTestId('comments-open'));
  assert.deepEqual(drag(sheet(screen, 'comments')), { axis: 'y', points: [0, '45%', '100%'], index: 1 });
  screen.drag(sheet(screen, 'comments'), { phase: 'settle', index: 0 });
  assert.equal(drag(sheet(screen, 'comments')).index, 0);
  const close = screen.getByTestId('comments-close');
  assert.equal(close.props.ariaLabel, 'Close');
  screen.press(close);
  assert.equal(sheet(screen, 'comments'), undefined);
  screen.press(screen.getByTestId('comments-open'));
  assert.equal(drag(sheet(screen, 'comments')).index, 1);
});

test('defaultDetent full: an expandable sheet opens at its full detent, and reopens there', async () => {
  const screen = await renderPage(`
    import { useLocal } from '@lingxia/view';
    import { Dialog } from '@liulidesign/core/Dialog';
    export function render() {
      const open = useLocal(true);
      return <page><button data-testid="again" onClick={() => open.set(true)}><text>Open</text></button><Dialog placement="bottom" open={open.value} onOpenChange={open.set} label="Reply" detents="expandable" defaultDetent="full" hasCloseButton data-testid="reply"><text>Body</text></Dialog></page>;
    }
  `);
  assert.deepEqual([drag(sheet(screen, 'reply')).points, drag(sheet(screen, 'reply')).index], [[0, '45%', '100%'], 0]);
  screen.drag(sheet(screen, 'reply'), { phase: 'settle', index: 1 });
  screen.press(screen.getByTestId('reply-close'));
  screen.press(screen.getByTestId('again'));
  assert.equal(drag(sheet(screen, 'reply')).index, 0);
});

test('an expandable sheet the page closes itself reopens halfway', async () => {
  const screen = await renderPage(`
    import { useLocal } from '@lingxia/view';
    import { Dialog } from '@liulidesign/core/Dialog';
    export function render() {
      const open = useLocal(true);
      return <page><button data-testid="again" onClick={() => open.set(true)}><text>Open</text></button><Dialog placement="bottom" open={open.value} onOpenChange={open.set} label="Reply" detents="expandable" data-testid="reply"><button data-testid="done" onClick={() => open.set(false)}><text>Done</text></button></Dialog></page>;
    }
  `);
  screen.drag(sheet(screen, 'reply'), { phase: 'settle', index: 0 });
  screen.press(screen.getByTestId('done'));
  screen.press(screen.getByTestId('again'));
  assert.equal(drag(sheet(screen, 'reply')).index, 1);
});

test('Required: with closedBy none the sheet has no off-screen point and only its buttons close it', async () => {
  const screen = await renderExample('Dialog/Dialog', 'Required');
  screen.press(screen.getByTestId('leave-open'));
  assert.deepEqual(drag(sheet(screen, 'leave')).points, [0]);
  screen.press(screen.getByTestId('stay'));
  assert.equal(sheet(screen, 'leave'), undefined);
  assert.equal(textOf(screen.getByTestId('answer')), 'Stayed');
});

test('the panel runs to the bottom edge and its content clears the home indicator: its 20 plus the inset the layer adds', async () => {
  const edges = { top: 0, right: 0, bottom: 34, left: 0 };
  const screen = await renderExample('Dialog/Dialog', 'MoveTo', { env: { insets: edges, safeArea: edges } });
  screen.press(screen.getByTestId('move-open'));
  assert.equal(sheet(screen, 'move').props.paddingBottom, 54);
});


test('Required: on a phone the actions share the footer equally, the main one last; wider they keep their widths', async () => {
  for (const [form, shared] of [[phone, true], [wide, false]]) {
    const screen = await renderExample('Dialog/Dialog', 'Required', form);
    screen.press(screen.getByTestId('leave-open'));
    const [stay, leave] = [screen.getByTestId('stay'), screen.getByTestId('leave-confirm')];
    assert.equal(stay.parent, leave.parent);
    assert.equal(stay.parent.children.indexOf(leave), stay.parent.children.length - 1, 'the main action is last');
    for (const button of [stay, leave]) assert.equal(button.props.grow === 1, shared, `${form.env.sizeClass}: ${button.testId}`);
  }
});

// A 393 pt phone: the alert's footer is 314 pt inside its padding, so each of two shared Buttons has 119 pt for its label.
const row = { footer: 314, share: 119, side: 'address-cancel address-confirm', stack: 'address-confirm address-cancel' };
const box = (width, maxContentWidth) => ({ width, height: 22, minContentWidth: Math.min(width, maxContentWidth), maxContentWidth });
const alertAt = confirmLabel => renderPage(`
  import { AlertDialog } from '@liulidesign/core/AlertDialog';
  export function render() {
    return <page><AlertDialog open onOpenChange={() => {}} label="Change the address?" confirmLabel=${JSON.stringify(confirmLabel)} data-testid="address" /></page>;
  }
`, phone);
// Nodes are read afresh after each layout: a render replaces them.
const actionsOf = screen => {
  const cancel = () => screen.getByTestId('address-cancel'), confirm = () => screen.getByTestId('address-confirm');
  const footer = () => cancel().parent;
  return {
    cancel, confirm, footer,
    // Side by side the main action is last; stacked, one action a row, each the footer's width, the main one on top
    // and first to focus and to read, Cancel at the bottom.
    stacked: () => [footer().props.flexDirection === 'column', cancel().props.grow === 1, confirm().props.grow === 1, footer().children.map(node => node.testId).join(' ')],
  };
};

test('Parts specimen: its actions are a dialog footer, shared on a phone with the main one last, at their own width wider', async () => {
  for (const [at, shared] of [[phone, true], [wide, false]]) {
    const screen = await renderExample('Dialog/Dialog', 'Parts', at);
    const button = label => { let node = screen.getByText(label); while (node.tag !== 'button') node = node.parent; return node; };
    const cancel = button('Cancel'), remove = button('Delete');
    assert.equal(cancel.parent, remove.parent);
    assert.deepEqual([cancel.parent.props.flexDirection, cancel.props.grow === 1, remove.props.grow === 1, cancel.parent.children.indexOf(remove)], ['row', shared, shared, 1]);
  }
});

test('AlertDialog opened from a compact scope in a wide window keeps its actions in one row at their own width', async () => {
  const screen = await renderPage(`
    import { AlertDialog } from '@liulidesign/core/AlertDialog';
    import { SizeClassScope } from '@lingxia/view';
    export function render() {
      return <page><SizeClassScope value="compact"><view>
        <AlertDialog open onOpenChange={() => {}} label="Change the address?" confirmLabel="Change address" data-testid="address" />
      </view></SizeClassScope></page>;
    }
  `, wide);
  const { footer, stacked } = actionsOf(screen);
  // Not shared: the footer is the window's, so neither Button grows to a share of the row and neither is measured to stack.
  assert.deepEqual(stacked(), [false, false, false, row.side]);
  assert.equal(footer().props.flexDirection, 'row');
});

test('AlertDialog on a phone: a confirm label longer than its half of the row stacks the actions, full width, the main one on top', async () => {
  const screen = await alertAt('Change address');
  const { cancel, confirm, footer, stacked } = actionsOf(screen);
  assert.deepEqual(stacked(), [false, true, true, row.side], 'side by side until measured');
  screen.layout(footer(), box(row.footer, 300));
  screen.layout(cancel(), box(row.share, 48));
  screen.layout(confirm(), box(row.share, 124));
  assert.deepEqual(stacked(), [true, false, false, row.stack], '"Change address" needs 124 pt of its 119');
  // Stacked, each Button is the footer's width and its label fits; that does not put the row back.
  screen.layout(cancel(), box(row.footer - 34, 48));
  screen.layout(confirm(), box(row.footer - 34, 124));
  assert.deepEqual(stacked(), [true, false, false, row.stack], 'a label that fits the whole width still stacks');
  // A wider footer, a phone turned on its side, tries the row again, and keeps it where the labels fit their halves.
  screen.layout(footer(), box(600, 300));
  assert.deepEqual(stacked(), [false, true, true, row.side], 'a new width tries the row');
  screen.layout(cancel(), box(262, 48));
  screen.layout(confirm(), box(262, 124));
  assert.deepEqual(stacked(), [false, true, true, row.side], 'at 262 pt a half holds the label');
});

test('Dialog on a phone: three actions stack when two labels do not fit their share, in whatever order they are measured', async () => {
  for (const order of [[0, 1, 2], [2, 1, 0], [1, 2, 0]]) {
    const screen = await renderPage(`
      import { Dialog } from '@liulidesign/core/Dialog';
      import { Button } from '@liulidesign/core/Button';
      export function render() {
        return <page><Dialog open onOpenChange={() => {}} label="Unsaved changes" actions={<>
          <Button label="Keep editing" data-testid="a" /><Button label="Leave" data-testid="b" /><Button label="Save and leave" variant="primary" data-testid="c" />
        </>} /></page>;
      }
    `, phone);
    const footer = () => screen.getByTestId('a').parent;
    screen.layout(footer(), box(314, 400));
    for (const at of order) screen.layout(screen.getByTestId('abc'[at]), box(65, [85, 40, 100][at]));
    assert.equal(footer().props.flexDirection, 'column', `measured ${order}`);
    assert.deepEqual(footer().children.map(node => node.testId), ['c', 'b', 'a']);
  }
});

test('AlertDialog on a phone: short labels keep the row, each action half of it', async () => {
  const screen = await alertAt('Change');
  const { cancel, confirm, footer, stacked } = actionsOf(screen);
  screen.layout(footer(), box(row.footer, 200));
  screen.layout(cancel(), box(row.share, 48));
  screen.layout(confirm(), box(row.share, 54));
  assert.deepEqual(stacked(), [false, true, true, row.side]);
});

test('MoveTo: the header action sits between the title and the close button', async () => {
  const screen = await renderExample('Dialog/Dialog', 'MoveTo');
  screen.press(screen.getByTestId('move-open'));
  const action = screen.getByTestId('move-new-folder');
  assert.equal(action.props.ariaLabel, 'New folder');
  const header = screen.getByText('Move to').parent;
  let at = action;
  while (at.parent !== header) at = at.parent;
  assert.equal(header.children.indexOf(at), 1);
});

test('Comments: a hairline at the top while content is under the header, at the bottom while more is under the edge; the content does not move', async () => {
  const screen = await renderExample('Dialog/Dialog', 'Comments');
  screen.press(screen.getByTestId('comments-open'));
  const body = () => screen.queryAll(node => node.tag === 'scroll' && node.props.scrollEdgeAction !== undefined)[0];
  const lines = () => {
    const { borderTopWidth: top, borderBottomWidth: bottom, marginTop, marginBottom, borderColor } = body().props;
    if (top) assert.equal(marginTop, -top, 'the line takes back its point at the top');
    if (bottom) assert.equal(marginBottom, -bottom, 'and at the bottom');
    if (top || bottom) assert.equal(borderColor, 'line', 'the line role, which high contrast strengthens');
    return [top ? 'top' : '', bottom ? 'bottom' : ''].filter(Boolean);
  };
  assert.deepEqual(lines(), [], 'nothing before the body reports its edges, so a body that fits never flashes a line');
  screen.fire(body(), 'scrollEdgeAction', JSON.stringify({ edge: 'start', at: true }));
  assert.deepEqual(lines(), ['bottom'], 'a long body reports only its start: the end is unreached');
  const at = (start, end) => {
    screen.fire(body(), 'scrollEdgeAction', JSON.stringify({ edge: 'start', at: start }));
    screen.fire(body(), 'scrollEdgeAction', JSON.stringify({ edge: 'end', at: end }));
    return lines();
  };
  assert.deepEqual([at(true, true), at(true, false), at(false, true), at(false, false)], [[], ['bottom'], ['top'], ['top', 'bottom']]);
});

test('Comments: a sheet opened again starts its lines afresh, not where the last opening left them', async () => {
  const screen = await renderExample('Dialog/Dialog', 'Comments');
  const body = () => screen.queryAll(node => node.tag === 'scroll' && node.props.scrollEdgeAction !== undefined)[0];
  const edge = (name, at) => screen.fire(body(), 'scrollEdgeAction', JSON.stringify({ edge: name, at }));
  const bottom = () => Boolean(body().props.borderBottomWidth);
  screen.press(screen.getByTestId('comments-open'));
  edge('start', true); edge('start', false); edge('end', true);
  assert.equal(bottom(), false, 'scrolled to the end: nothing more under the footer');
  screen.press(screen.getByTestId('comments-close'));
  screen.press(screen.getByTestId('comments-open'));
  edge('start', true);
  assert.equal(bottom(), true, 'opened again at the top of a long body: the line over the footer is back');
});

test('Detents: its own heights become rest points under its highest, and it opens at the lowest', async () => {
  const screen = await renderExample('Dialog/Dialog', 'Detents');
  screen.press(screen.getByTestId('nearby-open'));
  const panel = sheet(screen, 'nearby');
  assert.deepEqual(drag(panel), { axis: 'y', points: [0, '44.4%', '72.2%', '100%'], index: 2 });
  assert.equal(panel.props.height, 759.6, 'as tall as its highest detent: 90 % of the 844 pt screen');
  screen.drag(panel, { phase: 'settle', index: 1 });
  assert.equal(drag(sheet(screen, 'nearby')).index, 1);
});

test('detents: a share outside (0, 0.9] or an defaultDetent that is not one of them fails, naming the fix', async () => {
  const page = props => `
    import { Dialog } from '@liulidesign/core/Dialog';
    export function render() { return <page><Dialog placement="bottom" open onOpenChange={() => {}} label="Sheet" hasCloseButton ${props}><text>Body</text></Dialog></page>; }
  `;
  await assert.rejects(renderPage(page('detents={[0.5, 1]}')), /shares of the screen height, each above 0 and at most 0.9/);
  await assert.rejects(renderPage(page('detents={[0.3, 0.6]} defaultDetent={0.5}')), /defaultDetent 0.5 is not one of its detents/);
});

test('AlertDialog hasCancel={false}: one button acknowledges it with no action to run, still read as an alert, with no warning about its words', async () => {
  const warned = [];
  const warn = console.warn;
  console.warn = message => warned.push(String(message));
  try {
    let closed = 0;
    const screen = await renderPage(`
      import { AlertDialog } from '@liulidesign/core/Dialog';
      export function render({ actions }) { return <page><AlertDialog open onOpenChange={actions.closed} label="Saved" confirmLabel="OK" hasCancel={false} data-testid="ack" /></page>; }`, { actions: { closed: () => { closed += 1; } } });
    assert.equal(screen.getByTestId('ack').props.role, 'alertdialog');
    assert.equal(screen.queryAll(node => node.testId === 'ack-cancel').length, 0);
    screen.press(screen.getByTestId('ack-confirm'));
    await screen.settle();
    assert.equal(closed, 1);
    assert.equal(warned.length, 0);
  } finally {
    console.warn = warn;
  }
});

test('AlertDialog: a synchronous confirmAction runs and closes it in the same press; a synchronous throw stays to retry', async () => {
  const screen = await renderPage(`
    import { useLocal } from '@lingxia/view';
    import { AlertDialog } from '@liulidesign/core/Dialog';
    export function render() {
      const open = useLocal(true);
      const cleared = useLocal(0);
      const offline = useLocal(false);
      const clear = () => { if (offline.value) throw new Error('offline'); cleared.set(cleared.value + 1); };
      return <page>
        <button data-testid="reopen" onClick={() => { offline.set(true); open.set(true); }}><text>Reopen</text></button>
        <text data-testid="cleared">{String(cleared.value)}</text>
        <AlertDialog open={open.value} onOpenChange={open.set} label="Clear the list?" confirmLabel="Clear" confirmAction={clear} data-testid="clear" />
      </page>;
    }`);
  screen.press(screen.getByTestId('clear-confirm'));
  assert.equal(shown(screen, 'clear'), 0, 'closed with no turn to wait');
  assert.equal(textOf(screen.getByTestId('cleared')), '1');
  screen.press(screen.getByTestId('reopen'));
  const error = console.error;
  console.error = () => {};
  try {
    screen.press(screen.getByTestId('clear-confirm'));
    await turn(); await turn();
    screen.rerender({});
  } finally {
    console.error = error;
  }
  assert.equal(shown(screen, 'clear'), 1, 'a throw keeps it open');
  assert.equal(textOf(screen.getByTestId('clear-failure')), "That didn't work. Try again.");
});

test('Ask: confirm() shows an alert dialog in the ToastRegion and answers true on confirm, false on cancel', async () => {
  const screen = await renderExample('Dialog/Dialog', 'Ask');
  assert.equal(dialogs(screen).length, 0);
  screen.press(screen.getByTestId('ask-open'));
  const dialog = screen.getByTestId('alert');
  assert.deepEqual([dialog.props.role, dialog.props.ariaLabel], ['alertdialog', 'Archive 3 chats?']);
  screen.press(screen.getByTestId('alert-confirm'));
  await turn(); await turn();
  screen.rerender({});
  assert.equal(dialogs(screen).length, 0);
  assert.equal(textOf(screen.getByTestId('ask-outcome')), '3 archived');
  screen.press(screen.getByTestId('ask-open'));
  screen.press(screen.getByTestId('alert-cancel'));
  await turn(); await turn();
  screen.rerender({});
  assert.equal(dialogs(screen).length, 0);
  assert.equal(textOf(screen.getByTestId('ask-outcome')), '3 archived', 'cancel answers false');
});

test('confirm() with an action: a failure stays to retry and nothing resolves; success resolves true; a newer confirm answers the open one false', async () => {
  const screen = await renderPage(`
    import { useLocal } from '@lingxia/view';
    import { ToastRegion } from '@liulidesign/core/Toast';
    import { useAlertDialog } from '@liulidesign/core/Dialog';
    let fails = true;
    function Asker() {
      const alert = useAlertDialog();
      const said = useLocal('');
      const ask = (name) => alert.confirm({
        label: name, confirmLabel: 'Send',
        action: async () => { if (fails) throw Error('offline'); },
      }).then(yes => said.set(said.value + name + '=' + yes + ' '));
      return <view>
        <button data-testid="ask-a" onClick={() => { void ask('a'); }}><text>A</text></button>
        <button data-testid="ask-b" onClick={() => { void ask('b'); }}><text>B</text></button>
        <button data-testid="heal" onClick={() => { fails = false; }}><text>Heal</text></button>
        <text data-testid="said">{said.value}</text>
      </view>;
    }
    export function render() { return <page><ToastRegion><Asker /></ToastRegion></page>; }
  `);
  const said = () => textOf(screen.getByTestId('said'));
  const original = console.error;
  console.error = () => {};
  try {
    screen.press(screen.getByTestId('ask-a'));
    screen.press(screen.getByTestId('alert-confirm'));
    await turn(); await turn();
    screen.rerender({});
    assert.ok(screen.getByTestId('alert-failure'), 'the failure stays in the dialog');
    assert.equal(screen.getByTestId('alert').props.glass, 'regular');
    assert.equal(said(), '');
  } finally {
    console.error = original;
  }
  screen.press(screen.getByTestId('ask-b'));
  await turn();
  screen.rerender({});
  assert.equal(said(), 'a=false ');
  assert.equal(screen.getByTestId('alert').props.ariaLabel, 'b');
  screen.press(screen.getByTestId('heal'));
  screen.press(screen.getByTestId('alert-confirm'));
  await turn(); await turn();
  screen.rerender({});
  assert.equal(said(), 'a=false b=true ');
  assert.equal(dialogs(screen).length, 0);
});

test('MoveTo: the scrim fades with the sheet as it is dragged down', async () => {
  const screen = await renderExample('Dialog/Dialog', 'MoveTo');
  screen.press(screen.getByTestId('move-open'));
  assert.equal(sheet(screen, 'move-backdrop').props.dragScrim, 1);
});

test('Beside: a non-modal sheet has no scrim, leaves the page in use, drags between its detents and closes off screen', async () => {
  const screen = await renderExample('Dialog/Dialog', 'Beside', phone);
  screen.press(screen.getByTestId('beside-open'));
  const panel = sheet(screen, 'beside');
  assert.equal(dialogs(screen).length, 0, 'not a <dialog>');
  assert.deepEqual([panel.props.role, panel.props.ariaLabel, panel.props.ariaModal], ['dialog', 'Places', undefined]);
  assert.equal(sheet(screen, 'beside-backdrop'), undefined, 'no scrim');
  assert.deepEqual(drag(panel), { axis: 'y', points: [0, '58.3%', '100%'], index: 1 });
  screen.press(screen.getByTestId('beside-zoom'));
  assert.equal(textOf(screen.getByTestId('beside-zoom')), 'Zoom 2×', 'the page still takes presses');
  screen.drag(sheet(screen, 'beside'), { phase: 'settle', index: 0 });
  assert.equal(drag(sheet(screen, 'beside')).index, 0);
  screen.drag(sheet(screen, 'beside'), { phase: 'settle', index: 2, hidden: true });
  assert.equal(sheet(screen, 'beside'), undefined, 'off screen closes it');
  screen.press(screen.getByTestId('beside-open'));
  assert.equal(drag(sheet(screen, 'beside')).index, 1, 'it reopens at the lowest detent');
});

// With contentScrolls the body is a cell the content fills, not a scroll.
const bodyCell = panel => panel.children.find(node => node.props.gridTemplateRows !== undefined);
const scrollsUnder = node => node.tag === 'scroll' || node.children.some(scrollsUnder);

test('History: contentScrolls hands the body to the List: no scroll around it, one cell between the header and the footer that it fills', async () => {
  const screen = await renderExample('Dialog/Dialog', 'History', wide);
  screen.press(screen.getByTestId('history-open'));
  const panel = screen.getByTestId('history');
  assert.equal(panel.props.heightPercent, 100);
  assert.ok(!scrollsUnder(panel), 'the body is not a scroll');
  const list = screen.getByTestId('history-list');
  const cell = list.parent;
  assert.equal(bodyCell(panel), cell);
  const [header, , footer] = panel.children;
  assert.deepEqual(panel.children.map(node => node.tag), ['view', 'view', 'view']);
  assert.ok(header.children.some(node => node.props.role === 'heading'), 'the header comes first');
  assert.equal(textOf(footer), 'Done', 'the footer comes last');
  // The cell takes all the height the header and footer leave, and its one track is that height.
  assert.deepEqual(
    [cell.props.grow, cell.props.shrink, cell.props.flexBasis, cell.props.minHeight, cell.props.display, cell.props.gridTemplateRows, cell.props.gridTemplateColumns],
    [1, 1, 0, 0, 'grid', 'minmax(0,1fr)', 'minmax(0,1fr)'],
  );
  assert.deepEqual(cell.children, [list], 'the List is the cell\'s only item');
  // Sized by nothing of its own, the List stretches to the cell on both axes: its height is the body's.
  for (const field of ['height', 'heightPercent', 'minHeight', 'maxHeight', 'grow', 'alignSelf']) assert.equal(list.props[field], undefined, field);
  assert.equal(list.props.listCount, 30, 'rows are built as they near the screen, not all at once');
});

test('History: the List pages in from its own scroll edge, until there is no more', async () => {
  const screen = await renderExample('Dialog/Dialog', 'History', wide);
  screen.press(screen.getByTestId('history-open'));
  // Inside a scroll the List would grow to its rows and its end would never be reached; here its edge is its own.
  assert.ok(!scrollsUnder(screen.getByTestId('history')));
  const count = () => screen.getByTestId('history-list').props.listCount;
  screen.scrollEdge(screen.getByTestId('history-list'), 'start');
  await screen.settle();
  assert.equal(count(), 30, 'the top loads nothing');
  for (const expected of [60, 90, 120, 120]) {
    screen.scrollEdge(screen.getByTestId('history-list'), 'end');
    await screen.settle();
    assert.equal(count(), expected);
  }
  assert.deepEqual(wire(screen.getByTestId('history-list').props.listItemKeys.slice(29, 31)), ['h29', 'h30'], 'the next page follows on');
});

test('History: on a compact window the side panel comes up as a sheet that stands at its tallest, the List still filling its body', async () => {
  const screen = await renderExample('Dialog/Dialog', 'History', phone);
  screen.press(screen.getByTestId('history-open'));
  const panel = screen.getByTestId('history');
  assert.equal(wire(panel.props.drag).axis, 'y');
  assert.equal(panel.props.height, 766.8, '90 % of the 852 pt screen, though its content gives it no height');
  assert.ok(!scrollsUnder(panel));
  assert.equal(screen.getByTestId('history-list').parent, bodyCell(panel));
});

test('contentScrolls: a centered panel stands at its tallest; full screen and a sheet with detents keep their own height', async () => {
  const screen = await renderPage(`
    import { List } from '@lingxia/view';
    import { Dialog } from '@liulidesign/core/Dialog';
    const rows = ['a', 'b', 'c'];
    const list = () => <List aria-label="Rows" items={rows} getKey={row => row} renderItem={row => <text>{row}</text>} />;
    export function render() {
      return <page>
        <Dialog open onOpenChange={() => {}} label="Centered" contentScrolls data-testid="center">{list()}</Dialog>
        <Dialog open onOpenChange={() => {}} label="Plain" data-testid="plain"><text>Body</text></Dialog>
        <Dialog open onOpenChange={() => {}} label="Full" size="full" contentScrolls data-testid="full">{list()}</Dialog>
        <Dialog placement="bottom" detents="expandable" open onOpenChange={() => {}} label="Sheet" contentScrolls data-testid="sheet">{list()}</Dialog>
      </page>;
    }`, phone);
  assert.equal(screen.getByTestId('center').props.height, 724.2, '85 % of the 852 pt screen');
  assert.equal(screen.getByTestId('plain').props.height, undefined);
  assert.deepEqual([screen.getByTestId('full').props.height, screen.getByTestId('full').props.heightPercent], [undefined, 100]);
  assert.equal(screen.getByTestId('sheet').props.height, 766.8, 'expandable: its own 90 %');
  for (const id of ['center', 'full', 'sheet']) {
    const panel = screen.getByTestId(id);
    assert.ok(!scrollsUnder(panel), id);
    assert.equal(bodyCell(panel).children[0].tag, 'list', id);
  }
});

test('a sheet the page closes itself reopens with fresh scroll edges', async () => {
  const screen = await renderPage(`
    import { useLocal } from '@lingxia/view';
    import { Dialog } from '@liulidesign/core/Dialog';
    export function render() {
      const open = useLocal(true);
      return <page><button data-testid="again" onClick={() => open.set(true)}><text>Open</text></button><Dialog placement="bottom" open={open.value} onOpenChange={open.set} label="Reply" detents="expandable" data-testid="reply"><button data-testid="done" onClick={() => open.set(false)}><text>Done</text></button></Dialog></page>;
    }
  `);
  const body = () => screen.queryAll(node => node.tag === 'scroll' && node.props.scrollEdgeAction !== undefined)[0];
  const edge = (name, at) => screen.fire(body(), 'scrollEdgeAction', JSON.stringify({ edge: name, at }));
  edge('start', true); edge('start', false); edge('end', true);
  assert.equal(Boolean(body().props.borderBottomWidth), false, 'scrolled to the end');
  screen.press(screen.getByTestId('done'));
  screen.press(screen.getByTestId('again'));
  edge('start', true);
  assert.equal(Boolean(body().props.borderBottomWidth), true, 'opened again at the top of a long body: the line over the footer is back');
});

test('a non-modal sheet the page closes itself reopens at its opening detent', async () => {
  const screen = await renderPage(`
    import { useLocal } from '@lingxia/view';
    import { Dialog } from '@liulidesign/core/Dialog';
    export function render() {
      const open = useLocal(true);
      return <page><button data-testid="again" onClick={() => open.set(true)}><text>Open</text></button><Dialog placement="bottom" modal={false} open={open.value} onOpenChange={open.set} label="Places" detents="expandable" data-testid="beside"><button data-testid="done" onClick={() => open.set(false)}><text>Done</text></button></Dialog></page>;
    }
  `, phone);
  assert.equal(drag(sheet(screen, 'beside')).index, 1);
  screen.drag(sheet(screen, 'beside'), { phase: 'settle', index: 0 });
  assert.equal(drag(sheet(screen, 'beside')).index, 0);
  screen.press(screen.getByTestId('done'));
  assert.equal(sheet(screen, 'beside'), undefined);
  screen.press(screen.getByTestId('again'));
  assert.equal(drag(sheet(screen, 'beside')).index, 1);
});

test('glass panels leave the accent to their primary action', async () => {
  const screen = await renderPage(`
    import { Dialog } from '@liulidesign/core/Dialog';
    import { Button } from '@liulidesign/core/Button';
    export function render() { return <page>
      <Dialog glass open onOpenChange={() => {}} label="Export" data-testid="panel"
        actions={<Button variant="primary" label="Save" data-testid="save" onClick={() => {}} />} />
    </page>; }
  `);
  assert.equal(screen.getByTestId('panel').props.glass, 'regular');
  assert.equal(screen.getByTestId('save').props.background, 'accent-solid');
});

test('a glass alert is as round as a sheet, its answers capsules, and danger is in the word', async () => {
  const screen = await renderPage(`
    import { AlertDialog } from '@liulidesign/core/Dialog';
    export function render() { return <page>
      <AlertDialog destructive open onOpenChange={() => {}} label="Delete this note?" description="glass message" confirmLabel="Delete" confirmAction={() => {}} data-testid="glass" />
    </page>; }
  `, phone);
  const props = id => screen.getByTestId(id).props;
  for (const id of ['glass-cancel', 'glass-confirm']) assert.ok(props(id).radius > 100, id);
  assert.equal(props('glass-confirm').background, props('glass-cancel').background);
  assert.equal(props('glass-confirm').color, 'danger');
  assert.equal(screen.getByText('glass message').props.color, 'text', 'the message keeps the full ink on glass');
});
