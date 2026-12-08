import { useVideo } from '@lingxia/view';
import { VideoPlayer } from './VideoPlayer';

// Big Buck Bunny (c) Blender Foundation, CC BY 3.0: one 10 s clip at three public qualities.
const sources = [360, 720, 1080].map(height => ({
  src: `https://test-videos.co.uk/vids/bigbuckbunny/mp4/h264/${height}/Big_Buck_Bunny_${height}_10s_1MB.mp4`,
  label: `${height}p`,
}));
const poster = 'https://peach.blender.org/wp-content/uploads/title_anouncement.jpg';

/** The picture with its controls over it; the qualities fill the settings menu. */
export function Standard() {
  const player = useVideo();
  return <VideoPlayer player={player} label="Big Buck Bunny" sources={sources} poster={poster} data-testid="standard" />;
}

/** The controls in a row under the picture. */
export function UnderThePicture() {
  const player = useVideo();
  return <VideoPlayer player={player} label="Big Buck Bunny" src={sources[0].src} poster={poster} variant="bar" data-testid="under" />;
}

const captions = [{ id: 'en', label: 'English', cues: [{ start: 0, end: 4, text: 'A big rabbit wakes up.' }, { start: 4, end: 10, text: 'Three rodents watch him.' }] }];

/** Captions over the picture, kept above the bar, here and full screen. */
export function Captions() {
  const player = useVideo();
  return <VideoPlayer player={player} label="Big Buck Bunny" src={sources[0].src} poster={poster} subtitles={captions} data-testid="captioned" />;
}

/** A source that cannot be reached: the bar says why and offers Retry. */
export function Unreachable() {
  const player = useVideo();
  return <VideoPlayer player={player} label="A clip that is not there" src="https://video.invalid/clip.mp4" variant="bar" data-testid="unreachable" />;
}

/** The home tile. */
export function Specimen() {
  const player = useVideo();
  return <VideoPlayer player={player} label="Big Buck Bunny" src={sources[0].src} poster={poster} className="w-28" />;
}
