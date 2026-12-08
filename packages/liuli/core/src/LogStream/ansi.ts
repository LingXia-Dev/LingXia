/** A stretch of a log line in one look: a foreground role, bold, dim. */
export interface AnsiRun {
  text: string;
  color?: AnsiColor;
  isBold?: boolean;
  isDim?: boolean;
}

export type AnsiColor = 'muted' | 'danger' | 'success' | 'warning' | 'accent' | 'magenta' | 'info';

// The eight terminal colours onto theme roles, so a log reads in the page's light or dark palette.
const colors: Record<number, AnsiColor | undefined> = {
  0: 'muted', 1: 'danger', 2: 'success', 3: 'warning', 4: 'accent', 5: 'magenta', 6: 'info', 7: undefined,
};

// SGR sequences carry the look; every other escape sequence (cursor moves, titles) is dropped.
const escape = /\x1b\[([0-9;]*)m|\x1b\[[0-9;?]*[A-Za-z]|\x1b\][^\x07\x1b]*(?:\x07|\x1b\\)/g;

/** Splits a line at its colour codes; text without any comes back as one plain run. */
export function ansiRuns(line: string): AnsiRun[] {
  const runs: AnsiRun[] = [];
  let look: Omit<AnsiRun, 'text'> = {};
  let at = 0;
  const push = (text: string) => {
    if (text === '') return;
    const last = runs[runs.length - 1];
    if (last && last.color === look.color && last.isBold === look.isBold && last.isDim === look.isDim) last.text += text;
    else {
      const run: AnsiRun = { text };
      if (look.color) run.color = look.color;
      if (look.isBold) run.isBold = true;
      if (look.isDim) run.isDim = true;
      runs.push(run);
    }
  };
  for (const match of line.matchAll(escape)) {
    push(line.slice(at, match.index));
    at = match.index! + match[0].length;
    if (match[1] === undefined) continue;
    const codes = match[1] === '' ? [0] : match[1].split(';').map(Number);
    for (let i = 0; i < codes.length; i++) {
      const code = codes[i];
      if (code === 0) look = {};
      else if (code === 1) look = { ...look, isBold: true };
      else if (code === 2) look = { ...look, isDim: true };
      else if (code === 22) look = { ...look, isBold: undefined, isDim: undefined };
      else if (code === 39) look = { ...look, color: undefined };
      else if (code >= 30 && code <= 37) look = { ...look, color: colors[code - 30] };
      else if (code >= 90 && code <= 97) look = { ...look, color: colors[code - 90] };
      // 256-colour and true-colour forms carry their own arguments; skip them, keep the default colour.
      else if (code === 38 || code === 48) i += codes[i + 1] === 5 ? 2 : codes[i + 1] === 2 ? 4 : 0;
    }
  }
  push(line.slice(at));
  return runs;
}

/** The line as it reads, its codes removed. */
export function ansiText(line: string): string {
  return line.replace(escape, '');
}
