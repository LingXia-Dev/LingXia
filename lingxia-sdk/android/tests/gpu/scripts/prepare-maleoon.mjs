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
const header = '[patch.crates-io]\n';
if (process.argv[3] === '--remove') {
  if (original.includes(patch)) writeFileSync(manifest, original.replace(patch, ''));
  process.exit(0);
}
if (!original.includes(header) || /^naga\s*=/m.test(original.replace(patch, ''))) {
  throw Error('Expected a native host with [patch.crates-io] and no existing Naga override');
}
const cargo = process.env.CARGO_HOME || join(homedir(), '.cargo');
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
  if (!original.includes(patch)) writeFileSync(manifest, original.replace(header, header + patch));
} finally {
  rmSync(tmp, { recursive: true, force: true });
}
