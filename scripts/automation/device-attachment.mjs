import { readFileSync, realpathSync, statSync } from 'node:fs';
import { join } from 'node:path';

export function attachment(root, item, name) {
  if (![item.id, name].every(v => /^[a-zA-Z0-9_-]+(?:\.json)?$/.test(v)) || item.attempt !== 0) {
    throw new Error('invalid case or attachment');
  }
  const path = 'attachments/' + item.id + '/attempt-' + item.attempt + '/' + name;
  const matches = item.attachments.filter(a => a.name === name || a.path === path);
  const [entry] = matches;
  if (matches.length !== 1 || entry.name !== name || entry.path !== path) throw new Error('wrong attachment');
  const file = join(realpathSync(root), path);
  if (realpathSync(file) !== file || !statSync(file).isFile()) throw new Error('invalid attachment path');
  return { ...entry, data: JSON.parse(readFileSync(file, 'utf8')) };
}
