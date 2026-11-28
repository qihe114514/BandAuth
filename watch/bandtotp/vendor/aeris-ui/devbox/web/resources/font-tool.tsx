import { Input, Label, TextField } from '@heroui/react';
import { useEffect, useRef, useState } from 'react';
import { downloadBlob } from '../export';
import { Action, DetailRows, FilePicker, Message, ResourceNumber, ResourceSelect, useResult, type InputFile } from './controls';
import { decodeFont, encodeFont, fontRepertoire, rasterFont, repertoireLabels, type BitmapFont, type Repertoire } from './font';
import { fileFormat, formatBytes, maxFileSize } from './files';

export function FontSpecimen({ blob }: { blob: Blob }) {
  const [family, setFamily] = useState('');
  const [error, setError] = useState(false);
  const [text, setText] = useState('Aeris UI  09:45');
  useEffect(() => {
    let active = true;
    let loaded: FontFace | undefined;
    setFamily('');
    setError(false);
    void (async () => {
      try {
        if (blob.size > maxFileSize) throw new Error();
        const face = new FontFace('DevBoxFont' + crypto.randomUUID().replaceAll('-', ''), await blob.arrayBuffer());
        loaded = await face.load();
        if (!active) return;
        document.fonts.add(loaded);
        setFamily(loaded.family);
      } catch {
        if (active) setError(true);
      }
    })();
    return () => { active = false; if (loaded) document.fonts.delete(loaded); };
  }, [blob]);
  if (error) return <Message error>无法预览此字体。</Message>;
  if (!family) return <Message>正在读取字体…</Message>;
  return <TextField className="debug-resource-field" value={text} onChange={setText}>
    <Label>字体样张</Label><Input maxLength={64} style={{ fontFamily: family }} />
  </TextField>;
}

function GlyphSample({ data, text }: { data: BitmapFont; text: string }) {
  const canvas = useRef<HTMLCanvasElement>(null);
  useEffect(() => {
    const element = canvas.current;
    if (!element) return;
    const byChar = new Map(data.glyphs.map((glyph) => [glyph.char, glyph]));
    const glyphs = Array.from(text, (char) => byChar.get(char));
    const padding = 16;
    element.width = padding * 2 + glyphs.reduce((width, glyph) => width + (glyph?.advance ?? 8), 0);
    element.height = padding * 2 + data.lineHeight;
    const context = element.getContext('2d')!;
    let x = padding;
    for (const glyph of glyphs) {
      if (!glyph) { x += 8; continue; }
      if (glyph.width && glyph.height) {
        const rgba = context.createImageData(glyph.width, glyph.height);
        for (let index = 0; index < glyph.alpha.length; index++) rgba.data.set([255, 255, 255, glyph.alpha[index]], index * 4);
        const y = padding + data.lineHeight - data.baseline - glyph.bottom - glyph.height;
        const tile = document.createElement('canvas');
        tile.width = glyph.width;
        tile.height = glyph.height;
        tile.getContext('2d')!.putImageData(rgba, 0, 0);
        context.drawImage(tile, x + glyph.left, y);
      }
      x += glyph.advance;
    }
  }, [data, text]);
  return <div className="debug-resource-glyph-preview"><canvas ref={canvas} role="img" aria-label={'字形样张 ' + text} /></div>;
}

export function FontTool({ file, onFile }: { file?: InputFile; onFile: (file: InputFile) => void }) {
  const [choice, setChoice] = useState<{ file?: InputFile; repertoire: Repertoire }>();
  const [size, setSize] = useState(28);
  const [text, setText] = useState<string>();
  const [glyphIndex, setGlyphIndex] = useState(0);
  const [exportError, setExportError] = useState('');
  const existing = Boolean(file && fileFormat(file.name) === 'font');
  const source = useResult(async () => {
    if (file && file.blob.size > maxFileSize) throw new Error('文件超过 16 MiB。');
    return file?.blob.arrayBuffer();
  }, [file]);
  const buffer = source.value;
  const repertoire = choice && (!existing || choice.file === file) ? choice.repertoire
    : file && existing && buffer ? fontRepertoire(file.name, new Uint8Array(buffer)) : 'latin';
  const result = useResult(async () => buffer && (existing
    ? decodeFont(new Uint8Array(buffer), repertoire)
    : rasterFont(buffer, size, repertoire)), [buffer, existing, repertoire, size]);
  const glyph = result.value?.glyphs[glyphIndex] ?? result.value?.glyphs[0];
  const sample = text ?? (repertoire === 'title' ? "Time's Up" : repertoire === 'latin' ? 'Aeris UI  09:45' : '09:45');
  const unknown = result.value && Array.from(new Set(sample)).filter((char) => !result.value!.glyphs.some((item) => item.char === char));

  function save() {
    if (!file || !result.value) return;
    try {
      const bytes = encodeFont(result.value);
      downloadBlob(new Blob([bytes]), file.name.replace(/\.[^.]+$/, '') + '-' + size + '.font');
      setExportError('');
    } catch (error) {
      setExportError(error instanceof Error ? error.message : '无法导出字形。');
    }
  }

  return <div className="debug-resource-area debug-resource-pair" data-preview={!!(result.value && glyph)}>
    <section className="debug-resource-section">
      <h2>Aeris A8 字形</h2>
      <FilePicker label="打开字体" accept=".ttf,.otf,.font" file={file} onChange={(value) => {
        onFile(value);
        setText(undefined);
        setGlyphIndex(0);
        setExportError('');
      }} />
      <div className="debug-resource-fields debug-resource-font-fields">
        <ResourceSelect label="字符集" value={repertoire} options={Object.entries(repertoireLabels) as [Repertoire, string][]}
          onChange={(repertoire) => {
          setChoice({ file, repertoire });
          setGlyphIndex(0);
          setText(undefined);
          setExportError('');
        }} />
        {!existing && <ResourceNumber label="字号（px）" min={6} max={96} value={size}
          onChange={(size) => { setSize(size); setExportError(''); }} />}
      </div>
      <p className="debug-resource-muted">从 TTF 或 OTF 生成 .font，或打开现有 .font 检查字形。运行时需使用相同的字符集与顺序。</p>
      {file && (source.pending || result.pending) && <Message>正在读取字形…</Message>}
      {(source.error || result.error || exportError) && <Message error>{source.error || result.error || exportError}</Message>}
      {result.value && <>
        <DetailRows fields={[
          ['字形数', result.value.glyphs.length], ['行高', result.value.lineHeight + ' px'],
          ['基线至底部', result.value.baseline + ' px'], ['源文件大小', formatBytes(file!.blob.size)],
        ]} />
        {!existing && <div className="debug-resource-actions"><Action primary onPress={save}>下载 .font</Action></div>}
      </>}
    </section>
    {result.value && glyph && <section className="debug-resource-section">
      <h2>字形预览</h2>
      <TextField className="debug-resource-field" value={sample} onChange={setText}>
        <Label>样张文字</Label><Input maxLength={40} />
      </TextField>
      <GlyphSample data={result.value} text={sample} />
      {unknown?.length ? <Message>样张含字符集以外的字符。</Message> : null}
      <ResourceSelect label="检查字符" value={String(result.value.glyphs.indexOf(glyph))}
        options={result.value.glyphs.map(({ char }, index) => [String(index),
          (char.trim() ? char + ' · ' : '') + 'U+' + char.codePointAt(0)!.toString(16).toUpperCase().padStart(4, '0')])}
        onChange={(index) => setGlyphIndex(Number(index))} />
      <GlyphSample data={result.value} text={glyph.char} />
      <DetailRows fields={[
        ['字形尺寸', `${glyph.width} × ${glyph.height} px`], ['前进宽度', glyph.advance + ' px'],
        ['偏移 X / Y', `${glyph.left} / ${glyph.bottom} px`],
      ]} />
    </section>}
  </div>;
}
