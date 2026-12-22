import { test } from 'node:test';
import assert from 'node:assert/strict';
import { textOf } from '@lingxia/view/testing/wire';
import { renderExample } from '../testing/harness.mjs';

const said = screen => screen.queryAll(node => node.props.role === 'status').map(textOf).join('');
const items = screen => screen.queryAll(node => node.props.role === 'listitem');

test('Thread: each comment in order with its author, its time in words, and an edit mark; one menu per comment', async () => {
  const screen = await renderExample('CommentThread/CommentThread', 'Thread');
  const thread = screen.getByTestId('thread');
  assert.equal(thread.props.ariaLabel, 'Comments on the headline');
  assert.equal(items(screen).length, 3);
  const second = screen.getByTestId('thread-comment-c2');
  assert.ok(textOf(second).includes('Kai Chen3 hours ago'));
  assert.ok(textOf(second).includes('Edited'));
  assert.ok(textOf(screen.getByTestId('thread-comment-c3')).includes('13 minutes ago'));
  screen.press(screen.queryAll(node => node.props.ariaLabel === 'More for Kai Chen\'s comment')[0]);
  assert.equal(said(screen), 'Menu for c2');
});

test('Thread: a reply joins the end and the field empties; resolving folds it, and Reopen opens it again', async () => {
  const screen = await renderExample('CommentThread/CommentThread', 'Thread');
  screen.type(screen.getByTestId('thread-reply'), '  Shortened in draft 4.  ');
  screen.press(screen.getByTestId('thread-reply-send'));
  assert.equal(items(screen).length, 4);
  assert.ok(textOf(screen.getByTestId('thread-comment-c4')).endsWith('Shortened in draft 4.'));
  assert.equal(screen.getByTestId('thread-reply').props.value ?? '', '');
  screen.press(screen.getByTestId('thread-resolve'));
  assert.equal(items(screen).length, 0);
  assert.ok(textOf(screen.getByTestId('thread')).includes('3 replies'));
  assert.ok(textOf(screen.getByTestId('thread')).includes('Resolved'));
  screen.press(screen.getByTestId('thread-reopen'));
  assert.equal(items(screen).length, 4);
});

test('Thread: focus follows Resolve to Reopen and back, so a keyboard user stays on the control', async () => {
  const screen = await renderExample('CommentThread/CommentThread', 'Thread');
  assert.equal(screen.getByTestId('thread-resolve').props.focusRequest, undefined, 'nothing asks for focus at first');
  screen.press(screen.getByTestId('thread-resolve'));
  assert.equal(screen.getByTestId('thread-reopen').props.focusRequest, 1);
  screen.press(screen.getByTestId('thread-reopen'));
  assert.equal(screen.getByTestId('thread-resolve').props.focusRequest, 2);
});

test('Resolved: folded to its opening comment on one line, how many replies, and no field to reply', async () => {
  const screen = await renderExample('CommentThread/CommentThread', 'Resolved');
  assert.ok(textOf(screen.getByTestId('resolved')).includes('Ana Lima: The headline wraps'));
  assert.ok(textOf(screen.getByTestId('resolved')).includes('2 replies'));
  assert.throws(() => screen.getByTestId('resolved-reply'));
});

test('Pins: each is named by its author and replies, placed at its share of the picture; a tap on the picture gives its place', async () => {
  const screen = await renderExample('CommentThread/CommentThread', 'Pins');
  const first = screen.getByTestId('pin-p1');
  assert.equal(first.props.ariaLabel, 'Comment by Ana Lima, 2 replies');
  assert.equal(screen.getByTestId('pin-p2').props.ariaLabel, 'Comment by Lee Park');
  assert.deepEqual([first.props.insetLeft, first.props.insetTop], ['30%', '32%']);
  assert.equal(screen.getByTestId('pinned').props.ariaLabel, 'Comments by Ana Lima');
  screen.press(screen.getByTestId('pin-p2'));
  assert.equal(screen.getByTestId('pinned').props.ariaLabel, 'Comments by Lee Park');
  screen.press(screen.getByTestId('pin-p2'));
  assert.throws(() => screen.getByTestId('pinned'));
  screen.pointer(screen.getByTestId('photo-target'), { phase: 'up', x: 150, y: 60, width: 300, height: 240 });
  assert.equal(said(screen), 'New comment at 50%, 25%');
});
