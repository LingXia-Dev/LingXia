export interface VideoSubtitleCue {
  /** Cue start time in seconds. */
  start: number;
  /** Cue end time in seconds. */
  end: number;
  /** Plain caption text (lines separated by `\n`). */
  text: string;
}

export interface VideoSubtitleTrack {
  /** Track identifier, such as a BCP 47 tag (`'en'`, `'zh-CN'`). */
  id: string;
  /** Human-readable track name (`'English'`, `'中文'`). */
  label: string;
  /** Raw WebVTT document text (`WEBVTT...`). Ignored when `cues` is provided. */
  vtt?: string;
  /** Pre-parsed cues; takes precedence over `vtt`. */
  cues?: readonly VideoSubtitleCue[];
}

const TIMESTAMP = /^(?:(\d+):)?(\d{2}):(\d{2})[.,](\d{3})$/;
const vttCache = new Map<string, readonly VideoSubtitleCue[]>();
const MAX_CACHE = 32;

function parseTimestamp(token: string): number | null {
  const match = TIMESTAMP.exec(token.trim());
  if (!match) return null;
  const hours = match[1] ? Number(match[1]) : 0;
  const minutes = Number(match[2]);
  const seconds = Number(match[3]);
  const millis = Number(match[4]);
  return hours * 3600 + minutes * 60 + seconds + millis / 1000;
}

function cleanCueText(raw: string): string {
  return raw
    .replace(/<[^>]+>/g, '')
    .replace(/&amp;/g, '&')
    .replace(/&lt;/g, '<')
    .replace(/&gt;/g, '>')
    .replace(/&nbsp;/g, ' ')
    .trim();
}

/**
 * Parses a WebVTT document into timed subtitle cues. Handles `WEBVTT` headers, `NOTE` blocks,
 * optional cue identifiers, `HH:MM:SS.mmm` / `MM:SS.mmm` timestamps, and basic inline VTT tags.
 */
export function parseWebVTT(vtt: string): VideoSubtitleCue[] {
  const cues: VideoSubtitleCue[] = [];
  const blocks = vtt.replace(/\r\n?/g, '\n').split(/\n{2,}/);
  for (const block of blocks) {
    const lines = block.split('\n').map(l => l.trimEnd());
    if (!lines.length) continue;
    const first = lines[0].trim();
    if (!first || first.startsWith('WEBVTT') || first.startsWith('NOTE') || first.startsWith('STYLE') || first.startsWith('REGION')) {
      continue;
    }
    let arrowIndex = lines.findIndex(line => line.includes('-->'));
    if (arrowIndex < 0) continue;
    const timing = lines[arrowIndex].split('-->');
    if (timing.length < 2) continue;
    const start = parseTimestamp(timing[0]);
    const end = parseTimestamp(timing[1].trim().split(/\s+/)[0]);
    if (start === null || end === null || end <= start) continue;
    const text = cleanCueText(lines.slice(arrowIndex + 1).join('\n'));
    if (text) cues.push({ start, end, text });
  }
  return cues;
}

export function cuesForTrack(track: VideoSubtitleTrack | undefined): readonly VideoSubtitleCue[] {
  if (!track) return [];
  if (track.cues) return track.cues;
  if (!track.vtt) return [];
  let cached = vttCache.get(track.vtt);
  if (!cached) {
    cached = parseWebVTT(track.vtt);
    if (vttCache.size >= MAX_CACHE) {
      const oldest = vttCache.keys().next().value;
      if (oldest !== undefined) vttCache.delete(oldest);
    }
    vttCache.set(track.vtt, cached);
  }
  return cached;
}

export function activeCuesAt(cues: readonly VideoSubtitleCue[], time: number): string {
  if (!cues.length || !Number.isFinite(time)) return '';
  const active: string[] = [];
  for (const cue of cues) {
    if (time >= cue.start && time < cue.end) active.push(cue.text);
  }
  return active.join('\n');
}
