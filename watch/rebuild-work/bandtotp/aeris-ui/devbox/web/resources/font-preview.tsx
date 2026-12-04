import { Input, Label, TextField } from '@heroui/react';
import { useEffect, useRef, useState } from 'react';
import { Message, useResult } from './controls';
import { fileFormat, maxFileSize } from './files';
import { decodeFont, fontCodePoints, fontRepertoire, type BitmapFont, type Glyph } from './font';

export const defaultFontSample = 'Aeris UI  09:45';

export function isVisibleCharacter(char: string) {
  return !/[\s\p{Cc}\p{Cf}]/u.test(char);
}

export async function readFontBuffer(blob: Blob) {
  if (blob.size > maxFileSize) throw new Error('文件超过 16 MiB。');
  return blob.arrayBuffer();
}

export function useFontFace(buffer: ArrayBuffer | undefined) {
  const [result, setResult] = useState<{ buffer: ArrayBuffer; family?: string; error?: string }>();
  useEffect(() => {
    if (!buffer) return;
    let active = true;
    let face: FontFace | undefined;
    void (async () => {
      try {
        face = new FontFace('DevBoxFont' + crypto.randomUUID().replaceAll('-', ''), buffer);
        await face.load();
        if (!active) return;
        document.fonts.add(face);
        setResult({ buffer, family: face.family });
      } catch {
        if (active) setResult({ buffer, error: '无法预览此字体。' });
      }
    })();
    return () => {
      active = false;
      if (face) document.fonts.delete(face);
    };
  }, [buffer]);
  return result?.buffer === buffer ? result : undefined;
}

function pickSample(coverage: ReadonlySet<number>, samples: string[], limit: number) {
  for (const sample of samples) {
    if (Array.from(sample).every((char) => coverage.has(char.codePointAt(0)!))) return sample;
  }
  let sample = '';
  let count = 0;
  for (const code of coverage) {
    const char = String.fromCodePoint(code);
    if (!isVisibleCharacter(char)) continue;
    sample += char;
    if (++count === limit) break;
  }
  return sample;
}

export function useFontAsset(blob: Blob | undefined, name: string) {
  const format = fileFormat(name);
  const result = useResult(async () => {
    if (!blob) return;
    const buffer = await readFontBuffer(blob);
    if (format === 'font') {
      const bytes = new Uint8Array(buffer);
      const repertoire = fontRepertoire(name, bytes);
      const bitmap = decodeFont(bytes, repertoire);
      const coverage = new Set(bitmap.glyphs.filter(({ char, width, height }) => char === ' ' || (width && height))
        .map(({ char }) => char.codePointAt(0)!));
      return { bitmap, repertoire, coverage };
    }
    // FontFace can preview compressed web fonts and fonts with other character maps.
    let coverage: Set<number> | undefined;
    if (format === 'ttf' || format === 'otf') {
      try { coverage = fontCodePoints(buffer); } catch { /* Let the browser validate the font. */ }
    }
    return { buffer, coverage };
  }, [blob, name, format]);
  const face = useFontFace(result.value?.buffer);
  const { bitmap, repertoire, coverage } = result.value ?? {};
  const thumbnail = coverage ? pickSample(coverage, ['Aa', '09', '字形', 'あア', '한글', 'Αα', 'Аа'], 2) : 'Aa';
  const sample = coverage ? pickSample(coverage, [defaultFontSample, "Time's Up", '09:45', '字形预览'], 12) : defaultFontSample;
  return {
    bitmap, repertoire, family: face?.family, thumbnail, sample,
    error: result.error ?? face?.error,
    pending: !!blob && (result.pending || (!!result.value?.buffer && !face)),
  };
}

function paintGlyph(context: CanvasRenderingContext2D, glyph: Glyph) {
  const pixels = context.createImageData(glyph.width, glyph.height);
  for (let i = 0; i < glyph.alpha.length; i++) {
    const offset = i * 4;
    pixels.data[offset] = pixels.data[offset + 1] = pixels.data[offset + 2] = 255;
    pixels.data[offset + 3] = glyph.alpha[i];
  }
  context.putImageData(pixels, 0, 0);
}

export function BitmapGlyph({ glyph, scale }: { glyph: Glyph; scale: number }) {
  const canvas = useRef<HTMLCanvasElement>(null);
  const { width, height } = glyph;
  useEffect(() => {
    const context = canvas.current?.getContext('2d');
    if (context) paintGlyph(context, glyph);
  }, [glyph]);
  return width && height ? <canvas ref={canvas} className="debug-font-bitmap" width={width} height={height}
    style={{ width: width * scale, height: height * scale }} aria-hidden="true" /> : null;
}

export function BitmapSample({ data, text, decorative }: { data: BitmapFont; text: string; decorative?: boolean }) {
  const canvas = useRef<HTMLCanvasElement>(null);
  useEffect(() => {
    const element = canvas.current;
    if (!element) return;
    const byChar = new Map(data.glyphs.map((glyph) => [glyph.char, glyph]));
    const positioned: { glyph: Glyph; x: number; y: number }[] = [];
    let advance = 0, left = 0, top = 0, right = 0, bottom = data.lineHeight;
    for (const char of text) {
      const glyph = byChar.get(char);
      if (glyph?.width && glyph.height) {
        const x = advance + glyph.left;
        const y = data.lineHeight - data.baseline - glyph.bottom - glyph.height;
        positioned.push({ glyph, x, y });
        left = Math.min(left, x);
        top = Math.min(top, y);
        right = Math.max(right, x + glyph.width);
        bottom = Math.max(bottom, y + glyph.height);
      }
      advance += glyph?.advance ?? 8;
    }
    element.width = Math.max(1, advance, right) - left;
    element.height = bottom - top;
    const context = element.getContext('2d')!;
    const tile = document.createElement('canvas');
    for (const { glyph, x, y } of positioned) {
      tile.width = glyph.width;
      tile.height = glyph.height;
      paintGlyph(tile.getContext('2d')!, glyph);
      context.drawImage(tile, x - left, y - top);
    }
  }, [data, text]);
  return <canvas ref={canvas} className="debug-font-bitmap" aria-hidden={decorative || undefined}
    role={decorative ? undefined : 'img'} aria-label={decorative ? undefined : '字形样张 ' + text} />;
}

export function FontSpecimen({ font }: { font: ReturnType<typeof useFontAsset> }) {
  const [text, setText] = useState<string>();
  if (font.error) return <Message error>{font.error}</Message>;
  if (font.pending) return <Message>正在读取字体…</Message>;
  if (!font.family && !font.bitmap) return null;
  const sample = text ?? font.sample;
  return <div className="debug-font-specimen">
    <TextField className="debug-resource-field" value={sample} onChange={setText}>
      <Label>样张文字</Label><Input maxLength={64} />
    </TextField>
    <div className="debug-resource-glyph-preview debug-font-specimen-art" style={{ fontFamily: font.family }}>
      {font.bitmap ? <BitmapSample data={font.bitmap} text={sample} /> : <span>{sample}</span>}
    </div>
  </div>;
}
