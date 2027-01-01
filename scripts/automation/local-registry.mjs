// An npm registry in this process, for the length of a test. It serves what is published to it or
// added from an archive, and with `upstream` every other package and version from there, but for
// the packages in `without`.
import { execFileSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import { readFileSync } from 'node:fs';
import { createServer } from 'node:http';
import { basename, dirname } from 'node:path';

export async function localRegistry({ upstream, without = [] } = {}) {
  const packages = new Map();
  const files = new Map();

  function put(manifest, bytes, tag) {
    const { name, version } = manifest;
    const entry = packages.get(name) ?? { name, 'dist-tags': {}, versions: {} };
    const file = `/-/files/${encodeURIComponent(name)}-${version}.tgz`;
    files.set(file, bytes);
    const integrity = `sha512-${createHash('sha512').update(bytes).digest('base64')}`;
    entry.versions[version] = { ...manifest, dist: { tarball: registry.url + file, integrity } };
    entry['dist-tags'][tag] = version;
    packages.set(name, entry);
  }

  async function answer(request, response) {
    const json = (status, body) => response.writeHead(status, { 'content-type': 'application/json' }).end(JSON.stringify(body));
    const path = new URL(request.url, 'http://registry').pathname;
    if (files.has(path)) return response.writeHead(200).end(files.get(path));
    const name = decodeURIComponent(path.slice(1));
    if (request.method === 'PUT') {
      const chunks = [];
      for await (const chunk of request) chunks.push(chunk);
      const body = JSON.parse(Buffer.concat(chunks));
      const [version] = Object.keys(body.versions);
      if (packages.get(name)?.versions[version]) return json(403, { error: `${name}@${version} exists` });
      const [attachment] = Object.values(body._attachments);
      put(body.versions[version], Buffer.from(attachment.data, 'base64'), Object.keys(body['dist-tags'])[0]);
      return json(201, { ok: true });
    }
    const own = packages.get(name);
    if (own && !upstream) return json(200, own);
    if (!upstream || request.method === 'POST' || without.includes(name)) return json(404, { error: 'Not found' });
    const answered = await fetch(upstream + request.url, { headers: { accept: request.headers.accept ?? '*/*' } });
    if (own) {
      const there = answered.ok ? await answered.json() : {};
      return json(200, {
        ...own,
        'dist-tags': { ...there['dist-tags'], ...own['dist-tags'] },
        versions: { ...there.versions, ...own.versions },
      });
    }
    response.writeHead(answered.status, { 'content-type': answered.headers.get('content-type') ?? 'application/json' });
    response.end(Buffer.from(await answered.arrayBuffer()));
  }

  const server = createServer((request, response) => {
    answer(request, response).catch(error => response.writeHead(502).end(error.message));
  });
  await new Promise(done => server.listen(0, '127.0.0.1', done));
  const { port } = server.address();
  const registry = {
    url: `http://127.0.0.1:${port}`,
    packages,
    /** What npm run with these variables reads and publishes to. */
    env: { npm_config_registry: `http://127.0.0.1:${port}/`, [`npm_config_//127.0.0.1:${port}/:_authToken`]: 'test' },
    add(archive, tag = 'latest') {
      const manifest = execFileSync('tar', ['-xOzf', basename(archive), 'package/package.json'], { cwd: dirname(archive) });
      put(JSON.parse(manifest), readFileSync(archive), tag);
    },
    close() {
      server.closeAllConnections();
      return new Promise(done => server.close(done));
    },
  };
  return registry;
}
