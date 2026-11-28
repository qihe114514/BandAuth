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

type Glyph = { char: string; advance: number; width: number; height: number; left: number; bottom: number; alpha: Uint8Array };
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

// Read the Unicode cmap in an OpenType font so browser fallback glyphs never enter the export.
function unicodeGlyphs(buffer: ArrayBuffer) {
  const font = new DataView(buffer);
  const u16 = (index: number) => font.getUint16(index);
  const u32 = (index: number) => font.getUint32(index);
  const directory = Array.from({ length: u16(4) }, (_, index) => 12 + 16 * index);
  const record = directory.find((index) => u32(index) === 0x636d6170);
  if (record === undefined) throw new Error('字体缺少 Unicode 字符映射。');
  const cmap = u32(record + 8);
  const tables = Array.from({ length: u16(cmap + 2) }, (_, index) => cmap + 4 + index * 8)
    .filter((index) => u16(index) === 0 || (u16(index) === 3 && [1, 10].includes(u16(index + 2))))
    .map((index) => cmap + u32(index + 4)).filter((index) => [4, 12].includes(u16(index)));
  if (!tables.length) throw new Error('字体缺少可用的 Unicode 字符映射。');
  return (code: number) => tables.some((table) => {
    if (u16(table) === 12) {
      const count = u32(table + 12);
      for (let low = 0, high = count; low < high;) {
        const mid = Math.floor((low + high) / 2);
        const index = table + 16 + mid * 12;
        const start = u32(index), end = u32(index + 4);
        if (code < start) high = mid;
        else if (code > end) low = mid + 1;
        else return u32(index + 8) + code - start !== 0;
      }
      return false;
    }
    const count = u16(table + 6) / 2;
    const endCodes = table + 14;
    const startCodes = endCodes + count * 2 + 2;
    for (let i = 0; i < count; i++) {
      if (code > u16(endCodes + i * 2)) continue;
      const start = u16(startCodes + i * 2);
      if (code < start) return false;
      const delta = u16(startCodes + count * 2 + i * 2);
      const offsetField = startCodes + count * 4 + i * 2;
      const offset = u16(offsetField);
      if (!offset) return ((code + delta) & 65535) !== 0;
      const glyph = u16(offsetField + offset + (code - start) * 2);
      return glyph !== 0 && ((glyph + delta) & 65535) !== 0;
    }
    return false;
  });
}

export async function rasterFont(buffer: ArrayBuffer, px: number, repertoire: Repertoire): Promise<BitmapFont> {
  if (!Number.isInteger(px) || px < 6 || px > 96) throw new Error('字号须为 6–96 px 的整数。');
  const chars = Array.from(repertoires[repertoire]);
  try {
    const glyphExists = unicodeGlyphs(buffer);
    const missing = chars.filter((char) => !glyphExists(char.codePointAt(0)!));
    if (missing.length) throw new Error('字体缺少字符 ' + missing.map((char) =>
      /\s/u.test(char) ? 'U+' + char.codePointAt(0)!.toString(16).toUpperCase().padStart(4, '0') : char).join('、'));
  } catch (error) {
    if (error instanceof RangeError) throw new Error('OpenType 字体的字符映射无效。');
    throw error;
  }
  const face = new FontFace('DevBoxA8' + crypto.randomUUID().replaceAll('-', ''), buffer);
  await face.load();
  document.fonts.add(face);
  try {
    const canvas = document.createElement('canvas');
    canvas.width = canvas.height = 512;
    const context = canvas.getContext('2d', { willReadFrequently: true })!;
    context.font = px + 'px ' + face.family;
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
  } finally {
    document.fonts.delete(face);
  }
}
