import { cx, useEnv, useLocal } from '@lingxia/view';
import { Button } from '@liulidesign/core/Button';
import { Outline } from '@liulidesign/core/Outline';
import { audio, callout, codeBlock, createDocument, details, fileBlock, heading, image, list, listItem, mathBlock, paragraph, quote, run, table, video } from '../schema/helpers';
import { JinshuView, useJinshuNav } from './JinshuView';
import { jinshuViewRecipe } from './JinshuView.recipe';

const lesson = createDocument({
  title: 'Limits',
  blocks: [
    heading(2, 'What a limit says', { id: 'h1' }),
    paragraph([run('A limit describes where a function '), run('heads', { bold: true }), run(', not where it is.')], { id: 'p1' }),
    image('public/photos/photo-1.png', { alt: 'The sea running out to the horizon at sunset', width: 480, height: 360, caption: 'The horizon: the sea heads toward it and never arrives.', id: 'g1' }),
    mathBlock('\\lim_{x \\to 1} \\frac{x^2 - 1}{x - 1} = 2', { id: 'm1' }),
    list('task', [listItem('Read the definition', { id: 'i1', checked: true }), listItem('Try the exercises', { id: 'i2', checked: false })], { id: 'l1' }),
    callout('tip', [paragraph('Sketch the graph first.', { id: 'p2' })], { title: 'Tip', id: 'c1' }),
    table(['Notation', 'Read as', 'Means'], [['lim x→a f(x)', 'the limit of f at a', 'where f heads near a'], ['x→a⁺', 'from the right', 'only x greater than a']], { id: 't1' }),
    quote([paragraph('The limit does not care what happens at the point itself.', { id: 'q1p' })], { id: 'q1' }),
    details('Why the hollow point?', [paragraph('Dividing by x − 1 is undefined at 1, so the graph has a hole there.', { id: 'd1p' })], { id: 'd1' }),
    codeBlock('const f = (x: number) => x * x;\nf(2);', { language: 'ts', id: 'k1', filename: 'square.ts' }),
    fileBlock('https://example.com/limits.pdf', 'limits.pdf', { pageCount: 12, sizeBytes: 482_000, id: 'f1' }),
  ],
});

// Big Buck Bunny (c) Blender Foundation, CC BY 3.0: a public 10 s clip, as core's video examples use.
const course = createDocument({
  title: 'Week 3: continuity',
  blocks: [
    paragraph('Watch the lecture before the exercise set; it unlocks once you have seen it through.', { id: 'cp' }),
    video('https://test-videos.co.uk/vids/bigbuckbunny/mp4/h264/720/Big_Buck_Bunny_720_10s_1MB.mp4', {
      poster: 'https://peach.blender.org/wp-content/uploads/title_anouncement.jpg',
      durationMs: 10_000,
      caption: 'Lecture 3, recorded on 12 March.',
      chapters: [{ title: 'Definition', atMs: 0 }, { title: 'Three conditions', atMs: 3_000 }, { title: 'Worked examples', atMs: 6_000 }],
      id: 'v1',
    }),
    audio('https://test-videos.co.uk/vids/bigbuckbunny/mp4/h264/720/Big_Buck_Bunny_720_10s_1MB.mp4', {
      title: 'Recap',
      durationMs: 10_000,
      transcript: [paragraph('A function is continuous at a point when its limit there equals its value.', { id: 'tr1' })],
      id: 'a1',
    }),
  ],
});

const handbook = createDocument({
  title: 'Course handbook',
  blocks: [
    paragraph('Everything you need for the term, in two files.', { id: 'hp' }),
    fileBlock('https://example.com/handbook.pdf', 'handbook.pdf', { pageCount: 36, sizeBytes: 2_400_000, display: 'inline', id: 'hf1' }),
    fileBlock('https://example.com/timetable.xlsx', 'timetable.xlsx', { sizeBytes: 64_000, description: 'Spring term', id: 'hf2' }),
  ],
});

/** A lesson: text, an image with its caption, a formula, a task list, a tip, a table, a quote, a fold, code and an attachment. */
export function Lesson() {
  return <JinshuView doc={lesson} data-testid="lesson" />;
}

/** A returning reader is offered their last position above the document. */
export function Resume() {
  return <JinshuView doc={lesson} progress={{ position: { blockId: 'h1', offset: 0 }, blocks: {}, media: {} }} data-testid="resume" />;
}

/** A course page whose video can only be scrubbed back over what was watched, at up to 1.5×. */
export function Course() {
  return <JinshuView doc={course} mediaPolicy={{ seek: 'played-only', maxRate: 1.5 }} data-testid="course" />;
}

/** Attachments: the app decides which files may show inline and handles the download. */
export function Attachments() {
  const said = useLocal('');
  return (
    <view className="gap-2">
      <JinshuView
        doc={handbook}
        filePolicy={{ default: 'attachment', inline: 'allow' }}
        onFileClick={(src, { action }) => said.set(`${action === 'open' ? 'Opening' : 'Downloading'} ${src.split('/').pop()}`)}
        data-testid="attachments"
      />
      {said.value !== '' && <text role="status" className="text-footnote text-muted">{said.value}</text>}
    </view>
  );
}

/** Waiting for the document: placeholders where the title and the first blocks will be. */
export function Loading() {
  return <JinshuView doc={null} data-testid="loading" />;
}

const guide = createDocument({
  title: 'Onboarding guide',
  blocks: [
    heading(2, 'Your first day', { id: 'g1' }),
    paragraph('Collect your badge at reception and set up your laptop with IT.', { id: 'g1p' }),
    heading(2, 'Your first week', { id: 'g2' }),
    paragraph('Meet your team, read the handbook and pick a starter task.', { id: 'g2p' }),
    heading(3, 'Accounts to request', { id: 'g3' }),
    paragraph('Email, chat, the code host and the design library.', { id: 'g3p' }),
    heading(2, 'Your first month', { id: 'g4' }),
    paragraph('Ship your starter task and book a check-in with your manager.', { id: 'g4p' }),
  ],
});

/** A button of the page's opens find, as Mod+F does: what a phone needs. */
export function Find() {
  const nav = useJinshuNav();
  return (
    <view className="gap-3">
      <Button label="Find" startIcon="search" size="sm" variant="tonal" onClick={nav.openFind} data-testid="open-find" />
      <JinshuView doc={guide} nav={nav} data-testid="find" />
    </view>
  );
}

/** Beside an Outline on a wide screen (above it on a phone), sharing one nav handle: pressing a heading scrolls the reader to it, and scrolling the reader moves the tint. */
export function WithOutline() {
  const nav = useJinshuNav();
  const isSide = useEnv().sizeClass === 'regular';
  return (
    <view className={isSide ? 'flex-row items-start gap-6' : 'gap-4'}>
      <Outline {...nav.outline(guide)} className={isSide ? 'w-48 shrink-0' : undefined} data-testid="guide-outline" />
      <scroll onVisibleChange={nav.onVisibleChange} className="grow min-w-0 max-h-72">
        <JinshuView doc={guide} nav={nav} />
      </scroll>
    </view>
  );
}

/** The home tile. */
export function Specimen() {
  // A document's type is too large for a tile: its title, a line and a tip, drawn small in the view's own callout tint.
  const tip = jinshuViewRecipe.callout;
  return (
    <view className="w-36 gap-1.5">
      <text className="text-callout font-semibold text-text">Limits</text>
      <text className="text-caption text-text">Where a function heads.</text>
      <view className={cx('rounded-control px-2 py-1.5', tip.tone.tip)}>
        <text className="text-caption text-text">Sketch it first.</text>
      </view>
    </view>
  );
}
