// A second Node test reporter. Do not include test output, errors or absolute paths.
import { relative } from 'node:path';

export default async function* report(events) {
  for await (const { type, data } of events) {
    if (type !== 'test:pass' && type !== 'test:fail') continue;
    if (!data.file || data.details?.type === 'suite') continue;
    const file = relative(process.cwd(), data.file).replaceAll('\\', '/');
    const status = data.skip || data.todo ? 'skipped' : type === 'test:pass' ? 'passed' : 'failed';
    yield JSON.stringify({ file, name: data.name, status }) + '\n';
  }
}
