// After `vite build`: adds the licences of what Vite does not list, and puts a `.gz` beside every
// file, which is all that `pocketop web` serves.
import { appendFileSync, readdirSync, readFileSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { gzipSync } from 'node:zlib';

const here = import.meta.dirname;
const read = (path: string) => readFileSync(join(here, path), 'utf8');
/** The comment at the start of a file, which names where its data is from and under which licence. */
const notes = (path: string) =>
  /^(?:\/\/.*\n)+/.exec(read(path))![0].replace(/^\/\/ ?/gm, '').trim();

appendFileSync(
  join(here, 'dist/licenses.txt'),
  [
    '\n# Pocketop\n\nGPL-3.0-only. Source code: https://github.com/pixelactstudio/pocketop',
    `# Geist font\n\n${read('node_modules/@fontsource-variable/geist/LICENSE').trim()}`,
    `# Icons\n\n${notes('../../packages/client/src/icons.ts')}`,
    `# Logos\n\n${notes('../../packages/client/src/logos.ts')}`,
    '',
  ].join('\n\n'),
);

let total = 0;
for (const entry of readdirSync(join(here, 'dist'), { recursive: true, withFileTypes: true })) {
  if (!entry.isFile()) continue;
  const path = join(entry.parentPath, entry.name);
  // Node writes no time into the header, so the same input gives the same bytes.
  const packed = gzipSync(readFileSync(path), { level: 9 });
  writeFileSync(`${path}.gz`, packed);
  total += packed.length;
}
console.log(`dist: ${(total / 1024).toFixed(1)} kB gzipped, all files together`);
