import { expect, test } from '@lingxia/test';

// Specimens whose geometry depends on the cell width, at the window width the driver set
// (`scripts/width-matrix.sh` resizes, then passes `--arg width=<pt>`): each stays inside the
// screen, and a light and a dark picture of it is attached.
test.configure({ tags: ['width'] });

const args = (globalThis as any).__LINGXIA_AUTOMATION_HOST__?.args ?? {} as Record<string, string>;
const wanted = Number(args.width) || 0;
const pause = (ms: number) => new Promise<void>(resolve => setTimeout(resolve, ms));

/** Each page and the specimens on it; `open` taps a field first and shoots what it opens. */
const specimens: { page: string; ids: string[]; open?: { tap: string; ids: string[] } }[] = [
  { page: 'calendar', ids: ['due', 'stay'] },
  { page: 'date-range-input', ids: ['stay'], open: { tap: 'stay', ids: ['stay-calendar'] } },
  { page: 'message-bubble', ids: ['searched', 'delete'] },
  { page: 'citation', ids: ['answer'] },
  { page: 'conversation-scroll-button', ids: ['messages'] },
  { page: 'composer', ids: ['reply', 'prompt'] },
];

async function shoot(t: any, ids: string[], label: string, width: number) {
  const view = t.app.view;
  const problems: string[] = [];
  for (const theme of ['light', 'dark'] as const) {
    await view.environment({ appearance: theme, still: true });
    for (const id of ids) {
      await view.testId(id).scrollIntoView().catch(() => {});
      await view.settled().catch(() => {});
      await pause(300);
      const box = await view.testId(id).boundingBox();
      if (theme === 'light' && (box.x < -1 || box.x + box.width > width + 1))
        problems.push(`${label} ${id}: ${Math.round(box.x)}..${Math.round(box.x + box.width)} on a ${width} pt screen`);
      await t.attach(`${label}-${id}-${width}-${theme}.png`, await view.screenshot());
      await t.attach(`${label}-${id}-${width}-${theme}.json`, { box, width });
    }
  }
  await view.environment(null);
  return problems;
}

for (const { page, ids, open } of specimens) {
  test(`width: ${page}`, { start: { page }, timeout: 180_000 }, async (t) => {
    const view = t.app.view;
    const { width } = await view.viewport();
    if (wanted) expect(Math.abs(width - wanted) <= 2, `the page is ${width} pt wide, the driver asked for ${wanted}`).toBe(true);
    const problems = await shoot(t, ids, page, Math.round(width));
    if (open) {
      await view.testId(open.tap).click();
      await pause(800);
      problems.push(...await shoot(t, open.ids, `${page}-open`, Math.round(width)));
    }
    expect(problems, problems.join('\n') || 'inside the screen').toEqual([]);
  });
}
