import { Input, Label, TextField } from '@heroui/react';
import { useEffect, useMemo, useState } from 'react';
import { downloadBlob } from '../export';
import { ScrollPane } from '../scroll-pane';
import { Action, DetailRows, FilePicker, Message, ResourceNumber, ResourceSelect, useResult, type InputFile } from './controls';
import { codePointLabel, decodeFont, encodeFont, fontCodePoints, fontRepertoire, rasterFont, repertoireLabels, type Repertoire } from './font';
import { BitmapGlyph, BitmapSample, defaultFontSample, isVisibleCharacter, readFontBuffer, useFontFace } from './font-preview';
import { fileFormat, formatBytes } from './files';
import { GlyphGrid } from './glyph-grid';

export function FontTool({ active, file, onFile }: { active: boolean; file?: InputFile; onFile: (file: InputFile) => void }) {
  const [exportRepertoire, setExportRepertoire] = useState<Repertoire>('latin');
  const [bitmapChoice, setBitmapChoice] = useState<{ file: InputFile; repertoire: Repertoire }>();
  const [size, setSize] = useState(28);
  const [text, setText] = useState<string>();
  const [selected, setSelected] = useState<number>();
  const [exportError, setExportError] = useState('');
  const existing = Boolean(file && fileFormat(file.name) === 'font');

  useEffect(() => {
    setSelected(undefined);
    setText(undefined);
    setExportError('');
  }, [file]);

  const source = useResult(async () => {
    if (!file) return;
    const buffer = await readFontBuffer(file.blob);
    if (existing) {
      const bytes = new Uint8Array(buffer);
      return { bytes, repertoire: fontRepertoire(file.name, bytes) };
    }
    return { buffer, coverage: fontCodePoints(buffer) };
  }, [file, existing]);
  const { buffer, bytes, coverage } = source.value ?? {};
  const repertoire = existing
    ? (bitmapChoice && bitmapChoice.file === file ? bitmapChoice.repertoire : source.value?.repertoire ?? 'latin')
    : exportRepertoire;
  const face = useFontFace(buffer);
  const family = face?.family;
  const result = useResult(async () => {
    if (bytes) return decodeFont(bytes, repertoire);
    if (family && coverage) return rasterFont(family, coverage, size, repertoire);
  }, [bytes, family, coverage, repertoire, size]);
  const bitmap = result.value;
  const bitmaps = useMemo(() => new Map(bitmap?.glyphs.map((glyph) => [glyph.char.codePointAt(0)!, glyph])), [bitmap]);
  const points = useMemo(() => {
    if (coverage && family) return Array.from(coverage);
    return bytes ? Array.from(bitmaps.keys()).sort((left, right) => left - right) : [];
  }, [bytes, bitmaps, coverage, family]);
  const first = useMemo(() => points.find((code) => isVisibleCharacter(String.fromCodePoint(code))) ?? points[0], [points]);
  const code = selected !== undefined && (existing ? bitmaps.has(selected) : coverage?.has(selected)) ? selected : first;
  const char = code === undefined ? undefined : String.fromCodePoint(code);
  const glyph = code === undefined ? undefined : bitmaps.get(code);
  const scale = bitmap ? 33 / Math.max(bitmap.lineHeight, ...bitmap.glyphs.map((item) => item.width)) : 1;
  const sample = text ?? (repertoire === 'title' ? "Time's Up" : repertoire === 'latin' ? defaultFontSample : '09:45');
  const unknown = bitmap && Array.from(sample).some((char) => !bitmaps.has(char.codePointAt(0)!));

  function save() {
    if (!file || !bitmap) return;
    try {
      const data = encodeFont(bitmap);
      downloadBlob(new Blob([data]), file.name.replace(/\.[^.]+$/, '') + '-' + size + '.font');
      setExportError('');
    } catch (error) {
      setExportError(error instanceof Error ? error.message : '无法导出字形。');
    }
  }

  const preview = !!points.length && code !== undefined && char !== undefined;
  const pending = file && (source.pending || (buffer && !face) || (result.pending && (bytes || family)));
  const sizeLabel = file && formatBytes(file.blob.size);

  return <section className="debug-font-tool" aria-label="字形工具" hidden={!active} data-preview={preview}>
    <ScrollPane className="debug-panel-surface debug-font-settings"
      viewport={{ role: 'region', 'aria-label': 'Aeris A8 设置' }}>
      <div className="debug-resource-section">
        <h2>Aeris A8 字形</h2>
        <FilePicker label="打开字体" accept=".ttf,.otf,.font" file={file} onChange={onFile} />
        <div className="debug-resource-fields debug-resource-font-fields">
          <ResourceSelect label="字符集" value={repertoire} options={Object.entries(repertoireLabels) as [Repertoire, string][]}
            onChange={(repertoire) => {
              if (existing && file) setBitmapChoice({ file, repertoire });
              else setExportRepertoire(repertoire);
              setText(undefined);
              setExportError('');
            }} />
          {!existing && <ResourceNumber label="字号（px）" min={6} max={96} value={size}
            onChange={(size) => { setSize(size); setExportError(''); }} />}
        </div>
        {!file && <p className="debug-resource-muted">打开 TTF、OTF 或 .font 预览字符。生成 .font 时，字符集与顺序须和运行时一致。</p>}
        {pending && <Message>正在读取字形…</Message>}
        {(source.error || face?.error || result.error || exportError) &&
          <Message error>{source.error || face?.error || result.error || exportError}</Message>}
        {file && <>
          {!existing && bitmap && <div className="debug-resource-actions"><Action primary onPress={save}>下载 .font</Action></div>}
          {bitmap && <>
            <TextField className="debug-resource-field" value={sample} onChange={setText}>
              <Label>A8 样张文字</Label><Input maxLength={40} />
            </TextField>
            <div className="debug-resource-glyph-preview debug-font-sample"><BitmapSample data={bitmap} text={sample} /></div>
            {unknown && <Message>样张含字符集以外的字符。</Message>}
          </>}
          <DetailRows fields={[
            ...(bitmap ? [
              ['A8 字形数', bitmap.glyphs.length], ['行高', bitmap.lineHeight + ' px'], ['基线至底部', bitmap.baseline + ' px'],
            ] as [string, string | number][] : []),
            ['源文件大小', sizeLabel],
          ]} />
          {bitmap && !existing && <p className="debug-resource-muted">导出时的字符集与顺序须和运行时一致。</p>}
        </>}
      </div>
    </ScrollPane>
    {preview && <>
      <GlyphGrid points={points} family={family} bitmaps={existing ? bitmaps : undefined} scale={scale}
        selected={code} onSelect={setSelected} />
      <ScrollPane className="debug-panel-surface debug-font-inspector" viewport={{ role: 'region', 'aria-label': '字形详情' }}>
        <div className="debug-resource-section">
          <div className="debug-resource-heading"><h2>字形详情</h2><code className="debug-font-code">{codePointLabel(code)}</code></div>
          <div className="debug-resource-glyph-preview debug-font-focused-glyph" style={{ fontFamily: family }}>
            {(existing ? !!glyph?.width && !!glyph.height : isVisibleCharacter(char))
              ? existing && glyph
                ? <BitmapGlyph glyph={glyph} scale={Math.min(8, 74 / Math.max(glyph.width, glyph.height))} />
                : <span>{char}</span>
              : <span className="debug-resource-muted">空白字符</span>}
          </div>
          {glyph ? <DetailRows fields={[
            ['A8 字形尺寸', `${glyph.width} × ${glyph.height} px`], ['前进宽度', glyph.advance + ' px'],
            ['偏移 X / Y', `${glyph.left} / ${glyph.bottom} px`],
          ]} /> : !existing && <Message>{bitmap ? '此字符不在当前 A8 字符集中。' : '源字体字形'}</Message>}
        </div>
      </ScrollPane>
    </>}
  </section>;
}
