const metricSize = 7;
export const repertoires = {
  latin: Array.from({ length: 95 }, (_, index) => String.fromCharCode(32 + index)).join('') + '\u00a0°·–−',
  digits: '0123456789:',
  clock: '-0123456789:',
  title: " 'TUeimps",
};
export type Repertoire = keyof typeof repertoires;
export const repertoireLabels: Record<Repertoire, string> = {
  latin: 'Aeris 拉丁字符', digits: '数字与冒号', clock: '时钟', title: '结束标题',
};

export type Glyph = { char: string; advance: number; width: number; height: number; left: number; bottom: number; alpha: Uint8Array };
export type BitmapFont = { lineHeight: number; baseline: number; glyphs: Glyph[] };

export function decodeFont(bytes: Uint8Array, repertoire: Repertoire): BitmapFont {
  const table = repertoires[repertoire];
  const start = 2 + table.length * metricSize;
  const [lineHeight, baseline] = bytes;
  const invalid = () => new Error('字形数据与所选字符集不符。');
  if (bytes.length < start || !lineHeight || baseline >= lineHeight) throw invalid();
  const view = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
  let offset = 0;
  const glyphs = Array.from(table, (char, index) => {
    const i = 2 + index * metricSize;
    const [advance, width, height] = bytes.subarray(i + 2, i + 5);
    const end = offset + width * height;
    if (view.getUint16(i, true) !== offset || start + end > bytes.length) throw invalid();
    const alpha = bytes.subarray(start + offset, start + end);
    offset = end;
    return { char, advance, width, height, left: view.getInt8(i + 5), bottom: view.getInt8(i + 6), alpha };
  });
  if (start + offset !== bytes.length) throw invalid();
  return { lineHeight, baseline, glyphs };
}

export function fontRepertoire(name: string, bytes: Uint8Array): Repertoire {
  const guessed = /(?:digits|number)-/.test(name) ? 'digits' : /clock-/.test(name) ? 'clock'
    : /rounded-/.test(name) ? 'title' : 'latin';
  for (const option of new Set<Repertoire>([guessed, 'latin', 'digits', 'clock', 'title'])) {
    try {
      decodeFont(bytes, option);
      return option;
    } catch { /* A8 stores glyphs in table order without a character map. */ }
  }
  return guessed;
}

export function encodeFont({ lineHeight, baseline, glyphs }: BitmapFont) {
  const start = 2 + glyphs.length * metricSize;
  const bytes = new Uint8Array(start + glyphs.reduce((sum, glyph) => sum + glyph.alpha.length, 0));
  const view = new DataView(bytes.buffer);
  if (lineHeight < 1 || lineHeight > 255 || baseline < 0 || baseline >= lineHeight) throw new Error('字形行高超出 A8 格式限制。');
  bytes.set([lineHeight, baseline]);
  let offset = 0;
  for (const [index, { advance, width, height, left, bottom, alpha }] of glyphs.entries()) {
    if (offset > 65535 || [advance, width, height].some((value) => value < 0 || value > 255)
      || [left, bottom].some((value) => value < -128 || value > 127)) {
      throw new Error('字形尺寸或位图偏移超出 A8 格式限制，请缩小字号。');
    }
    const i = 2 + index * metricSize;
    view.setUint16(i, offset, true);
    bytes.set([advance, width, height, left, bottom], i + 2);
    bytes.set(alpha, start + offset);
    offset += alpha.length;
  }
  return bytes;
}

export function codePointLabel(code: number) {
  return 'U+' + code.toString(16).toUpperCase().padStart(4, '0');
}

function readCoverage(table: DataView, coverage: Uint8Array) {
  const u16 = (offset: number) => table.getUint16(offset);
  const format = u16(0);
  if (format === 4) {
    const segments = u16(6) / 2;
    let previousEnd = -1;
    for (let i = 0; i < segments; i++) {
      const end = u16(14 + i * 2);
      const start = u16(16 + segments * 2 + i * 2);
      if (start <= previousEnd || end < start) throw new RangeError();
      previousEnd = end;
      // The terminal segment can use a sentinel offset instead of a glyph array entry.
      if (start === 0xffff) continue;
      const delta = u16(16 + segments * 4 + i * 2);
      const offsetField = 16 + segments * 6 + i * 2;
      const offset = u16(offsetField);
      for (let code = start; code <= end; code++) {
        const glyph = offset ? u16(offsetField + offset + (code - start) * 2) : code;
        if ((!offset || glyph) && ((glyph + delta) & 0xffff)) coverage[code] = 1;
      }
    }
  } else if (format === 12 || format === 13) {
    const count = table.getUint32(12);
    let previousEnd = -1;
    for (let i = 0; i < count; i++) {
      const offset = 16 + i * 12;
      const start = table.getUint32(offset);
      const end = table.getUint32(offset + 4);
      const glyph = table.getUint32(offset + 8);
      if (start <= previousEnd || end < start || end >= coverage.length) throw new RangeError();
      previousEnd = end;
      if (format === 12 || glyph) coverage.fill(1, start + Number(!glyph), end + 1);
    }
  } else if (format === 0) {
    for (let code = 0; code < 256; code++) {
      if (table.getUint8(6 + code)) coverage[code] = 1;
    }
  } else {
    const start = format === 6 ? u16(6) : table.getUint32(12);
    const count = format === 6 ? u16(8) : table.getUint32(16);
    if (start + count > coverage.length) throw new RangeError();
    for (let i = 0; i < count; i++) {
      if (u16((format === 6 ? 10 : 20) + i * 2)) coverage[start + i] = 1;
    }
  }
}

export function fontCodePoints(buffer: ArrayBuffer) {
  try {
    const font = new DataView(buffer);
    const directory = Array.from({ length: font.getUint16(4) }, (_, index) => 12 + 16 * index);
    const record = directory.find((index) => font.getUint32(index) === 0x636d6170);
    if (record === undefined) throw new Error('字体缺少 Unicode 字符映射。');
    const cmap = new DataView(buffer, font.getUint32(record + 8), font.getUint32(record + 12));
    const coverage = new Uint8Array(0x110000);
    const seen = new Set<number>();
    for (let i = 0; i < cmap.getUint16(2); i++) {
      const record = 4 + i * 8;
      const platform = cmap.getUint16(record);
      const encoding = cmap.getUint16(record + 2);
      if (platform !== 0 && !(platform === 3 && (encoding === 1 || encoding === 10))) continue;
      const offset = cmap.getUint32(record + 4);
      if (seen.has(offset)) continue;
      const format = cmap.getUint16(offset);
      if (![0, 4, 6, 10, 12, 13].includes(format)) continue;
      const length = format < 8 ? cmap.getUint16(offset + 2) : cmap.getUint32(offset + 4);
      if (offset + length > cmap.byteLength) throw new RangeError();
      readCoverage(new DataView(buffer, cmap.byteOffset + offset, length), coverage);
      seen.add(offset);
    }
    if (!seen.size) throw new Error('字体缺少可用的 Unicode 字符映射。');
    const codes = new Set<number>();
    for (let code = 0; code < coverage.length; code++) {
      if (coverage[code] && (code < 0xd800 || code > 0xdfff)) codes.add(code);
    }
    return codes;
  } catch (error) {
    if (error instanceof RangeError) throw new Error('OpenType 字体的字符映射无效。');
    throw error;
  }
}

export function rasterFont(family: string, coverage: ReadonlySet<number>, px: number, repertoire: Repertoire): BitmapFont {
  if (!Number.isInteger(px) || px < 6 || px > 96) throw new Error('字号须为 6–96 px 的整数。');
  const chars = Array.from(repertoires[repertoire]);
  const missing = chars.filter((char) => !coverage.has(char.codePointAt(0)!));
  if (missing.length) throw new Error('字体缺少字符 ' + missing.map((char) =>
    /\s/u.test(char) ? codePointLabel(char.codePointAt(0)!) : char).join('、'));
  const canvas = document.createElement('canvas');
  canvas.width = canvas.height = 512;
  const context = canvas.getContext('2d', { willReadFrequently: true })!;
  context.font = px + 'px ' + family;
  let ascent = 0, baseline = 0;
  const glyphs = chars.map((char) => {
    const bounds = context.measureText(char);
    const left = -Math.ceil(bounds.actualBoundingBoxLeft);
    const top = -Math.ceil(bounds.actualBoundingBoxAscent);
    const right = Math.ceil(bounds.actualBoundingBoxRight);
    const bottom = Math.ceil(bounds.actualBoundingBoxDescent);
    const advance = Math.round(bounds.width);
    const width = Math.max(0, right - left), height = Math.max(0, bottom - top);
    if (!width || !height) return { char, advance, width: 0, height: 0, left: 0, bottom: 0, alpha: new Uint8Array() };
    if (width > 255 || height > 255) throw new Error('字形尺寸超出 A8 格式限制。');
    context.clearRect(0, 0, width, height);
    context.fillText(char, -left, -top);
    const rgba = context.getImageData(0, 0, width, height).data;
    const alpha = new Uint8Array(width * height);
    for (let index = 0; index < alpha.length; index++) alpha[index] = rgba[index * 4 + 3];
    ascent = Math.max(ascent, -top);
    baseline = Math.max(baseline, bottom);
    return { char, advance, width, height, left, bottom: -bottom, alpha };
  });
  return { lineHeight: ascent + baseline + 1, baseline, glyphs };
}
