// The CLI's install script from the repository root, on a short address: <site>/install.sh
import { readFileSync } from 'node:fs';
import { join } from 'node:path';

export const GET = () => new Response(readFileSync(join(process.cwd(), '../install.sh')));
