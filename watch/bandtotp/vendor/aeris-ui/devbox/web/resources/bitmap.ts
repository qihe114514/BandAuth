const headerSize = 12;
const blockSize = 8192;
const maxPackedSize = (1 << 21) - 1;
export const maxPixels = 8 * 1024 * 1024;

export type Pixels = { width: number; height: number; data: Uint8ClampedArray };

export function validBitmapSize(width: number, height: number) {
  return Number.isInteger(width) && Number.isInteger(height) && width > 0 && height > 0
    && width <= 0x3fff && height <= 0xffff && width * height <= maxPixels;
}

export function encodeBitmap({ width, height, data }: Pixels) {
  if (!validBitmapSize(width, height) || data.length !== width * height * 4) throw new Error('位图尺寸无效。');
  const bytes = new Uint8Array(headerSize + data.length);
  const header = new DataView(bytes.buffer);
  bytes.set([0x19, 0x10]);
  header.setUint16(4, width, true);
  header.setUint16(6, height, true);
  header.setUint16(8, width * 4, true);
  for (let index = 0; index < data.length; index += 4) {
    bytes[headerSize + index] = data[index + 2];
    bytes[headerSize + index + 1] = data[index + 1];
    bytes[headerSize + index + 2] = data[index];
    bytes[headerSize + index + 3] = data[index + 3];
  }
  return bytes;
}

function bitmapSize(bytes: Uint8Array) {
  if (bytes.length < headerSize || bytes[0] !== 0x19 || bytes[1] !== 0x10 || bytes[2] || bytes[3]) {
    throw new Error('需要无标记的 LVGL v9 ARGB8888 位图。');
  }
  const header = new DataView(bytes.buffer, bytes.byteOffset);
  const width = header.getUint16(4, true), height = header.getUint16(6, true), stride = header.getUint16(8, true);
  if (!validBitmapSize(width, height) || stride !== width * 4 || bytes.length !== headerSize + stride * height) {
    throw new Error('LVGL 位图尺寸与文件长度不符。');
  }
  return { width, height, stride };
}

export function decodeBitmap(bytes: Uint8Array): Pixels {
  const { width, height } = bitmapSize(bytes);
  const data = new Uint8ClampedArray(width * height * 4);
  for (let index = 0; index < data.length; index += 4) {
    data[index] = bytes[headerSize + index + 2];
    data[index + 1] = bytes[headerSize + index + 1];
    data[index + 2] = bytes[headerSize + index];
    data[index + 3] = bytes[headerSize + index + 3];
  }
  return { width, height, data };
}

function unpackBlock(input: Uint8Array, output: Uint8Array) {
  let cursor = 0, position = 0;
  const invalid = () => new Error('Aeris LZ4 数据损坏。');
  function byte() {
    if (cursor >= input.length) throw invalid();
    const value = input[cursor++];
    if (value !== 0xff) return value;
    const escaped = input[cursor++];
    if (escaped === 1) return 0x0c;
    if (escaped === 2) return 0x1c;
    if (escaped === 3) return 0xff;
    throw invalid();
  }
  function length(prefix: number) {
    if (prefix < 15) return prefix;
    let count = prefix, next: number;
    do {
      next = byte();
      count += next;
    } while (next === 255);
    return count;
  }
  while (cursor < input.length) {
    const token = byte();
    const literalEnd = position + length(token >> 4);
    if (literalEnd > output.length) throw invalid();
    while (position < literalEnd) output[position++] = byte();
    if (cursor === input.length && position === output.length) return;
    const offset = byte() | (byte() << 8);
    const end = position + 4 + length(token & 15);
    if (!offset || offset > position || end > output.length) throw invalid();
    while (position < end) {
      output[position] = output[position - offset];
      position++;
    }
  }
  throw invalid();
}

export function unpackBitmap(bytes: Uint8Array) {
  let cursor = 0;
  function integer(length: number) {
    let result = 0;
    for (let index = 0; index < length; index++) {
      const value = bytes[cursor++];
      if (!(value & 0x80)) throw new Error('Aeris LZ4 文件头无效。');
      result |= (value & 127) << (index * 7);
    }
    return result;
  }
  const size = integer(3), stride = integer(2);
  if (size <= headerSize || !stride || stride % 4) throw new Error('Aeris LZ4 位图尺寸无效。');
  const result = new Uint8Array(size);
  for (let begin = 0; begin < size; begin += blockSize) {
    const length = integer(2);
    const mode = bytes[cursor++];
    const chunk = result.subarray(begin, begin + blockSize);
    if (!length || mode > 2 || mode === undefined || cursor + length > bytes.length) throw new Error('Aeris LZ4 分块无效。');
    unpackBlock(bytes.subarray(cursor, cursor + length), chunk);
    const shift = mode === 0 ? chunk.length : mode === 1 ? 4 : stride;
    for (let index = shift; index < chunk.length; index++) chunk[index] += chunk[index - shift];
    cursor += length;
  }
  if (cursor !== bytes.length || bitmapSize(result).stride !== stride) throw new Error('Aeris LZ4 文件长度或行跨度无效。');
  return result;
}

function packBlock(input: Uint8Array, table: Int32Array) {
  const bytes: number[] = [];
  const view = new DataView(input.buffer, input.byteOffset, input.byteLength);
  let anchor = 0, cursor = 0;
  function byte(value: number) {
    if (value === 0x0c) bytes.push(0xff, 1);
    else if (value === 0x1c) bytes.push(0xff, 2);
    else if (value === 0xff) bytes.push(0xff, 3);
    else bytes.push(value);
  }
  function length(value: number) {
    if (value < 15) return;
    let rest = value - 15;
    while (rest >= 255) { byte(255); rest -= 255; }
    byte(rest);
  }
  function literals(end: number) {
    length(end - anchor);
    while (anchor < end) byte(input[anchor++]);
  }
  table.fill(-1);
  // LZ4 leaves the final five bytes as literals and starts the last match at least 12 bytes from the end.
  while (cursor <= input.length - 12) {
    const word = view.getUint32(cursor, true);
    const hash = Math.imul(word, 2654435761) >>> 19;
    const previous = table[hash];
    table[hash] = cursor;
    if (previous < 0 || view.getUint32(previous, true) !== word) {
      cursor++;
      continue;
    }
    let match = 4;
    while (cursor + match < input.length - 5 && input[cursor + match] === input[previous + match]) match++;
    byte((Math.min(cursor - anchor, 15) << 4) | Math.min(match - 4, 15));
    literals(cursor);
    const offset = cursor - previous;
    byte(offset & 255);
    byte(offset >> 8);
    length(match - 4);
    cursor += match;
    anchor = cursor;
  }
  byte(Math.min(input.length - anchor, 15) << 4);
  literals(input.length);
  return bytes;
}

export function packBitmap(bytes: Uint8Array) {
  const { stride } = bitmapSize(bytes);
  if (bytes.length > maxPackedSize || stride >= (1 << 14)) throw new Error('Aeris LZ4 的解包尺寸上限为 2 MiB，行跨度须小于 16 KiB。');
  const packed: number[] = [];
  function integer(value: number, length: number) {
    for (let index = 0; index < length; index++) packed.push(0x80 | ((value >> (index * 7)) & 127));
  }
  integer(bytes.length, 3);
  integer(stride, 2);
  const table = new Int32Array(8192);
  for (let index = 0; index < bytes.length; index += blockSize) {
    const block = bytes.subarray(index, index + blockSize);
    let best = packBlock(block, table), mode = 0;
    for (const [candidateMode, shift] of [[1, 4], [2, stride]]) {
      if (shift >= block.length) continue;
      const residual = block.slice();
      for (let position = shift; position < block.length; position++) residual[position] -= block[position - shift];
      const candidate = packBlock(residual, table);
      if (candidate.length < best.length) { best = candidate; mode = candidateMode; }
    }
    if (best.length >= (1 << 14)) throw new Error('Aeris LZ4 压缩分块超过 16 KiB。');
    integer(best.length, 2);
    packed.push(mode, ...best);
  }
  return Uint8Array.from(packed);
}
