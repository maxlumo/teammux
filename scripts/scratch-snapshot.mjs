// Board #253 (ruling 253-4 (3)): THE snapshot of a scratch repository, for the in-suite witness (test-git.test.ts)
// and the once-per-sha rig (test-git-rig.sh): every entry under `dir`, by lstat (a link is never followed), as one
// entry each: path, type, mode, and the bytes' sha256 for a file or the target for a link. So a file turned into a
// link, an added link, a changed mode and changed bytes are each a different snapshot. Serialised as JSON, one array
// (ruling 253-6 (b)): a newline in a name or a link target cannot look like a second entry. Names and link targets
// are read as BYTES and recorded hex-encoded (ruling 253-7 (2)): two targets that differ only in bytes that are not
// UTF-8 are two values, never one replacement character; the walk lstats and reads the raw byte paths it listed.
//   node scripts/scratch-snapshot.mjs <dir>   prints it
import { createHash } from 'node:crypto';
import { lstatSync, readdirSync, readFileSync, readlinkSync } from 'node:fs';
import { resolve } from 'node:path';
import { pathToFileURL } from 'node:url';

const SLASH = Buffer.from('/');

export function snapshot(dir) {
  const out = [];
  const walk = (d, rel) => {
    for (const name of readdirSync(d, { encoding: 'buffer' }).sort(Buffer.compare)) {
      const p = Buffer.concat([d, SLASH, name]);
      const at = rel ? Buffer.concat([rel, SLASH, name]) : name;
      const st = lstatSync(p);
      const mode = (st.mode & 0o7777).toString(8);
      const path = at.toString('hex');
      if (st.isSymbolicLink()) out.push({ path, type: 'link', mode, target: readlinkSync(p, { encoding: 'buffer' }).toString('hex') });
      else if (st.isDirectory()) { out.push({ path, type: 'dir', mode }); walk(p, at); }
      else if (st.isFile()) out.push({ path, type: 'file', mode, sha256: createHash('sha256').update(readFileSync(p)).digest('hex') });
      else out.push({ path, type: 'other', mode });
    }
  };
  walk(Buffer.from(dir), null);
  return out;
}

if (process.argv[1] && import.meta.url === pathToFileURL(resolve(process.argv[1])).href) {
  process.stdout.write(`${JSON.stringify(snapshot(process.argv[2]))}\n`);
}
