import type { ComponentDoc } from '../doc';

export const doc: ComponentDoc = {
  name: 'CommentThread',
  category: 'content',
  status: 'preview',
  since: '2026-12-03',
  summary: 'A discussion on one thing, its replies, and resolving it',
  description:
    'CommentThread holds a discussion on one thing: the opening comment and its replies in order, each with its author\'s face, name and time. ' +
    'With `onReply` it ends in a field for a reply; with `onResolvedChange` it can be resolved, which folds it to its opening comment and how many replies it has, and reopened. ' +
    'CommentPin marks a thread\'s place on a picture or a page with the face of who opened it, and CommentLayer lays pins over the picture and, with `onPlace`, takes a tap to start a comment there.',
  keywords: ['comments', 'thread', 'reply', 'resolve', 'annotation', 'pin', 'feedback', 'review', 'discussion'],
  propsType: 'CommentThreadProps',
  otherPropsTypes: ['CommentData', 'CommentAuthor', 'CommentPinProps', 'CommentLayerProps'],
  recipe: { map: 'commentThreadRecipe', parts: 'commentThreadParts' },
  anatomy: [
    { part: 'root', required: true, description: 'The thread, a group named by `label`.' },
    { part: 'comments', required: true, description: 'The comments, a list in the order they were posted.' },
    { part: 'comment', required: true, description: 'A comment: its author\'s face, name, time and text, and the app\'s `actions` at the end of its line.' },
    { part: 'folded', required: false, description: 'Once resolved: the opening comment on one line, how many replies there are, and Reopen.' },
    { part: 'layer', required: false, description: 'CommentLayer: the picture, the area that takes a tap with `onPlace`, and the pins over it.' },
    { part: 'pin', required: false, description: 'CommentPin: a button with the author\'s face, centered on its place.' },
  ],
  accessibility: {
    pattern: null,
    name: 'label',
    description: [],
    states: [{ state: 'pressed', from: 'CommentPin selected' }],
    keyboard: [
      { keys: 'Tab', effect: 'To each comment\'s actions, Resolve, then the reply field and its send button' },
      { keys: 'Enter or Space on Resolve or Reopen', effect: 'Runs onResolvedChange; focus moves to the button that takes its place' },
      { keys: 'Enter or Space on a pin', effect: 'Runs onClick' },
    ],
    contrast: [
      { what: 'comment text', pair: ['text', 'surface'], minimum: '4.5:1' },
      { what: 'time', pair: ['text-muted', 'surface'], minimum: '4.5:1' },
    ],
    notes: [
      'A pin is read as whose comment it is and how many replies it has.',
      'Starting a comment at a place on the picture is by pointer; give keyboard users another way to comment, such as a button that starts one on the whole picture.',
    ],
  },
  guidance: {
    do: [
      'Open the chosen pin\'s thread beside or below the picture, so the picture stays in view.',
      'Put edit and delete for one\'s own comments in `renderActions`, as a Menu.',
    ],
    dont: [
      'Nest replies to replies: a thread is flat, as people read it.',
      'Use it for a conversation with an assistant; use MessageBubble and Composer.',
    ],
  },
  examples: [
    { name: 'Thread', title: 'Reply, resolve, and each comment\'s menu' },
    { name: 'Resolved', title: 'Resolved: folded, with a way to reopen' },
    { name: 'Pins', title: 'Pins on a picture, each opening its thread' },
  ],
  gaps: [],
  limits: ['A pin\'s place is a share of the picture\'s width and height; a picture that is cropped differently moves its pins with it.'],
  related: ['Composer', 'Avatar', 'Timestamp', 'MessageBubble'],
  gallery: {
    specimen: 'Specimen',
    tagline: 'Threads and pins',
    order: 25,
    page: {
      lead: 'Use a comment thread for a discussion on one thing that is settled and put away.',
      hero: 'Thread',
      variants: [
        { name: 'Resolved', title: 'Resolved: folded, with a way to reopen' },
        { name: 'Pins', title: 'Pins on a picture, each opening its thread' },
      ],
    },
  },
};
