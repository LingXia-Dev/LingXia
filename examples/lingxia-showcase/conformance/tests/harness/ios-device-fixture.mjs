import { execFile, spawn } from 'node:child_process';
import { randomBytes } from 'node:crypto';
import { createServer } from 'node:http';
import { isIPv4 } from 'node:net';
import { copyFile, mkdir, mkdtemp, readFile, rm, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { createInterface } from 'node:readline';
import { parseArgs, promisify } from 'node:util';
import { pathToFileURL } from 'node:url';

const run = promisify(execFile);
const bundle = 'app.lingxia.example.showcaseinput.xctrunner';

// Only the Mac listens. The signed test runner receives a single command through
// its own data container and acknowledges it on xcodebuild's stdout.
export function inputServer(send, token = randomBytes(24).toString('hex')) {
  let busy = false;
  return createServer(async (req, res) => {
    if (req.method !== 'POST' || !req.url.startsWith('/' + token + '/')) return res.writeHead(404).end();
    if (busy) return res.writeHead(409).end();
    busy = true;
    try {
      let body = '';
      for await (const chunk of req) {
        body += chunk;
        if (body.length > 100) return res.writeHead(413).end();
      }
      const path = req.url.slice(token.length + 2);
      const command = path === 'rotate' ? JSON.parse(body)?.orientation : path;
      const allowed = path === 'rotate' ? ['landscape', 'portrait', 'restore'] : ['home', 'api', 'pull'];
      if (!allowed.includes(command)) return res.writeHead(400).end();
      await send(command);
      res.writeHead(204).end();
    } catch (error) {
      res.writeHead(error instanceof SyntaxError ? 400 : 500).end();
    } finally {
      busy = false;
    }
  });
}

async function start() {
  const { values: { team, device, host, phone } } = parseArgs({
    options: { team: { type: 'string' }, device: { type: 'string' }, host: { type: 'string' }, phone: { type: 'string' } },
  });
  if (!isIPv4(host) || host === '0.0.0.0' || !isIPv4(phone)) throw Error('Pass --host <Mac IPv4> --phone <iPhone IPv4>');
  if (!/^[A-Z0-9]{10}$/.test(team ?? '') || !/^[A-Fa-f0-9-]{20,40}$/.test(device ?? '')) {
    throw Error('Pass --team <Apple development team> --device <iPhone UDID>');
  }
  const cwd = await mkdtemp(join(tmpdir(), 'showcase-input-'));
  let child;
  try {
    const project = 'ShowcaseInput.xcodeproj';
    await mkdir(join(cwd, project));
    const template = await readFile(new URL('../../../../../lingxia-sdk/apple/dialog-operator/project.pbxproj.tmpl', import.meta.url), 'utf8');
    await writeFile(join(cwd, project, 'project.pbxproj'), template
      .replaceAll('LingXiaDialogOperator', 'ShowcaseInput').replaceAll('DialogOperator.swift', 'ShowcaseInput.swift')
      .replace('{{DEVELOPMENT_TEAM}}', team).replace('{{BUNDLE_ID}}', bundle.replace(/\.xctrunner$/, '')));
    await copyFile(new URL('ShowcaseInput.swift', import.meta.url), join(cwd, 'ShowcaseInput.swift'));
    await run('xcodebuild', ['-project', project, '-target', 'ShowcaseInput', '-configuration', 'Debug',
      '-sdk', 'iphoneos', '-allowProvisioningUpdates', 'SYMROOT=' + cwd + '/out', 'OBJROOT=' + cwd + '/obj', 'build'],
      { cwd, timeout: 240_000, maxBuffer: 16 * 1024 * 1024 });
    const products = join(cwd, 'out/Debug-iphoneos');
    await writeFile(join(products, 'input.xctestrun'), `<?xml version="1.0" encoding="UTF-8"?>
<plist version="1.0"><dict><key>ShowcaseInput</key><dict>
<key>BlueprintName</key><string>ShowcaseInput</string>
<key>ProductModuleName</key><string>ShowcaseInput</string>
<key>TestBundlePath</key><string>__TESTHOST__/PlugIns/ShowcaseInput.xctest</string>
<key>TestHostBundleIdentifier</key><string>${bundle}</string>
<key>TestHostPath</key><string>__TESTROOT__/ShowcaseInput-Runner.app</string>
<key>SystemAttachmentLifetime</key><string>deleteAlways</string>
<key>UserAttachmentLifetime</key><string>deleteAlways</string>
<key>IsUITestBundle</key><true/><key>UseUITargetAppProvidedByTests</key><true/>
</dict></dict></plist>`);
    child = spawn('xcodebuild', ['test-without-building', '-xctestrun', 'input.xctestrun',
      '-destination', 'platform=iOS,id=' + device, '-parallel-testing-enabled', 'NO'], { cwd: products });
    const token = randomBytes(24).toString('hex');
    let seq = 0;
    let pending;
    async function send(command) {
      const id = ++seq;
      const file = join(cwd, 'command.txt');
      await writeFile(file, id + ' ' + command + '\n');
      let timer;
      const ack = new Promise((resolve, reject) => {
        pending = { id, resolve, reject };
        timer = setTimeout(() => reject(Error('XCUITest did not acknowledge ' + command)), 45_000);
      });
      let done;
      try {
        [done] = await Promise.all([ack, run('xcrun', ['devicectl', 'device', 'copy', 'to', '--device', device,
          '--domain-type', 'appDataContainer', '--domain-identifier', bundle,
          '--source', file, '--destination', 'tmp/showcase-input.txt'], { timeout: 40_000 })]);
      } catch (error) {
        console.error(error.stderr || error.message);
        throw error;
      } finally {
        clearTimeout(timer);
        pending = undefined;
      }
      if (!done) throw Error('Expected a unique visible tab label');
    }
    let stopping = false;
    const server = inputServer(send, token);
    server.prependListener('connection', socket => {
      if (socket.remoteAddress !== phone) socket.destroy();
    });
    for (const stream of [child.stdout, child.stderr]) {
      createInterface({ input: stream }).on('line', line => {
        if (!stopping && line === 'SHOWCASE-TEST ready') {
          server.listen(0, host, () => console.log('http://' + host + ':' + server.address().port + '/' + token));
        } else if (pending && line === 'SHOWCASE-TEST ' + pending.id + ' done') pending.resolve(true);
        else if (pending && line === `SHOWCASE-TEST ${pending.id} missing`) pending.resolve(false);
        else if (/error:|failed/i.test(line)) console.error(line);
      });
    }
    const stop = async () => {
      if (stopping) return;
      stopping = true;
      if (!server.listening) return child.kill();
      // Drain any in-flight HTTP request before writing the last command.
      await new Promise(resolve => server.close(resolve));
      if (child.exitCode === null && !child.killed) {
        await send('end').catch(() => child.kill());
      }
    };
    process.once('SIGINT', stop);
    process.once('SIGTERM', stop);
    const code = await new Promise((resolve, reject) => child.once('error', reject).once('close', resolve));
    server.close();
    pending?.reject(Error('XCUITest stopped'));
    if (code) throw Error('XCUITest failed with status ' + code);
  } finally {
    child?.kill();
    await rm(cwd, { recursive: true, force: true });
  }
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) await start();
