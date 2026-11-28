import { readFileSync, writeFileSync } from 'node:fs';
import { packBitmap, unpackBitmap } from './vendor/aeris-ui/devbox/web/resources/bitmap.ts';

for (const path of process.argv.slice(2)) {
  const original = new Uint8Array(readFileSync(path));
  const packed = packBitmap(original);
  const decoded = unpackBitmap(packed);
  if (original.length !== decoded.length || !original.every((byte, index) => byte === decoded[index])) {
    throw new Error(`Bitmap round-trip failed: ${path}`);
  }
  writeFileSync(`${path}.lz4`, packed);
}
