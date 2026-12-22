import { definePage, LxError } from '@lingxia/logic';

export interface Episode {
  id: string;
  title: string;
  /** Length in seconds. */
  duration: number;
  src: string;
  poster: string;
}

// Sample clips: Big Buck Bunny (c) Blender Foundation, CC BY 3.0. Replace with your catalogue.
const clip = (height: number) => `https://test-videos.co.uk/vids/bigbuckbunny/mp4/h264/${height}/Big_Buck_Bunny_${height}_10s_1MB.mp4`;
const poster = 'https://peach.blender.org/wp-content/uploads/title_anouncement.jpg';

export default definePage({
  data: {
    episodes: [
      { id: 'e1', title: 'The meadow', duration: 10, src: clip(360), poster },
      { id: 'e2', title: 'Three visitors', duration: 10, src: clip(720), poster },
      { id: 'e3', title: 'The trap', duration: 10, src: clip(1080), poster },
    ] as Episode[],
    watched: [] as string[],
  },
  actions: page => ({
    markWatched({ id }: { id: string }) {
      if (!page.data.episodes.some(episode => episode.id === id)) {
        throw new LxError(`no episode ${id}`, { code: 'E_NOT_FOUND' });
      }
      if (!page.data.watched.includes(id)) page.update(d => { d.watched.push(id); });
    },
  }),
});
