// Windows cmd resolves a bare command in the current directory first, trying every PATHEXT
// extension, and the default PATHEXT includes .JS. So a `node.js` beside a package.json makes
// every `node …` npm script run there open it in Windows Script Host, which hangs where no one
// can dismiss its dialog (ssh, CI, services).
import { execFileSync } from 'node:child_process';
import { readdirSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

export const COMMANDS = ['node', 'npm', 'npx', 'tsc', 'git', 'cmd', 'lingxia', 'lxdev'];
export const PATHEXT = ['.com', '.exe', '.bat', '.cmd', '.vbs', '.vbe', '.js', '.jse', '.wsf', '.wsh', '.msc'];

/** The file names in `names` that cmd would run in place of one of COMMANDS. */
export function shadowing(names) {
  return names.filter(name => {
    const lower = name.toLowerCase();
    const dot = lower.lastIndexOf('.');
    return dot > 0 && COMMANDS.includes(lower.slice(0, dot)) && PATHEXT.includes(lower.slice(dot));
  });
}

function main() {
  const root = join(dirname(fileURLToPath(import.meta.url)), '..', '..');
  const manifests = execFileSync('git', ['ls-files', '*package.json'], { cwd: root, encoding: 'utf8' })
    .split('\n')
    .filter(path => path && !path.includes('node_modules/'));
  const found = [];
  for (const dir of new Set(manifests.map(dirname))) {
    for (const name of shadowing(readdirSync(join(root, dir)))) found.push(join(dir, name));
  }
  if (found.length) {
    console.error(`These files shadow a command for scripts run beside them on Windows; rename them:\n  ${found.join('\n  ')}`);
    process.exit(1);
  }
  console.log(`no command-shadowing files beside ${manifests.length} package.json files`);
}

if (process.argv[1] === fileURLToPath(import.meta.url)) main();
