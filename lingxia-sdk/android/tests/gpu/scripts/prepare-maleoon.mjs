// Local Android host builds until the pinned Naga release folds constant level zero
// and flattens wrapped storage-buffer access chains.
// Keep the Cargo registry immutable and verify the same archive as Cargo.lock.
import { execFileSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import { existsSync, mkdirSync, mkdtempSync, readFileSync, readdirSync, renameSync, rmSync, writeFileSync } from 'node:fs';
import { homedir } from 'node:os';
import { join, resolve } from 'node:path';

const host = resolve(process.argv[2] ?? '.');
const manifest = join(host, 'native/Cargo.toml');
const original = readFileSync(manifest, 'utf8');
const patch = 'naga = { path = "../.lingxia/maleoon/naga-31.0.1" } # Maleoon device test\n';
const rev = '34fd648add937b0fe0ad2c4b3db7710f13729704';
const stockHal = `wgpu-hal = { git = "https://github.com/LingXia-Dev/wgpu", rev = "${rev}" }`;
const localHal = 'wgpu-hal = { path = "../.lingxia/maleoon/wgpu/wgpu-hal" } # Maleoon device test';
const header = '[patch.crates-io]\n';
if (process.argv[3] === '--remove') {
  if (original.includes(patch)) writeFileSync(manifest, original.replace(patch, '').replace(localHal, stockHal));
  process.exit(0);
}
if (!original.includes(header) || /^naga\s*=/m.test(original.replace(patch, ''))) {
  throw Error('Expected a native host with [patch.crates-io] and no existing Naga override');
}
if (!original.includes(stockHal) && !original.includes(localHal)) throw Error('Unexpected wgpu-hal revision');
const cargo = process.env.CARGO_HOME || join(homedir(), '.cargo');
const checkouts = join(cargo, 'git/checkouts');
const fork = readdirSync(checkouts).filter(dir => dir.startsWith('wgpu-'))
  .map(dir => join(checkouts, dir, rev.slice(0, 7))).find(existsSync);
if (!fork) throw Error('Fetch the pinned wgpu fork first with cargo fetch');
const cache = join(cargo, 'registry/cache');
const archive = readdirSync(cache).map(dir => join(cache, dir, 'naga-31.0.1.crate')).find(existsSync);
if (!archive) throw Error('Fetch the native host dependencies first with cargo fetch');
const digest = createHash('sha256').update(readFileSync(archive)).digest('hex');
if (digest !== '17ba9a16a6cd50901d4f029de1ad351bd014bcc23d883c66f1911b0f27b7f508') {
  throw Error('Unexpected Naga archive checksum');
}
const dir = join(host, '.lingxia/maleoon');
mkdirSync(dir, { recursive: true });
const tmp = mkdtempSync(join(dir, 'prepare-'));
try {
  execFileSync('tar', ['-xzf', archive, '-C', tmp]);
  const crate = 'naga-31.0.1';
  const patchNaga = (file, anchor, replacement) => {
    const source = readFileSync(join(tmp, crate, file), 'utf8');
    if (source.split('\n').filter(line => line === anchor).length !== 1) throw Error('Naga code changed');
    const patched = source.replace(anchor, replacement);
    writeFileSync(join(tmp, crate, file), patched);
    return [file, patched];
  };
  const level = '                // Find the number of mipmap levels in this image.';
  const nagaFiles = [patchNaga('src/back/spv/image.rs', level, `                // Every image view exposes level zero. Avoid a redundant OpImageQueryLevels
                // that crashes the Maleoon 910 driver while compiling the pipeline.
                if level_id == self.writer.get_constant_scalar(crate::Literal::I32(0))
                    || level_id == self.writer.get_constant_scalar(crate::Literal::U32(0))
                {
                    return Ok(level_id);
                }
${level}`), patchNaga('src/back/spv/block.rs', '                    break gv.access_id;', `                    // Index a wrapped global from its OpVariable: Maleoon 910 crashes when
                    // OpAtomic* receives an OpAccessChain based on another OpAccessChain.
                    if gv.access_id != gv.var_id && !self.temp_list.is_empty() {
                        let var_id = gv.var_id;
                        let zero = self.get_index_constant(0);
                        self.temp_list.push(zero);
                        break var_id;
                    }
                    break gv.access_id;`)];
  if (!existsSync(join(dir, crate))) renameSync(join(tmp, crate), join(dir, crate));
  else if (nagaFiles.some(([file, patched]) => readFileSync(join(dir, crate, file), 'utf8') !== patched)) {
    throw Error('Existing local Naga differs');
  }
  const hal = join(dir, 'wgpu');
  const device = 'wgpu-hal/src/vulkan/device.rs';
  const chain = '        let vk_info = vk_info.push_next(&mut binding_flag_info);';
  const deviceSource = execFileSync('git', ['-C', fork, 'show', `${rev}:${device}`], { encoding: 'utf8' });
  if (deviceSource.split(chain).length !== 2) throw Error('Vulkan layout code changed');
  const fixed = deviceSource.replace(chain, `        // Maleoon 910 can crash when a layout chains an empty binding flags structure.
        let vk_info = if binding_flags.iter().all(|flags| flags.is_empty()) {
            vk_info
        } else {
            vk_info.push_next(&mut binding_flag_info)
        };`);
  if (!existsSync(hal)) {
    const copy = join(tmp, 'wgpu');
    mkdirSync(copy);
    const tar = join(tmp, 'wgpu.tar');
    execFileSync('git', ['-C', fork, 'archive', '-o', tar, rev]);
    execFileSync('tar', ['-xf', tar, '-C', copy]);
    // Resolve inherited package fields against wgpu's workspace inside the host checkout.
    const toml = join(copy, 'wgpu-hal/Cargo.toml');
    writeFileSync(toml, readFileSync(toml, 'utf8').replace('[package]', '[package]\nworkspace = ".."'));
    writeFileSync(join(copy, device), fixed);
    renameSync(copy, hal);
  } else if (readFileSync(join(hal, device), 'utf8') !== fixed) throw Error('Existing local wgpu-hal differs');
  const next = original.includes(patch) ? original : original.replace(header, header + patch);
  writeFileSync(manifest, next.replace(stockHal, localHal));
} finally {
  rmSync(tmp, { recursive: true, force: true });
}
