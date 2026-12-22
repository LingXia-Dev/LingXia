import { cx, useLocal } from '@lingxia/view';
import { Button } from '../Button/Button';
import { LogStream, type LogEntry, type LogLevel } from './LogStream';
import { logStreamRecipe } from './LogStream.recipe';

const start = Date.UTC(2026, 0, 12, 9, 41, 3, 120);
const esc = '\x1b';

const steps: [LogLevel, string, string][] = [
  ['info', 'build', `${esc}[1mCompiling${esc}[0m 42 modules`],
  ['debug', 'build', 'resolved 318 packages from the lockfile'],
  ['info', 'build', `${esc}[32m✓${esc}[0m styles bundled in 412 ms`],
  ['warn', 'build', `${esc}[33munused export${esc}[0m formatPrice in src/cart/price.ts`],
  ['info', 'test', `running 128 tests`],
  ['error', 'test', `${esc}[31m✗ checkout total includes tax${esc}[0m: expected 21.40, got 20.00`],
  ['info', 'test', `${esc}[32m127 passed${esc}[0m, ${esc}[31m1 failed${esc}[0m`],
  ['debug', 'deploy', 'upload skipped: tests failed'],
];

function entriesOf(count: number): LogEntry[] {
  return Array.from({ length: count }, (_, index) => {
    const [level, source, text] = steps[index % steps.length];
    return { id: `l${index + 1}`, time: start + index * 137, level, source, text };
  });
}

/** A build that keeps writing: at the end the log follows new lines; read up and it holds, counting what arrives. */
export function Live() {
  const count = useLocal(24);
  return (
    <view className="gap-3">
      <LogStream label="Build output" items={entriesOf(count.value)} data-testid="build" />
      <Button label="Write 4 lines" size="sm" onClick={() => count.set(count.value + 4)} className="self-start" data-testid="write" />
    </view>
  );
}

/** Without the toolbar or times: a short output shown as it was printed. */
export function Plain() {
  return <LogStream label="Install output" items={entriesOf(5)} hasToolbar={false} hasTimestamps={false} data-testid="install" />;
}

/** Nothing logged yet. */
export function Empty() {
  return <LogStream label="Deploy output" items={[]} data-testid="deploy" />;
}

export function Specimen() {
  // A stream is taller than a tile: three of its lines, in its own row styles.
  const lines: [LogLevel, string][] = [['info', 'Started'], ['warn', 'Slow test'], ['error', 'Failed']];
  return (
    <view className="w-36 overflow-hidden rounded-control border border-line bg-text/4 py-1.5">
      {lines.map(([level, words]) => (
        <text key={level} className={cx(logStreamRecipe.row.base, logStreamRecipe.row.level[level], 'truncate')}>
          <span className={cx(logStreamRecipe.level.base, logStreamRecipe.level.level[level])}>{`${level.toUpperCase().padEnd(5)} `}</span>
          {words}
        </text>
      ))}
    </view>
  );
}
