import { useMemo, useState } from 'react';
import { downloadBlob, encodeScreenshot } from '../export';
import { encodeBitmap, packBitmap, validBitmapSize, type Pixels } from './bitmap';
import { Action, Message, PixelPreview, ResourceNumber, ResourceSelect } from './controls';
import { pixelCanvas, resizePixels } from './files';

const formats = [
  ['bin', 'LVGL v9 ARGB8888 (.bin)'], ['bin.lz4', 'Aeris LZ4 (.bin.lz4)'], ['png', 'PNG (.png)'],
] as const;
const fits = [['contain', '等比适配'], ['cover', '居中裁切'], ['stretch', '拉伸']] as const;

export function BitmapTool({ name, pixels }: { name: string; pixels: Pixels }) {
  const [size, setSize] = useState<{ width?: number; height?: number }>({});
  const [fit, setFit] = useState<(typeof fits)[number][0]>('contain');
  const [format, setFormat] = useState<(typeof formats)[number][0]>('bin');
  const [error, setError] = useState('');
  const [exporting, setExporting] = useState(false);
  const w = size.width ?? pixels.width;
  const h = size.height ?? pixels.height;
  const resized = w !== pixels.width || h !== pixels.height;
  const valid = validBitmapSize(w, h);
  const packedFits = w * h * 4 + 12 < 2 ** 21 && w * 4 < 2 ** 14;
  const { output, resizeError } = useMemo(() => {
    try {
      return { output: valid ? resized ? resizePixels(pixels, { width: w, height: h, fit }) : pixels : undefined };
    } catch {
      return { resizeError: '无法生成此尺寸的位图。' };
    }
  }, [valid, resized, pixels, w, h, fit]);

  async function save() {
    if (!output) return;
    setExporting(true);
    setError('');
    try {
      const stem = name.replace(/\.bin\.lz4$|\.[^.]+$/i, '');
      if (format === 'png') {
        downloadBlob(await encodeScreenshot(pixelCanvas(output), 'image/png'), stem + '.png');
      } else {
        const bin = encodeBitmap(output);
        downloadBlob(new Blob([format === 'bin' ? bin : packBitmap(bin)]), stem + '.' + format);
      }
    } catch (cause) {
      setError(cause instanceof Error ? cause.message : '无法导出位图。');
    } finally {
      setExporting(false);
    }
  }

  return <section className="debug-resource-section debug-resource-conversion" aria-label="位图转换">
    <h3>位图转换</h3>
    <div className="debug-resource-fields debug-resource-conversion-fields">
      <ResourceNumber label="输出宽度（px）" max={16383} value={w} onChange={(width) => {
        setSize((previous) => ({ ...previous, width }));
        setError('');
      }} />
      <ResourceNumber label="输出高度（px）" max={65535} value={h} onChange={(height) => {
        setSize((previous) => ({ ...previous, height }));
        setError('');
      }} />
      <ResourceSelect label="调整方式" options={fits} value={fit} onChange={setFit} />
      <ResourceSelect label="导出格式" options={formats} value={format} onChange={setFormat} />
    </div>
    {!valid && <Message error>输出尺寸无效，位图最多可包含 8 百万像素。</Message>}
    {valid && format === 'bin.lz4' && !packedFits && <Message error>Aeris LZ4 的解包大小和行跨度分别须小于 2 MiB 和 16 KiB。</Message>}
    {(resizeError || error) && <Message error>{resizeError || error}</Message>}
    <div className="debug-resource-conversion-footer">
      {resized && output && <PixelPreview pixels={output} label="输出位图" />}
      <div className="debug-resource-actions"><Action primary disabled={!output || exporting || (format === 'bin.lz4' && !packedFits)}
        onPress={() => void save()}>下载位图</Action></div>
    </div>
  </section>;
}
